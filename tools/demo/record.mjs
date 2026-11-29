import { spawn, spawnSync } from 'node:child_process';
import { randomUUID } from 'node:crypto';
import { mkdir, mkdtemp, rename, rm, stat } from 'node:fs/promises';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { parseArgs } from 'node:util';

const repo = fileURLToPath(new URL('../../', import.meta.url));
const output = join(repo, 'docs', 'demo');
const name = `shun-demo-${randomUUID()}`;
let child;
let interrupted = false;
let temp;
let containerCreated = false;
let imageBuildStarted = false;
let frames;

function docker(...args) {
  if (interrupted) throw new Error('Recording interrupted');
  return new Promise((resolve, reject) => {
    child = spawn('docker', args, { cwd: repo, stdio: 'inherit' });
    child.once('error', reject);
    child.once('close', (code, signal) => {
      child = undefined;
      if (code === 0 && !interrupted) resolve();
      else reject(new Error(`docker ${args[0]} failed (${signal ?? code})`));
    });
  });
}

function stop() {
  interrupted = true;
  child?.kill();
}
process.on('SIGINT', stop);
process.on('SIGTERM', stop);

try {
  const { values } = parseArgs({ options: {
    frames: { type: 'string' },
    'max-kb': { type: 'string', default: '2000' },
  } });
  const maxKb = Number(values['max-kb']);
  if (!Number.isSafeInteger(maxKb * 1000) || maxKb <= 0 || !/^\d+$/.test(values['max-kb'])) {
    throw new Error('--max-kb must be a positive integer');
  }
  if (values.frames === '') throw new Error('--frames requires a directory');
  frames = values.frames === undefined ? undefined : resolve(values.frames);
  const info = spawnSync('docker', ['info', '--format', '{{.OSType}}'], { encoding: 'utf8' });
  if (info.status !== 0 || info.stdout.trim() !== 'linux') {
    throw new Error('A running Linux Docker engine is required; no host recording is attempted.');
  }
  imageBuildStarted = true;
  await docker('build', '-f', 'tools/demo/Dockerfile', '-t', name, '.');
  containerCreated = true;
  let recorded = false;
  try {
    await docker('run', '--name', name, '--init', '--network', 'none', '--cap-drop', 'ALL',
      '--security-opt', 'no-new-privileges', '--shm-size', '256m',
      '-e', `DEMO_FRAMES=${frames === undefined ? 0 : 1}`, name);
    recorded = true;
  } finally {
    if (frames !== undefined) {
      await mkdir(frames, { recursive: true });
      const copied = spawnSync('docker', ['cp', `${name}:/result/frames/.`, frames], { stdio: 'inherit' });
      if (copied.status !== 0) {
        console.error('Could not retrieve recorder diagnostics');
        if (recorded) throw new Error('Recording review frames are required');
        process.exitCode = 1;
      }
    }
  }
  await mkdir(output, { recursive: true });
  temp = await mkdtemp(join(output, '.record-'));
  const gif = join(temp, 'shun.gif');
  await docker('cp', `${name}:/result/shun.gif`, gif);
  const { size } = await stat(gif);
  if (size === 0 || size > maxKb * 1000) {
    throw new Error(`Unexpected GIF size: ${size} bytes (budget: ${maxKb} kB)`);
  }
  await rename(gif, join(output, 'shun.gif'));
  console.log(`Generated docs/demo/shun.gif (${size} bytes)`);
} catch (error) {
  console.error(error.message);
  process.exitCode = 1;
} finally {
  if (containerCreated) spawnSync('docker', ['rm', '-f', name], { stdio: 'inherit' });
  if (imageBuildStarted) spawnSync('docker', ['image', 'rm', name], { stdio: 'inherit' });
  if (temp) await rm(temp, { recursive: true, force: true });
  process.off('SIGINT', stop);
  process.off('SIGTERM', stop);
}
