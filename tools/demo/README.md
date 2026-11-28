# Recording the native launcher demo

From the repository root, run:

```sh
npm run demo:record
```

Requirements: Node.js 22 or newer (including npm), Docker with a running **Linux** engine, and internet access for the first image build (base images, Debian packages, npm, Rust and Cargo dependencies). The debug Tauri build can take several minutes and requires build-cache disk space in Docker. No recording packages are installed in the host or added to the normal build or CI.

The command builds the current checkout with `npm run tauri build -- --debug --no-bundle`, then records the embedded Svelte frontend and real Rust commands through WebKitGTK. The recording stage has no network, host display sockets, host filesystem mounts or forwarded credentials. Its unprivileged user has a private Xvfb display, Openbox, D-Bus session, fixed HOME/XDG paths, fonts, application entries, history and documents. The nested WebKit sandbox is disabled only in this offline container, which itself has no Linux capabilities or privilege escalation. No Chrome profile, Vite server, TCP port or host keyboard is used. Autostart, update checks and desktop integration are disabled; the launcher is shown through `shun show`.

The scenario uses native key events for fuzzy search, selection, Tab into args mode, history ghost acceptance, list completion, romaji migemo matching `議事録.md`, preview and `/theme` completion. Only the theme command is confirmed; the fixture applications do not need to be launched.

The recorder captures 720×420 frames at 10 fps, generates a GIF palette from changed pixels and writes a looping GIF. It rejects output larger than 2 MB and replaces `docs/demo/shun.gif` only after a successful recording. It removes the isolated container, image tag and temporary files even on ordinary failures or interruption; Docker may retain reusable image build layers. A Linux engine is mandatory, including when invoking the command on Windows; there is no fallback to recording the host desktop.

Before publishing a regenerated GIF, review it at the README display width (640 px). Confirm each scene has visible results and selection, the history ghost and completion list are readable, the Japanese candidate and preview appear, and the final search uses the changed theme. Check for unintended notices, blank scenes or clipping. The recorder prints dimensions, duration and size. Reproducibility means consistent fixtures and scenario, not byte-identical GIFs across dependency versions or capture timing.
