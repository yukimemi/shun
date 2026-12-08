# Recording the native launcher demo

From the repository root, run:

```sh
npm run demo:record
```

To export evenly spaced PNG review stills (one every second at the README width of 640 px), per-scene screenshots and OCR logs, and optionally set a different size budget in decimal kilobytes:

```sh
npm run demo:record -- --frames demo-review --max-kb 2000
```

Use a fresh review directory to avoid mixing stills from different recordings.

Requirements: Node.js 22 or newer (including npm), Docker with a running **Linux** engine, and internet access for the first image build (base images, Debian packages, npm, Rust and Cargo dependencies). The debug Tauri build can take several minutes and requires build-cache disk space in Docker. No recording packages are installed in the host or added to the normal build or CI.

The command builds the current checkout with `npm run tauri build -- --debug --no-bundle`, then records the embedded Svelte frontend and real Rust commands through WebKitGTK. The recording stage has no network, host display sockets, host filesystem mounts or forwarded credentials. Its unprivileged user has a private Xvfb display, Openbox, D-Bus session, fixed HOME/XDG paths, fonts, application entries, history and documents. The nested WebKit sandbox is disabled only in this offline container, which itself has no Linux capabilities or privilege escalation. No Chrome profile, Vite server, TCP port or host keyboard is used. Autostart, update checks and desktop integration are disabled; the launcher is shown through `shun show`.

The scenario uses native key events for fuzzy search, selection, Tab into args mode, history ghost acceptance, list completion, `shun show` to return to search, romaji prefix `giji` matching `議事録.md`, preview and `/theme` completion. Only the theme command is confirmed; the fixture applications do not need to be launched.

Edit `fixtures/config.toml`, `fixtures/history.json`, and `fixtures/files/` to maintain the scenario inputs independently of the capture script. Sample files receive a fixed UTC modification timestamp inside the container.

Before accepting each scene, the recorder checks expected text in screenshots of the actual X display using English/Japanese Tesseract OCR. In scenes 07 and 08, Japanese search input and the candidate must match independently in their respective rows; scene 08 additionally requires both headings in the preview region. The input crop is checked at a second scale when OCR fails to read the complete query. The return from args mode is checked before typing the Japanese query. Scenes 09 and 12 check the slash-command name and the complete expected current theme in separate regions, normalizing the faint description's contrast before upscaling. Retries vary their delay to reduce repeated sampling of the blinking input caret. Missing text fails the recording before the existing GIF can be replaced. OCR is a guard against blank, failed or stale frontend states, not a substitute for checking selection highlighting and typography visually.

Scene 13 verifies the Nord search using separate contrast-normalized, enlarged single-line crops of the query, selected Notes Editor row and Notes Export row. All three expected strings must be recognized in their respective regions; the OCR log includes the crop coordinates.

The recorder captures 720×420 frames at 10 fps, generates a GIF palette from changed pixels and writes a looping GIF. It rejects empty output or output larger than the configurable `--max-kb` budget (default 2000 kB) and replaces `docs/demo/shun.gif` only after a successful recording. It removes the isolated container, image tag and temporary files even on ordinary failures or interruption; Docker may retain reusable image build layers. A Linux engine is mandatory, including when invoking the command on Windows; there is no fallback to recording the host desktop.

Before publishing a regenerated GIF, review it at the README display width (640 px). Confirm each scene has visible results and selection, the history ghost and completion list are readable, the Japanese candidate and preview appear, and the final search uses the changed theme. Check for unintended notices, blank scenes or clipping. The recorder prints dimensions, duration and size. Reproducibility means consistent fixtures and scenario, not byte-identical GIFs across dependency versions or capture timing.

## GitHub Actions recording and publication

The `Record native demo` workflow (`.github/workflows/demo.yml`) records with the same isolated Docker recorder on `ubuntu-latest`, without host desktop access or personal configuration. It runs for pull requests changing the recorder (`tools/demo/**`), the workflow or `tools/check-tauri-versions.mjs`, for pushes to `main` changing the UI, native code, dependencies, configuration or recorder (the list under `on.push.paths`; README and `docs/demo/` are deliberately excluded so a publication never retriggers a recording), and by manual dispatch. Pull request and fork runs are read-only: they record and upload artifacts but never publish and never see a secret.

Artifacts are named `shun-demo-<source-sha>-<run-attempt>` (verified GIF) and `shun-demo-review-<source-sha>-<run-attempt>` (review PNGs, scenario screenshots, OCR and launcher logs, `demo-logs/provenance.txt`, `gif.sha256`, `metadata.json`, `record.log`). They expire after 14 days.

### Automatic publication

After a successful recording on `main` (push or dispatch on `main` in `yukimemi/shun` only), the separate `publish` job validates the artifacts of that exact run without executing anything from them (`tools/demo/publish.mjs`): artifact IDs, names, digests, run and commit match the GitHub API; provenance, `gif.sha256`, 720×420 dimensions, loop, frame count, duration and the 2,000,000-byte limit are re-measured from the GIF bytes; every scenario (13 scenes plus reset-after-args) has OCR evidence and a screenshot. It then proposes a change through a pull request from `automation/demo-gif`:

- Only `docs/demo/shun.gif`, `docs/demo/provenance.json` and the marked README note change.
- The recording is skipped when relevant files changed on `main` after the recorded commit (the newer push records itself), when its source revision is already published, or when the GIF is byte-identical to the one on `main`.
- Each proposal is built from the current `main` tree and pushed as a regular fast-forward commit (merging the previous proposal and `main`); there is no force push. One open PR is reused and updated; more than one open PR fails the job.
- The `KATA_APPLY_TOKEN` secret (contents and pull requests write, so required CI runs on the PR) is exposed to the final push step only. If it is missing the job fails with an explicit message. Nothing is auto-merged: a maintainer reviews the GIF at 640 px (checklist above) and merges under the normal policy. A dedicated generated-assets branch was rejected: it would keep the GIF off `main` and bypass review.

Recording timing is not deterministic, so a changed UI normally yields a new GIF; manual dispatch on `main` also publishes. `tools/demo/publish.test.mjs` (run by `npm test`) covers the policy.
