// Policy for publishing the CI-recorded native demo GIF.
//
// Everything here is pure data validation: downloaded artifact contents are
// parsed as text/bytes and never executed. The workflow (demo.yml) gathers
// facts with git/gh and asks these functions whether to publish.
import { createHash } from 'node:crypto';
import { readFileSync, readdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { pathToFileURL } from 'node:url';
import { parseArgs } from 'node:util';

export const REPOSITORY = 'yukimemi/shun';
export const BRANCH = 'automation/demo-gif';
export const GIF_PATH = 'docs/demo/shun.gif';
export const PROVENANCE_PATH = 'docs/demo/provenance.json';
export const README_PATH = 'README.md';
export const ALLOWED_PATHS = [GIF_PATH, PROVENANCE_PATH, README_PATH];
export const README_START = '<!-- demo-provenance:start -->';
export const README_END = '<!-- demo-provenance:end -->';
export const MAX_GIF_BYTES = 2_000_000;
export const WIDTH = 720;
export const HEIGHT = 420;
export const SCENES = [
  ...Array.from({ length: 13 }, (_, i) => `scene-${String(i + 1).padStart(2, '0')}`),
  'reset-after-args',
];

// Paths whose changes affect the recorded UI. Mirrors `on.push.paths` in
// demo.yml (checked by tests). README and docs/demo are deliberately absent so
// a publication never retriggers a recording.
export const RELEVANT_FILTER = [
  '.github/workflows/demo.yml',
  'tools/demo/**',
  '!tools/demo/README.md',
  'tools/check-tauri-versions.mjs',
  'src/**',
  'static/**',
  'src-tauri/src/**',
  'src-tauri/capabilities/**',
  'src-tauri/icons/**',
  'src-tauri/build.rs',
  'src-tauri/Cargo.toml',
  'src-tauri/Cargo.lock',
  'src-tauri/tauri.conf.json',
  'package.json',
  'package-lock.json',
  'vite.config.js',
  'jsconfig.json',
];

const globMatch = (pattern, path) =>
  pattern.endsWith('/**') ? path.startsWith(pattern.slice(0, -2)) : path === pattern;

export function matchesFilter(path, filter = RELEVANT_FILTER) {
  let matched = false;
  for (const pattern of filter) {
    if (pattern.startsWith('!')) {
      if (globMatch(pattern.slice(1), path)) matched = false;
    } else if (globMatch(pattern, path)) matched = true;
  }
  return matched;
}

export const anyRelevant = (paths) => paths.some((p) => matchesFilter(p));
export const unexpectedPaths = (paths) => paths.filter((p) => !ALLOWED_PATHS.includes(p));

export const sha256 = (buf) => createHash('sha256').update(buf).digest('hex');
const stripDigest = (d) => String(d ?? '').replace(/^sha256:/, '');

export function parseKv(text) {
  const out = {};
  for (const line of text.split(/\r?\n/)) {
    const m = /^([a-z_]+)=(.*)$/.exec(line);
    if (m) out[m[1]] = m[2];
  }
  return out;
}

// Walks the GIF block structure; independent of ffprobe.
export function inspectGif(buf) {
  const sig = buf.toString('latin1', 0, 6);
  if (sig !== 'GIF87a' && sig !== 'GIF89a') throw new Error('Not a GIF');
  const width = buf.readUInt16LE(6);
  const height = buf.readUInt16LE(8);
  const colorTable = (packed) => (packed & 0x80 ? 3 * 2 ** ((packed & 7) + 1) : 0);
  let pos = 13 + colorTable(buf[10]);
  let frames = 0;
  let centis = 0;
  let loops = false;
  let trailer = false;
  const skipBlocks = () => {
    while (buf[pos] !== 0) {
      if (pos >= buf.length) throw new Error('Truncated GIF');
      pos += buf[pos] + 1;
    }
    pos += 1;
  };
  while (pos < buf.length) {
    const kind = buf[pos];
    if (kind === 0x3b) {
      trailer = true;
      break;
    }
    if (kind === 0x21) {
      const label = buf[pos + 1];
      pos += 2;
      if (label === 0xf9) centis += buf.readUInt16LE(pos + 2);
      if (label === 0xff && buf.toString('latin1', pos + 1, pos + 12) === 'NETSCAPE2.0') loops = true;
      skipBlocks();
    } else if (kind === 0x2c) {
      frames += 1;
      const packed = buf[pos + 9];
      pos += 10 + colorTable(packed) + 1;
      skipBlocks();
    } else throw new Error(`Unexpected GIF block 0x${kind.toString(16)}`);
  }
  if (!trailer) throw new Error('Truncated GIF');
  return { width, height, frames, duration: centis / 100, loops, size: buf.length };
}

export function checkArtifactMeta(meta, want) {
  const errors = [];
  if (meta.id !== want.id) errors.push(`artifact id ${meta.id} != ${want.id}`);
  if (meta.name !== want.name) errors.push(`artifact name ${meta.name} != ${want.name}`);
  if (meta.expired) errors.push(`artifact ${want.id} expired`);
  if (stripDigest(meta.digest) !== stripDigest(want.digest) || !stripDigest(meta.digest)) {
    errors.push(`artifact ${want.id} digest mismatch`);
  }
  if (meta.workflow_run?.id !== Number(want.runId)) errors.push(`artifact ${want.id} from another run`);
  if (meta.workflow_run?.head_sha !== want.sha) errors.push(`artifact ${want.id} from another commit`);
  if (errors.length) throw new Error(errors.join('; '));
}

export function validateRecording(p) {
  const errors = [];
  const e = p.expected;
  const prov = parseKv(p.provenanceText);
  const expectProv = {
    source_sha: e.sourceSha,
    run_id: String(e.runId),
    run_attempt: String(e.runAttempt),
    artifact_id: String(e.gifArtifactId),
    artifact_digest: stripDigest(e.gifArtifactDigest),
  };
  for (const [k, v] of Object.entries(expectProv)) {
    if (prov[k] !== v) errors.push(`provenance ${k}: ${prov[k]} != ${v}`);
  }
  const actual = sha256(p.gifBuf);
  const recorded = /^([0-9a-f]{64})  (\S+)$/m.exec(p.gifShaText);
  if (!recorded || recorded[1] !== actual) errors.push('gif.sha256 does not match GIF bytes');
  if (e.gifSha256 && e.gifSha256 !== actual) errors.push('GIF differs from the recording job output');

  let gif;
  try {
    gif = inspectGif(p.gifBuf);
  } catch (err) {
    throw new Error([...errors, err.message].join('; '));
  }
  if (gif.width !== WIDTH || gif.height !== HEIGHT) errors.push(`dimensions ${gif.width}x${gif.height}`);
  if (gif.frames <= 1) errors.push('GIF has no animation');
  if (!(gif.duration > 0)) errors.push('GIF has no duration');
  if (!gif.loops) errors.push('GIF does not loop');
  if (gif.size <= 0 || gif.size > MAX_GIF_BYTES) errors.push(`size ${gif.size}`);

  const stream = p.metadata.streams?.[0];
  if (p.metadata.streams?.length !== 1 || stream.codec_name !== 'gif') errors.push('metadata: not one GIF stream');
  else {
    if (stream.width !== WIDTH || stream.height !== HEIGHT) errors.push('metadata: dimensions');
    if (Number(stream.nb_read_frames) !== gif.frames) errors.push('metadata: frame count differs');
  }
  if (Math.abs(Number(p.metadata.format?.duration) - gif.duration) > 0.1) errors.push('metadata: duration differs');
  if (Number(p.metadata.format?.size) !== gif.size) errors.push('metadata: size differs');

  for (const scene of SCENES) {
    if (!new RegExp(`^${scene} attempt \\d+: expected \\[`, 'm').test(p.ocrLog)) errors.push(`no OCR evidence for ${scene}`);
    if (!p.sceneFiles.includes(`${scene}.png`)) errors.push(`no screenshot for ${scene}`);
  }
  if (p.frameCount < 1) errors.push('no review frames');
  if (!p.recordLog.includes(`Generated ${GIF_PATH}`)) errors.push('record.log lacks the success line');
  if (p.recordLog.includes('Scene missing visible text:')) errors.push('record.log contains a failed scene');
  if (errors.length) throw new Error(errors.join('\n'));
  return { sha256: actual, ...gif };
}

export function renderProvenance(info) {
  return `${JSON.stringify(
    {
      repository: REPOSITORY,
      source_sha: info.sourceSha,
      run_id: Number(info.runId),
      run_attempt: Number(info.runAttempt),
      gif_sha256: info.sha256,
      gif_bytes: info.size,
      width: info.width,
      height: info.height,
      frames: info.frames,
      duration_seconds: info.duration,
      gif_artifact_id: Number(info.gifArtifactId),
      gif_artifact_digest: stripDigest(info.gifArtifactDigest),
      review_artifact_id: Number(info.reviewArtifactId),
      review_artifact_digest: stripDigest(info.reviewArtifactDigest),
    },
    null,
    2,
  )}\n`;
}

export function renderReadmeNote(prov) {
  const short = prov.source_sha.slice(0, 7);
  return (
    `The demo is recorded automatically from the native launcher at commit [\`${short}\`](https://github.com/${REPOSITORY}/commit/${prov.source_sha}) ` +
    `([recording run](https://github.com/${REPOSITORY}/actions/runs/${prov.run_id}); checksums in [\`docs/demo/provenance.json\`](docs/demo/provenance.json)). ` +
    'To record it yourself, see [reproducing the demo](tools/demo/README.md).'
  );
}

export function updateReadme(text, prov) {
  const start = text.indexOf(README_START);
  const end = text.indexOf(README_END);
  if (start < 0 || end < start || text.indexOf(README_START, start + 1) >= 0) {
    throw new Error('README demo markers missing or duplicated');
  }
  return `${text.slice(0, start + README_START.length)}\n${renderReadmeNote(prov)}\n${text.slice(end)}`;
}

// Decide whether a validated recording should be proposed.
// Throws for trust violations; otherwise skips, proposes, or retires a proposal.
export function decide(f) {
  if (f.repository !== REPOSITORY) throw new Error(`untrusted repository ${f.repository}`);
  if (f.eventName !== 'push' && f.eventName !== 'workflow_dispatch') throw new Error(`untrusted event ${f.eventName}`);
  if (f.ref !== 'refs/heads/main') throw new Error(`untrusted ref ${f.ref}`);
  if (f.sourceSha !== f.mainSha && anyRelevant(f.changedPaths ?? [])) {
    return { action: 'skip', reason: 'stale: main changed relevant files after the recorded commit' };
  }
  if (f.sourceAlreadyPublished || f.mainProvenance?.source_sha === f.sourceSha) return { action: 'skip', reason: 'source revision already published or superseded by a published descendant' };
  if (f.mainGifSha256 === f.gifSha256) return { action: 'unchanged', reason: 'GIF unchanged on main' };
  return { action: 'publish', reason: 'new recording' };
}

export function checkBranchChange(paths) {
  const bad = unexpectedPaths(paths);
  if (bad.length) throw new Error(`publication branch modified unexpected paths: ${bad.join(', ')}`);
}

const OPTIONS = Object.fromEntries(
  [
    'gif-dir', 'review-dir', 'gif-meta', 'review-meta', 'source-sha', 'run-id', 'run-attempt', 'gif-id',
    'gif-digest', 'review-id', 'review-digest', 'gif-sha256', 'out', 'facts', 'provenance', 'readme',
  ].map((k) => [k, { type: 'string' }]),
);

const readLines = () => readFileSync(0, 'utf8').split(/\r?\n/).filter(Boolean);

function cli(argv) {
  const [cmd, ...rest] = argv;
  const { values: v } = parseArgs({ args: rest, options: OPTIONS });
  switch (cmd) {
    case 'validate': {
      const gifFile = join(v['gif-dir'], 'shun.gif');
      const logs = join(v['review-dir'], 'demo-logs');
      const review = join(v['review-dir'], 'demo-review');
      const want = {
        sourceSha: v['source-sha'], runId: v['run-id'], runAttempt: v['run-attempt'],
        gifArtifactId: v['gif-id'], gifArtifactDigest: v['gif-digest'],
        reviewArtifactId: v['review-id'], reviewArtifactDigest: v['review-digest'],
        gifSha256: v['gif-sha256'],
      };
      const prefix = `shun-demo-${want.sourceSha}-${want.runAttempt}`;
      for (const [file, id, name, digest] of [
        [v['gif-meta'], want.gifArtifactId, prefix, want.gifArtifactDigest],
        [v['review-meta'], want.reviewArtifactId, prefix.replace('shun-demo-', 'shun-demo-review-'), want.reviewArtifactDigest],
      ]) {
        checkArtifactMeta(JSON.parse(readFileSync(file, 'utf8')), {
          id: Number(id), name, digest, runId: want.runId, sha: want.sourceSha,
        });
      }
      const info = validateRecording({
        expected: want,
        provenanceText: readFileSync(join(logs, 'provenance.txt'), 'utf8'),
        gifShaText: readFileSync(join(logs, 'gif.sha256'), 'utf8'),
        metadata: JSON.parse(readFileSync(join(logs, 'metadata.json'), 'utf8')),
        gifBuf: readFileSync(gifFile),
        ocrLog: readFileSync(join(review, 'scenes', 'ocr.log'), 'utf8'),
        sceneFiles: readdirSync(join(review, 'scenes')),
        frameCount: readdirSync(review).filter((n) => /^frame-\d+\.png$/.test(n)).length,
        recordLog: readFileSync(join(logs, 'record.log'), 'utf8'),
      });
      writeFileSync(v.out, renderProvenance({ ...want, ...info }));
      console.log(`validated ${info.sha256} ${info.width}x${info.height} frames=${info.frames} duration=${info.duration}s bytes=${info.size}`);
      return;
    }
    case 'decide': {
      const result = decide(JSON.parse(readFileSync(v.facts, 'utf8')));
      console.log(JSON.stringify(result));
      return;
    }
    case 'check-branch-paths':
      checkBranchChange(readLines());
      return;
    case 'relevant':
      console.log(anyRelevant(readLines()) ? 'true' : 'false');
      return;
    case 'readme': {
      const prov = JSON.parse(readFileSync(v.provenance, 'utf8'));
      writeFileSync(v.readme, updateReadme(readFileSync(v.readme, 'utf8'), prov));
      return;
    }
    default:
      throw new Error(`unknown command ${cmd}`);
  }
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  try {
    cli(process.argv.slice(2));
  } catch (error) {
    console.error(error.message);
    process.exitCode = 1;
  }
}
