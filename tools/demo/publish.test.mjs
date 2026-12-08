import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';
import {
  ALLOWED_PATHS, BRANCH, REPOSITORY, SCENES, RELEVANT_FILTER, anyRelevant, checkArtifactMeta, checkBranchChange,
  decide, inspectGif, matchesFilter, renderProvenance, sha256, updateReadme, validateRecording,
} from './publish.mjs';

function makeGif({ width = 720, height = 420, frames = 3, loop = true } = {}) {
  const head = Buffer.alloc(13);
  head.write('GIF89a', 0, 'latin1');
  head.writeUInt16LE(width, 6);
  head.writeUInt16LE(height, 8);
  const parts = [head];
  if (loop) parts.push(Buffer.from([0x21, 0xff, 0x0b, ...Buffer.from('NETSCAPE2.0'), 0x03, 0x01, 0, 0, 0x00]));
  for (let i = 0; i < frames; i++) {
    parts.push(Buffer.from([0x21, 0xf9, 0x04, 0x00, 10, 0, 0, 0x00]));
    parts.push(Buffer.from([0x2c, 0, 0, 0, 0, 1, 0, 1, 0, 0x00, 0x02, 0x02, 0x44, 0x01, 0x00]));
  }
  parts.push(Buffer.from([0x3b]));
  return Buffer.concat(parts);
}

const SHA = 'a'.repeat(40);
function fixture(over = {}) {
  const gifBuf = over.gifBuf ?? makeGif();
  const digest = sha256(gifBuf);
  return {
    expected: {
      sourceSha: SHA, runId: 7, runAttempt: 1, gifArtifactId: 11, gifArtifactDigest: 'sha256:' + 'b'.repeat(64),
      gifSha256: digest,
    },
    provenanceText: `source_sha=${SHA}\nrun_id=7\nrun_attempt=1\nartifact_id=11\nartifact_digest=${'b'.repeat(64)}\n`,
    gifShaText: `${digest}  docs/demo/shun.gif\n`,
    metadata: {
      streams: [{ codec_name: 'gif', width: 720, height: 420, nb_read_frames: '3' }],
      format: { duration: '0.3', size: String(gifBuf.length) },
    },
    gifBuf,
    ocrLog: SCENES.map((s) => `${s} attempt 1: expected [x], OCR [x]`).join('\n'),
    sceneFiles: SCENES.map((s) => `${s}.png`),
    frameCount: 5,
    recordLog: 'Generated docs/demo/shun.gif (1 bytes)',
    ...over,
  };
}

describe('GIF inspection', () => {
  it('measures dimensions, frames, duration and looping from the bytes', () => {
    expect(inspectGif(makeGif())).toMatchObject({ width: 720, height: 420, frames: 3, duration: 0.3, loops: true });
  });
  it('rejects truncated files', () => {
    expect(() => inspectGif(makeGif().subarray(0, 30))).toThrow();
  });
});

describe('recording validation', () => {
  it('accepts a complete recording', () => {
    expect(validateRecording(fixture())).toMatchObject({ width: 720, frames: 3 });
  });
  it.each([
    ['wrong dimensions', () => fixture({ gifBuf: makeGif({ width: 640 }) }), /dimensions|differs|does not match/],
    ['static image', () => fixture({ gifBuf: makeGif({ frames: 1 }) }), /no animation|differs|does not match/],
    ['not looping', () => fixture({ gifBuf: makeGif({ loop: false }) }), /does not loop|does not match/],
    ['tampered checksum file', () => fixture({ gifShaText: `${'0'.repeat(64)}  docs/demo/shun.gif` }), /gif.sha256/],
    ['missing scene evidence', () => fixture({ ocrLog: 'scene-01 attempt 1: expected [x]' }), /no OCR evidence for scene-02/],
    ['missing screenshot', () => fixture({ sceneFiles: [] }), /no screenshot/],
    ['failed recorder', () => fixture({ recordLog: 'error' }), /success line/],
    ['failed scene despite success line', () => fixture({ recordLog: 'Scene missing visible text: x\nGenerated docs/demo/shun.gif' }), /failed scene/],
    ['other provenance', () => fixture({ provenanceText: `source_sha=${'c'.repeat(40)}\nrun_id=7\nrun_attempt=1\nartifact_id=11\nartifact_digest=${'b'.repeat(64)}` }), /provenance source_sha/],
    ['output of a different job', () => {
      const f = fixture();
      f.expected.gifSha256 = '1'.repeat(64);
      return f;
    }, /recording job output/],
  ])('rejects %s', (_n, make, re) => {
    expect(() => validateRecording(make())).toThrow(re);
  });
  it('rejects a GIF over the size budget', () => {
    const big = Buffer.concat([makeGif().subarray(0, -1), Buffer.alloc(2_000_001), Buffer.from([0x3b])]);
    expect(() => validateRecording(fixture({ gifBuf: big }))).toThrow();
  });
});

describe('artifact metadata', () => {
  const want = { id: 5, name: 'n', digest: 'sha256:abc', runId: 7, sha: SHA };
  const meta = { id: 5, name: 'n', digest: 'sha256:abc', expired: false, workflow_run: { id: 7, head_sha: SHA } };
  it('accepts the exact run artifact', () => checkArtifactMeta(meta, want));
  it.each([
    ['other run', { workflow_run: { id: 8, head_sha: SHA } }],
    ['other commit', { workflow_run: { id: 7, head_sha: 'f'.repeat(40) } }],
    ['other digest', { digest: 'sha256:def' }],
    ['expired', { expired: true }],
    ['other name', { name: 'x' }],
  ])('rejects %s', (_n, patch) => {
    expect(() => checkArtifactMeta({ ...meta, ...patch }, want)).toThrow();
  });
});

describe('publication decision', () => {
  const facts = {
    repository: REPOSITORY, eventName: 'push', ref: 'refs/heads/main', sourceSha: SHA, mainSha: SHA,
    changedPaths: [], mainProvenance: { source_sha: 'd'.repeat(40) }, mainGifSha256: '1', gifSha256: '2',
  };
  it('publishes a fresh, changed recording', () => expect(decide(facts).action).toBe('publish'));
  it('publishes from workflow_dispatch on main', () => expect(decide({ ...facts, eventName: 'workflow_dispatch' }).action).toBe('publish'));
  it.each([
    ['pull request', { eventName: 'pull_request' }],
    ['fork repository', { repository: 'someone/shun' }],
    ['non-main ref', { ref: 'refs/heads/topic' }],
    ['PR merge ref', { ref: 'refs/pull/1/merge' }],
  ])('refuses %s', (_n, patch) => expect(() => decide({ ...facts, ...patch })).toThrow(/untrusted/));
  it('skips a recording superseded by relevant changes', () => {
    expect(decide({ ...facts, mainSha: 'e'.repeat(40), changedPaths: ['src/routes/+page.svelte'] }).reason).toMatch(/stale/);
  });
  it('keeps a recording when main only moved in unrelated files', () => {
    expect(decide({ ...facts, mainSha: 'e'.repeat(40), changedPaths: ['README.md', 'docs/demo/shun.gif', 'CLAUDE.md'] }).action).toBe('publish');
  });
  it('skips an already published source revision', () => {
    expect(decide({ ...facts, mainProvenance: { source_sha: SHA } }).reason).toMatch(/already published/);
  });
  it('skips an older source even when recording inputs are unchanged', () => {
    expect(decide({ ...facts, sourceAlreadyPublished: true }).reason).toMatch(/superseded/);
  });
  it('retires superseded proposals when the output is byte-identical to main', () => {
    expect(decide({ ...facts, mainGifSha256: '2' }).action).toBe('unchanged');
  });
  it('does not retire proposals on the basis of a stale unchanged recording', () => {
    expect(decide({ ...facts, mainGifSha256: '2', mainSha: 'e'.repeat(40), changedPaths: ['src/routes/+page.svelte'] }).action).toBe('skip');
    expect(decide({ ...facts, mainGifSha256: '2', sourceAlreadyPublished: true }).action).toBe('skip');
  });
});

describe('path policy', () => {
  it('only the GIF, provenance and README may change', () => {
    expect(() => checkBranchChange(ALLOWED_PATHS)).not.toThrow();
    expect(() => checkBranchChange([...ALLOWED_PATHS, '.github/workflows/ci.yml'])).toThrow(/unexpected/);
  });
  it('publication files never retrigger recording', () => {
    expect(anyRelevant(ALLOWED_PATHS)).toBe(false);
    expect(matchesFilter('tools/demo/README.md')).toBe(false);
    expect(matchesFilter('tools/demo/capture.sh')).toBe(true);
    expect(matchesFilter('src-tauri/src/lib.rs')).toBe(true);
  });
});

describe('README and provenance', () => {
  const info = { sourceSha: SHA, runId: 7, runAttempt: 1, sha256: 'a', size: 1, width: 720, height: 420, frames: 3, duration: 0.3, gifArtifactId: 1, gifArtifactDigest: 'sha256:x', reviewArtifactId: 2, reviewArtifactDigest: 'y' };
  const readme = 'a\n<!-- demo-provenance:start -->\nold v1.1.1\n<!-- demo-provenance:end -->\nb\n';
  it('replaces the marked block idempotently and keeps the rest', () => {
    const prov = JSON.parse(renderProvenance(info));
    const once = updateReadme(readme, prov);
    expect(once).not.toMatch(/v1\.1\.1/);
    expect(once).toContain(SHA);
    expect(once.startsWith('a\n')).toBe(true);
    expect(once.endsWith('\nb\n')).toBe(true);
    expect(updateReadme(once, prov)).toBe(once);
  });
  it('fails without markers', () => {
    expect(() => updateReadme('none', JSON.parse(renderProvenance(info)))).toThrow(/markers/);
  });
  it('real README carries exactly one marker pair', () => {
    expect(() => updateReadme(readFileSync('README.md', 'utf8'), JSON.parse(renderProvenance(info)))).not.toThrow();
  });
});

describe('workflow wiring', () => {
  const yml = readFileSync('.github/workflows/demo.yml', 'utf8');
  const [head, publishJob] = yml.split(/^  publish:$/m);
  it('push paths match the relevance filter', () => {
    const push = /^  push:\n[\s\S]*?paths:\n((?:      - .*\n)+)/m.exec(yml)[1];
    const listed = [...push.matchAll(/- '(.*)'/g)].map((m) => m[1]);
    expect(listed).toEqual(RELEVANT_FILTER);
  });
  it('publishing is main-only, never for pull requests, and not cancellable', () => {
    expect(publishJob).toMatch(/github\.event_name != 'pull_request'/);
    expect(publishJob).toMatch(/github\.ref == 'refs\/heads\/main'/);
    expect(publishJob).toMatch(/cancel-in-progress: false/);
    expect(publishJob).not.toMatch(/--force|force-with-lease|gh pr merge|--auto|--admin/);
    expect(publishJob).toContain(BRANCH);
  });
  it('secrets exist only in the publishing job, at one step, and the record job is read-only', () => {
    expect(head).not.toMatch(/secrets\./);
    expect(publishJob.match(/secrets\./g)).toHaveLength(1);
    expect(head).toMatch(/permissions:\n  contents: read\n/);
    expect(yml).toMatch(/persist-credentials: false/);
  });
});
