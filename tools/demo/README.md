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

Before accepting each scene, the recorder checks expected text in screenshots of the actual X display using English/Japanese Tesseract OCR. In scenes 07 and 08, Japanese search input and the candidate must match independently in their respective rows; scene 08 additionally requires both headings in the preview region. The return from args mode is checked before typing the Japanese query. Scenes 09 and 12 check the slash-command name and the complete expected current theme in separate regions, normalizing the faint description's contrast before upscaling. Retries vary their delay to reduce repeated sampling of the blinking input caret. Missing text fails the recording before the existing GIF can be replaced. OCR is a guard against blank, failed or stale frontend states, not a substitute for checking selection highlighting and typography visually.

Scene 13 verifies the Nord search using separate contrast-normalized, enlarged single-line crops of the query, selected Notes Editor row and Notes Export row. All three expected strings must be recognized in their respective regions; the OCR log includes the crop coordinates.

The recorder captures 720×420 frames at 10 fps, generates a GIF palette from changed pixels and writes a looping GIF. It rejects empty output or output larger than the configurable `--max-kb` budget (default 2000 kB) and replaces `docs/demo/shun.gif` only after a successful recording. It removes the isolated container, image tag and temporary files even on ordinary failures or interruption; Docker may retain reusable image build layers. A Linux engine is mandatory, including when invoking the command on Windows; there is no fallback to recording the host desktop.

Before publishing a regenerated GIF, review it at the README display width (640 px). Confirm each scene has visible results and selection, the history ghost and completion list are readable, the Japanese candidate and preview appear, and the final search uses the changed theme. Check for unintended notices, blank scenes or clipping. The recorder prints dimensions, duration and size. Reproducibility means consistent fixtures and scenario, not byte-identical GIFs across dependency versions or capture timing.

## GitHub Actions recording

The `Record native demo` workflow (`.github/workflows/demo.yml`) runs automatically on pull requests changing the recorder (`tools/demo/**`), the workflow itself, or `tools/check-tauri-versions.mjs`. It can also be dispatched manually from the Actions tab. Native OCR has not yet been demonstrated reliable enough for general PR checks, so unrelated PRs are not marked unstable by recording failures. The workflow checks out the exact PR head or dispatch SHA and runs the same Docker recorder on `ubuntu-latest`, without host desktop access or personal configuration.

Find the automatic run for a demo-tooling PR, or dispatch the workflow for the intended branch, and download the artifacts after it succeeds:

```sh
gh run list --workflow demo.yml --branch <branch>
gh run view <run-id>
gh run download <run-id> --dir demo-artifacts
```

The artifacts are named `shun-demo-<source-sha>-<run-attempt>` (verified GIF) and `shun-demo-review-<source-sha>-<run-attempt>` (review PNGs and logs). They expire after 14 days. The review artifact records the checked-out SHA, run ID, attempt, GIF artifact ID and artifact digest in `demo-logs/provenance.txt`, the recorder output in `demo-logs/record.log`, the GIF checksum in `demo-logs/gif.sha256`, and independently measured dimensions, duration, frame count and byte size in `demo-logs/metadata.json`. `demo-review/` contains GIF-derived stills, scene screenshots, OCR results and launcher logs. On failure, inspect the run logs and available diagnostics; the verified GIF artifact is not published.

Confirm provenance matches the intended source revision. Compare the artifact ID and digest with the run's artifact metadata (`gh api repos/{owner}/{repo}/actions/runs/<run-id>/artifacts`) and compare the downloaded GIF's SHA-256 with `gif.sha256`. Inspect the animation and review stills at 640 px width using the checklist above. Verify looping and the 720×420 dimensions, duration and 2,000,000-byte limit. Only after these checks, copy the downloaded `shun.gif` unchanged into `docs/demo/shun.gif` and submit it for review, recording the run ID, SHA and visual findings.

Before publishing a replacement GIF, use the automatic workflow run for the candidate branch or dispatch it manually if no run was triggered. Confirm all 13 numbered scenes and the additional reset-after-args screenshot; if any fail, inspect the review artifact and correct the failure on the recording branch. After the successful recording and provenance checks above, submit the unchanged GIF and remove the temporary wording in the root README for review.
