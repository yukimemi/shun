# CLAUDE.md — shun (瞬)

Project conventions and guidelines for Claude Code.

## Project overview

**shun** is a cross-platform keyboard-driven minimal launcher (like Alfred/Raycast) built with:
- **Backend**: Rust + Tauri v2
- **Frontend**: Svelte 5 (runes: `$state`, `$derived`, `$effect`) + TypeScript
- **Search**: nucleo-matcher (fuzzy/exact)

## Repository layout

```
src/                     # SvelteKit frontend
  routes/+page.svelte    # Single-page UI (all launcher logic lives here)
  lib/utils.js           # Pure frontend helpers: firstSepIdx, isPathQuery, matchKey
  lib/utils.test.js      # Vitest tests for utils
src-tauri/
  src/
    lib.rs               # Tauri app entrypoint, all #[tauri::command]s, plugin setup
    config.rs            # Config struct, defaults, teravars-based loader (discovery/merge/render)
    apps.rs              # App discovery, LaunchItem, resolve_launch, launch_plan, launch_with_extra
    child_process.rs     # Child-only AppImage environment sanitization
    opener.rs            # Linux OS-association opener with sanitized child environment
    app_window.rs        # OS window activate/toggle for per-app hotkeys (activate_or_launch)
    cli.rs               # `shun show|toggle|hotkey <KEY>|install-desktop` parsing (second instances are forwarded to the resident one)
    control.rs           # Linux: public resident D-Bus API, early CLI forwarding, serialized common command execution
    control_activation.rs # Opt-in niri: owned user-session D-Bus activation descriptor, bootstrap-only --resident mode
    niri.rs              # Linux/niri: explicit app-window activate/toggle via niri IPC
    niri_binds.rs        # Opt-in niri=true: validated, atomic synchronization of included shun-binds.kdl
    desktop.rs           # Linux/AppImage: `.desktop` entry + icon self-install
    search.rs            # fuzzy/exact filter via nucleo-matcher
    complete.rs          # Path/list/command completion
    history.rs           # Frecency history (count + last_used)
    utils.rs             # expand_path
  Cargo.toml
  tauri.conf.json        # Tauri config including updater pubkey
.github/workflows/
  ci.yml                 # PR/push to main: frontend + Rust tests
  auto-tag.yml            # Push to main: tag vX.Y.Z if src-tauri/Cargo.toml version changed
  release.yml             # Tag v*.*.*: tests → build → sign → publish
```

## Commands

```bash
cargo make setup     # one-time on clone: pre-push hook + APM install
cargo make check     # fmt + clippy + Rust tests + frontend tests
cargo make fmt       # apply rustfmt
cargo make tauri-dev # npm run tauri dev (shortcut)

# Direct (without cargo-make):
npm run dev          # Start dev server (Tauri hot-reload)
npm run tauri dev    # Launch full Tauri app in dev mode
npm run build        # Build frontend
npm run tauri build  # Production build
npm test             # Vitest (frontend unit tests)
cd src-tauri && cargo test   # Rust unit tests
```

`cargo make setup` is `hook-install` + `apm-install`:

- `hook-install` wires `.git/hooks/pre-push` to `cargo make check`.
- `apm-install` requires the
  [APM](https://github.com/microsoft/apm) CLI on `PATH`
  (`scoop install apm` on Windows, `brew install microsoft/apm/apm`
  on macOS, `pip install apm-cli`, or
  `curl -sSL https://aka.ms/apm-unix | sh`). It runs
  `apm install`, compiling the
  [renri](https://github.com/yukimemi/renri) skill (declared in
  `apm.yml`, pinned to `#main`) into `.claude/skills/` +
  `.gemini/skills/` + `.github/skills/` so AI sessions know how to
  manage worktrees / jj workspaces while developing shun. Lockfile
  is `apm.lock.yaml`. Pinned to `#main`, so `apm install --update`
  always pulls the latest renri skill content.

## Working in this repo with AI agents

- **Read-only inspection** (browsing files, answering questions,
  running read-only commands): no worktree needed; work in the
  existing checkout.
- **Any commit-bound change** — new feature, bug fix, refactor,
  reviewer-feedback fix on an open PR: if you are on the **main
  checkout**, start with `renri add <branch-name>` and move into
  the worktree before committing (`cd "$(renri cd <branch-name>)"`,
  or use the shell wrapper from `renri shell-init` so plain
  `renri cd <name>` cds for you). If you are **already in a
  worktree** (e.g. iterating on an existing PR), keep working
  there. Do **not** edit on the main checkout for non-trivial
  changes.
- **Trivial wording / typo fixes** are the only soft exception, and
  even then `renri add` is cheap enough that defaulting to it is
  fine.

### Backend choice — jj-first

This repo is colocated git+jj. `renri add` defaults to **jj**
(creates a non-colocated jj workspace where `jj` commands work and
`git` does not — see [jj-vcs/jj#8052](https://github.com/jj-vcs/jj/issues/8052)
for why secondary colocation isn't possible yet). Stick to the
default unless there is a specific reason to use git tooling.

```sh
# In a freshly created worktree (default jj backend):
jj st                                               # status
jj describe -m "feat: ..."                          # set @-commit description
jj git push --bookmark <branch-name> --allow-new    # first push of a new branch
jj git push --bookmark <branch-name>                # subsequent pushes
```

`renri --vcs git add <branch-name>` is the override and exists for
genuine git-CLI-only needs (git submodule, native git2 tooling,
git-only hooks). Do **not** reach for it out of git-CLI familiarity
— prefer learning the equivalent jj commands.

### Cleanup after merge

After the PR merges and you've pulled the change into main:

- `renri remove <branch>` — removes a single worktree. Calls
  `git worktree remove` or `jj workspace forget` as appropriate,
  then deletes the directory. Refuses to remove the main worktree.
- `renri prune` — best-effort GC across the repo. Git: removes
  worktree metadata for already-deleted directories. jj: forgets
  workspaces whose root path is gone (the missing
  `jj workspace prune` analog).

Run `renri prune` periodically — especially after manually
`rm -rf`-ing worktree dirs without going through `renri remove`.

### Hooks in worktrees

The pre-push hook installed by `cargo make hook-install` lives in
the **main repo's** `.git/hooks/pre-push`.

- **git worktrees** share that hook directory, so plain `git push`
  from a worktree triggers `cargo make check` automatically.
- **jj workspaces** route their pushes through `jj git push`, which
  uses libgit2 directly and **does not fire git hooks**. From a jj
  workspace, run `cargo make check` manually before
  `jj git push --bookmark <branch-name>` — there is no automatic gate.

### Post-create automation (`cargo make on-add`)

`renri.toml` declares a `[[hooks.post_create]]` that runs
`cargo make on-add` immediately after `renri add` finishes. The
default chain is:

- `apm install --update` — refresh the renri skill so AI agents in
  the new worktree see the latest guidance.
- `vcs-fetch` — `jj git fetch` in a jj workspace, `git fetch`
  otherwise; cleans up subsequent rebase / merge.

Add per-repo extras (e.g. `cargo fetch`, `npm install`) by extending
`[tasks.on-add]`'s dependency list in `Makefile.toml`.

## Key architecture

### State management (Rust)
- `Arc<Mutex<Option<ItemCache>>>` shared across commands via `tauri::State`
- `refresh_cache_bg()` spawns a background thread to rebuild cache
- Cache is refreshed: on startup, on hide, after each launch

### Templates and config loading (Tera 2 via teravars)
- Config discovery, merge, rendering and diagnostics are owned by `teravars` (`MergeBeforeRender`;
  see `config.rs::load_options`). Only the native default `config.toml` creation, the dangling
  `config.local.toml` skip and the UI listing (`extra_config_files_in`, alphabetical) are shun code.
- `args`, `args_list` and `file_*` are deferred at load and finished at launch by
  `apps::resolve_launch`, which uses Tera's `get_template_variables` (not text scanning) to decide
  whether `path`/`args` consumed the extra args. `launch_with_extra` and the history/URL paths in
  `lib.rs::launch_item` all go through it; `apps::launch_plan` exposes the final `Command`.
- Templates are native Tera 2 with official date and urlencode helpers enabled through
  teravars; no direct template-engine or date dependency. `now` is explicitly deferred at
  config load. Launch resolution is fallible, and history is recorded only after dispatch succeeds.

### Item sources
- `ItemSource::Apps` — `[[apps]]` entries in config.toml
- `ItemSource::Scan` — discovered from `[[scan_dirs]]`
- `ItemSource::History` — previous launches with extra args (`path\targs` key)
- `ItemSource::Url` — protocol URL inputs (`https:`, `mailto:`, `ms-teams:`, etc.; excludes drive paths and `shell:`)
- `ItemSource::Path` — filesystem paths (`~/...`, `C:/...`)

### Keybindings
- Defined in `config::Keybindings` with serde defaults
- Serialized to frontend via `get_config` command on mount
- Matched in frontend using `matchKey(e, binding)` from `#lib/utils.js`
- Format: `"Ctrl+n"`, `"Alt+Space"`, `"Shift+Enter"`, `"Escape"`

### Per-app hotkeys
- `[[apps]]` entries can carry an optional `hotkey` (`Shortcut` string) + `hotkey_mode`
  (`"launch"` default | `"activate"` | `"toggle"`) — see `config::AppHotkeyMode`
- `lib.rs::plan_hotkey_registrations()` is a pure function (`Config` → `HotkeyPlan`) that
  resolves the launch key + all app hotkeys into one `Shortcut` set, skipping invalid strings
  and later-defined conflicts (launch always wins; app hotkeys are first-registered-wins in
  config order). Fully unit-testable without a running Tauri app — see `hotkey_plan_tests`
- `lib.rs::register_shortcuts()` calls `plan_hotkey_registrations()` once and registers
  everything; called from both `setup()` and the `/reload` command right after
  `unregister_all()`, so the two paths can't drift
- Match target for all OSes = `window_app` else the stem of `path` (never `name`), resolved by `app_window::resolve_window_app`; macOS checks "is running" first and returns NotFound so `path` is launched
- `app_window::activate_or_launch(item, window, toggle)` implements `activate`/`toggle`: Windows uses
  `EnumWindows` + exe-name (+ optional `window_title` substring) matching (via the `windows` crate);
  macOS uses `NSWorkspace`/`NSRunningApplication` (objc2-app-kit) directly for whole-app
  activate/hide — no subprocess, no Accessibility permission — matching by localized display name
  or locale-independent `.app` file stem; if `window_title` is set, macOS instead uses the
  Accessibility API (`accessibility-sys`, raw `AXUIElement*` calls) to find/raise/minimize that one
  specific window (falls back to whole-app behavior with a logged warning if Accessibility isn't
  granted); if `AXWindows` can't be read for a running app, `activate()` retries once after 150 ms, then
  `ActivateOutcome::EnumerationFailed` → warn and do nothing (no launch, no whole-app activate); Linux uses niri's IPC (`niri.rs`, `NIRI_SOCKET`) and otherwise shells out to `wmctrl` (X11 only). Unsupported-platform/window-not-found falls back to
  `apps::launch()`; on macOS, a found app/window whose operation itself fails does *not* fall back
  (would duplicate an already-running app) — see the README's "Per-app global hotkeys" section for
  per-OS constraints
- Wayland compositor binds call the public resident API through `busctl --user --quiet call`:
  bus `com.yukimemi.shun.Control`, path `/com/yukimemi/shun/Control`, interface
  `com.yukimemi.shun.Control1`; `Show()`, `Toggle()`, `Hotkey(key: string)`.
  `control.rs` owns ABI constants. Warm keys spawn only the D-Bus client, never shun/GTK.
  Methods serialize operations through the common `execute_command` in `lib.rs` and report
  invalid/unregistered keys or failed operations as D-Bus errors, without retries/debounce.
  Early Linux CLI forwarding checks name ownership without activation before config/cache/GTK
  initialization. An absent owner or a failure before command delivery permits normal GUI startup;
  errors after attempted delivery must not replay an action. Control API registration
  failures warn and leave the command worker available. The single-instance plugin remains
  the process-ownership guard.
  By default compositor config is untouched.
  Top-level `niri = true` opts into `niri_binds` synchronization on startup and `/reload`.
  Require one existing top-level `include "shun-binds.kdl"`; replace only that dedicated file.
  Never rewrite the main config or insert include lines/region markers.
  Parse KDL to redirect that include in a temporary sibling main-config copy to staged binds,
  validate the whole config with `niri validate`, check both live files for concurrent edits,
  then atomically replace the resolved binds target (preserve symlinks/permissions).
  Missing/duplicate includes or validation failure must not change either live file.
  `control_activation::install()` installs `dbus-1/services/com.yukimemi.shun.Control.service`
  under the XDG data directory only within opted-in niri sync. `Exec` uses `desktop::exe_path`
  with only `cli::RESIDENT_ARG` (`--resident`), never an action argument. This explicit
  bootstrap-only mode performs no operation in either startup or secondary forwarding,
  including while another instance is acquiring the control name. The queued public
  method is the sole cold-start action.
  Escape two layers (D-Bus service string, then argv parser), not `.desktop` field codes or
  a shell; preserve user descriptors lacking the generated marker, symlinks and permissions,
  and stage on the resolved target filesystem before atomic replacement.
  `niri = false` stops syncing and does not clear existing bindings or activation descriptors.
  Never call the single-instance plugin's private D-Bus API directly or reclaim focus on blur.
  `native_shortcuts_available()` skips the X11 global-shortcut plugin and registration/reload
  calls in Wayland sessions. Windows/macOS/native X11 retain native shortcut registration.
  Native callbacks share one handler with an owned operation and an in-flight guard;
  Linux queues that operation through the resident FIFO. Captured app entries/modes
  survive config edits until `/reload`; execution still applies current overrides.
- `frontend_delivery.rs` retains show notifications until `frontend_ready`, invoked only
  after the frontend registers `show-launcher`. Readiness only delivers UI state when
  the window is visible; it never shows/focuses a native window. Startup needs no sleep.
  Hotkey/bootstrap startup suppresses automatic config-warning windows.
  `find_hotkey_target()` and niri generation share `plan_hotkey_registrations()` precedence.
  `desktop_integration` controls only AppImage desktop entry/icon installation.

### Ghost text
- Search mode: `searchGhostSuffix` — triggers when `candidate.path.startsWith(query)`
- Args mode: `ghostSuffix` — from `allCompletions[completionIndex]`
- `lastArgsGhost` — first args history entry shown before user types

### Rounded window
- Window is `decorations:false` + `transparent:true`. Windows DWM rounds it; on macOS/Linux the frontend sets `html[data-rounded]` (via the `should_round_corners` command, before the first `await` in `onMount`) and `main` gets `border-radius: 10px`
- macOS transparency needs `app.macOSPrivateApi` in `tauri.conf.json` **and** the `macos-private-api` feature on `tauri` in `Cargo.toml` — keep both together
- Linux returns `is_composited()`; no compositor → stays square (no black corners)

### Auto-update
- `tauri-plugin-updater` checks GitHub releases on startup (background async)
- Emits `update-available` event with new version string to frontend
- `/update` slash command downloads, installs, and restarts
- Signing key: `~/.tauri/shun.key` (pubkey in `tauri.conf.json`; private key in `TAURI_SIGNING_PRIVATE_KEY` GitHub secret)

## CI/CD

- **CI** (`ci.yml`): runs on push/PR to `main` — frontend tests (`npm test`) + Rust tests (`cargo test`) on ubuntu + windows
- **Auto-tag** (`auto-tag.yml`): runs on push to `main` — if the commit changed `version` in
  `src-tauri/Cargo.toml`, creates and pushes a `vX.Y.Z` tag using the `RELEASE_TAG_TOKEN` PAT
  secret (not the default `GITHUB_TOKEN`, which GitHub blocks from triggering downstream
  workflows). Idempotent (skips if the tag already exists); fails loudly if
  `RELEASE_TAG_TOKEN` is unset — see `docs/SETUP.md`
- **Release** (`release.yml`): triggered by the `v*.*.*` tag that `auto-tag.yml` pushes (or a
  manually pushed tag); tests must pass before build; `tauri-action` builds, signs, and
  publishes; generates `latest.json` for auto-update

### Tagging a release

Releases are tag-triggered and the tag is now created automatically — you should rarely need to
tag by hand. The flow is:

1. In your feature/fix PR (or a dedicated release PR), bump the version in all three files
   together: `package.json`, `src-tauri/tauri.conf.json`, `src-tauri/Cargo.toml` (and let
   `cargo check`/`cargo build` in `src-tauri` update `Cargo.lock`'s `shun` entry to match).
   Patch bump (`x.x.N`) for bug fixes, minor bump (`x.N.0`) for new features.
2. Merge the PR to `main`.
3. `auto-tag.yml` detects the `src-tauri/Cargo.toml` version change and pushes `vX.Y.Z`
   automatically, which triggers `release.yml`.
4. Watch the Actions tab — if `RELEASE_TAG_TOKEN` isn't configured, `auto-tag.yml` fails
   loudly instead of silently skipping the tag.

`src-tauri/Cargo.toml` is the source of truth for the tag version; if the three files drift,
`auto-tag.yml` still tags (logging a `::warning::`) and `release.yml`'s `Update version from
tag` step forces all three back in sync from the tag name.

Manual tagging still works as a fallback (e.g. if `auto-tag.yml` can't run):
```bash
git tag v1.2.3 && git push origin main && git push origin v1.2.3
```
`release.yml`'s own version-bump commit step also still runs as a fallback for main being behind
the tag, but under normal operation (version bumped in the PR) it's a no-op.

### Version update in release
Uses `perl -i -pe` (not `sed -i`) — macOS BSD sed doesn't support `-i ''` in the same way.

## Config file

Auto-created at first launch:
- Windows: `%APPDATA%\shun\config.toml`
- macOS: `~/Library/Application Support/shun/config.toml`
- Linux: `~/.config/shun/config.toml`

## Testing

### Rust tests (184 on macOS/Linux; 198 on Windows)
Each module has a `#[cfg(test)]` block:
- `config.rs` — defaults, TOML parsing, keybinding overrides, `hotkey`/`hotkey_mode` parsing
- `search.rs` — fuzzy/exact/migemo filter
- `complete.rs` — split_last_token, sort_completions, complete_path (uses `tempfile`)
- `history.rs` — sort_key, serde roundtrip, combined key format
- `utils.rs` — expand_path variants; `macos_app_bundle_root` path-resolution (OS-independent
  `PathBuf` logic, runs on any CI platform — the `xattr`-spawning call site in `lib.rs` itself
  is `#[cfg(target_os = "macos")]` and untested outside macOS)
- `apps.rs` — is_url, is_path, launch_with_extra
- `lib.rs::hotkey_plan_tests` — `plan_hotkey_registrations()`: defaults, per-app hotkey
  planning, invalid-shortcut warnings, launch/app and app/app conflict resolution
- `app_window.rs::resolve_window_app` (OS-independent) is unit-tested; the OS window operations themselves are not (`EnumWindows` /
  `NSWorkspace` / `wmctrl`) aren't practically unit-testable; verify `activate`/`toggle`
  manually per-OS

### Frontend tests (142 total)
`src/lib/utils.test.js` covers pure frontend helpers including `firstSepIdx`, `isPathQuery`, `isUrlQuery`, `matchKey`, and `shouldBypassTemplate`. URL detection shares protocol, drive-path, shell-folder, and whitespace cases with Rust.

Do not mock these — they are pure functions with no Tauri dependencies.

## Git workflow

- **Never commit directly to `main`** — all code changes must go through a pull request (automated release commits and version bumps by CI are exempt)
- Create a feature branch, commit there, then open a PR with `gh pr create`
- PR titles and bodies must be written in English

## Coding conventions

- Keep all launcher UI logic in `+page.svelte`; extract **pure** functions to `src/lib/utils.js` only when they need to be tested independently (Tauri imports block Vitest)
- Rust: one file per concern; add `#[cfg(test)]` tests in the same file
- Route new Linux external subprocesses through `crate::child_process::command`;
  for commands built by another API, apply `crate::child_process::sanitize` before spawning.
  Keep sanitation child-only: the running app still needs its AppImage environment.
- Do not use `sed -i` in shell scripts or CI — use `perl -i -pe` for cross-platform compatibility
- `releaseDraft: false` in tauri-action — tests gate the build so no manual publish needed
- README keybindings table and `config.toml` example must be kept in sync with `config.rs` defaults whenever keybindings change
- README slash commands table must be updated whenever a new slash command is added

### Svelte 5 $state pitfall

Only use `$state` for values that are **read reactively** (in templates, `$derived`, or `$effect`). Applying `$state` to a variable that is only written imperatively (internal counters, caches, etc.) will register it as a dependency of any `$effect` that reads it, causing that effect to re-run on every write — creating a reactive loop.

Real example: making `currentWidth` a `$state` caused `resizeForSearch` to track it as a dependency of the resize `$effect`; every `_setSize` call wrote `currentWidth`, re-triggering the effect infinitely.

**AI review tools (coderabbit, etc.) are not always right.** Even a "follow Svelte 5 conventions and use `$state`" suggestion must be verified for side-effects before applying.

## Auto-update notes

- `tauri.conf.json` must have `bundle.createUpdaterArtifacts: true` — without this, tauri-action silently skips `latest.json` with "Signature not found"
- Use `tauri-apps/tauri-action@v0.6` (not `@v0`) — v0.6 properly supports Tauri v2 updater
- Signing key: `~/.tauri/shun.key` (pubkey in `tauri.conf.json`; private key in `TAURI_SIGNING_PRIVATE_KEY` GitHub secret, no password)
- `latest.json` is auto-generated and uploaded by tauri-action to each release
- The Tauri updater's signing key (`tauri.conf.json` pubkey / `TAURI_SIGNING_PRIVATE_KEY`)
  verifies the update payload itself and is unrelated to Apple code signing / notarization —
  shun's macOS builds have neither, so the `.app` bundle is unsigned from Gatekeeper's
  perspective even though updater payloads are cryptographically verified
- macOS `InstallMethod::Standard` (the curl/dmg install path): since the distributed `.app` is
  unsigned, the quarantine attribute (`com.apple.quarantine`) that macOS attaches on download
  persists into the update-replaced bundle and silently blocks the post-update `app.restart()`
  under Gatekeeper. `install_update()` strips it via `xattr -dr com.apple.quarantine` right
  after `download_and_install()` and right before `app.restart()` (best-effort — logs a warn
  and continues on failure, never blocks the update). `xattr` runs under a 15s bounded wait
  (`MACOS_QUARANTINE_STRIP_TIMEOUT`) and is killed if it exceeds that, so a stuck/hung `xattr`
  (e.g. I/O stall on the bundle's filesystem) can't block `app.restart()` forever. See README's
  macOS install note.

## Current status (2026-03-22)

- Latest tag: **v1.9.1**
- Auto-update fully working: `latest.json` generated, signatures present
- Portable self-update working: `portable.txt` in zip triggers zip-download path
- Download progress display working: `update-progress` events shown in query
- Renovate auto-merge enabled for patch/minor updates
- Version files (package.json, tauri.conf.json, Cargo.toml) auto-committed back to main after each release
- System tray icon with Show / Config / Exit menu
- `[vars]` section in config for user-defined Tera template variables (`{{ vars.my_var }}`)
- Config items use `item.name` as history key (distinguishes apps sharing the same executable)
- Pre-push hook in `.claude/settings.json`: cargo fmt --check, cargo clippy -D warnings, npm test
- Migemo search mode: `rustmigemo` (Rust) + `jsmigemo` (JS); dict bundled as `public/migemo-compact-dict.bin` via `include_bytes!`
- `shouldBypassTemplate` in utils.js: history+template bypass detection
- Per-app global hotkeys: `[[apps]].hotkey` + `hotkey_mode` (`launch`/`activate`/`toggle`);
  Windows and macOS fully supported via `app_window.rs`, Linux is best-effort (wmctrl)
  and fall back to `launch` when unsupported — see README "Per-app global hotkeys"
- Rust tests: 184 on macOS/Linux; 198 on Windows / Frontend tests: 142 total
