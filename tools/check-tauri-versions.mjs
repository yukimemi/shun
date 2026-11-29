import { readFileSync } from 'node:fs';

const cargo = readFileSync(new URL('../src-tauri/Cargo.lock', import.meta.url), 'utf8');
const npm = JSON.parse(readFileSync(new URL('../package-lock.json', import.meta.url), 'utf8'));
const versions = [...cargo.matchAll(/^name = "tauri"\r?\nversion = "([^"]+)"/gm)].map(match => match[1]);
const api = npm.packages['node_modules/@tauri-apps/api']?.version;
const series = version => version?.match(/^\d+\.\d+(?=\.)/)?.[0];
if (versions.length !== 1 || !series(api) || series(versions[0]) !== series(api)) {
  throw new Error(`Tauri major/minor mismatch: Rust ${versions.join(', ') || 'missing'}, npm API ${api ?? 'missing'}`);
}
console.log(`Tauri Rust ${versions[0]} and npm API ${api} are compatible.`);
