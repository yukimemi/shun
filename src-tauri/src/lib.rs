use parking_lot::Mutex;
use std::sync::Arc;

use futures_util::StreamExt;
use log::{debug, info};
use std::sync::atomic::AtomicBool;
use std::sync::atomic::{AtomicU64, Ordering};
use tauri::menu::{Menu, MenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{Emitter, Manager};
use tauri_plugin_autostart::ManagerExt;
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};
use tauri_plugin_updater::UpdaterExt;

mod app_window;
mod apps;
mod child_process;
mod cli;
mod complete;
mod config;
#[cfg(target_os = "linux")]
mod control;
#[cfg(target_os = "linux")]
mod control_activation;
#[cfg(target_os = "linux")]
mod desktop;
mod diag;
mod frontend_delivery;
mod history;
#[cfg(target_os = "windows")]
mod kbhook;
mod migemo;
#[cfg(target_os = "linux")]
mod niri;
#[cfg(target_os = "linux")]
mod niri_binds;
mod opener;
mod search;
mod utils;

// --- キャッシュ ---

struct ItemCache {
    config: config::Config,
    items: Vec<apps::LaunchItem>,
}

type CacheState = Arc<Mutex<Option<ItemCache>>>;

fn build_cache() -> ItemCache {
    info!("build_cache: start");
    let (config, _warnings) = config::load_config();
    let items = apps::collect_items(&config);
    info!("build_cache: done ({} items)", items.len());
    ItemCache { config, items }
}

fn refresh_cache_bg(cache: CacheState) {
    info!("refresh_cache_bg: spawning background thread");
    std::thread::spawn(move || {
        let new = build_cache();
        *cache.lock() = Some(new);
        info!("refresh_cache_bg: cache updated");
    });
}

// --- コマンド ---

#[derive(serde::Serialize)]
struct ConfigAndWarnings {
    config: config::Config,
    warnings: Vec<(String, String)>,
}

/// Whether the frontend should round the window corners itself.
/// Windows: DWM already rounds undecorated windows. macOS: always (private-API
/// transparency). Linux: only when a compositor is running, otherwise the
/// transparent corners would render black.
#[tauri::command]
fn should_round_corners(window: tauri::WebviewWindow) -> bool {
    #[cfg(windows)]
    {
        let _ = window;
        false
    }
    #[cfg(target_os = "macos")]
    {
        let _ = window;
        true
    }
    #[cfg(target_os = "linux")]
    {
        use gtk::prelude::WidgetExt;
        window
            .gtk_window()
            .ok()
            .and_then(|w| w.screen())
            .map(|s| s.is_composited())
            .unwrap_or(false)
    }
    #[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
    {
        let _ = window;
        false
    }
}

#[tauri::command]
fn get_config_and_warnings(state: tauri::State<WarningsState>) -> ConfigAndWarnings {
    let (config, config_warnings) = config::load_config();
    let runtime_warnings = state.lock().clone();

    // launch key の警告を毎回動的チェック（config 修正後に /reload なしで即消えるよう）
    let launch_key = &config.keybindings.launch;
    let launch_warnings: Vec<(String, String)> = match launch_key.parse::<Shortcut>() {
        Err(_) => {
            let fallback = config::default_launch();
            vec![(
                "config.toml".to_string(),
                format!(
                    "keybindings.launch = \"{launch_key}\": invalid shortcut — falling back to \"{fallback}\""
                ),
            )]
        }
        Ok(s) if s.mods.intersects(Modifiers::SUPER | Modifiers::META) => vec![(
            "config.toml".to_string(),
            format!(
                "keybindings.launch = \"{launch_key}\": Windows/Meta key may be intercepted by the OS"
            ),
        )],
        Ok(_) => vec![],
    };

    // apps[].hotkey のパースエラー・衝突も毎回動的チェック
    let app_hotkey_warnings: Vec<(String, String)> = plan_hotkey_registrations(&config)
        .warnings
        .into_iter()
        .map(|w| ("config.toml".to_string(), w))
        .collect();

    ConfigAndWarnings {
        config,
        warnings: [
            config_warnings,
            runtime_warnings,
            launch_warnings,
            app_hotkey_warnings,
        ]
        .concat(),
    }
}

#[tauri::command]
fn get_apps() -> Vec<apps::LaunchItem> {
    let (config, _) = config::load_config();
    let hist = history::load();
    let mut items = apps::collect_items(&config);
    sort_items(&mut items, &hist, &config);
    items
}

#[tauri::command]
fn search_items(
    query: String,
    search_mode: Option<String>,
    sort_order: Option<String>,
    state: tauri::State<CacheState>,
) -> Vec<apps::LaunchItem> {
    let (config, mut items) = {
        let cache = state.lock();
        match cache.as_ref() {
            Some(c) => (c.config.clone(), c.items.clone()),
            None => {
                drop(cache);
                let c = build_cache();
                let result = (c.config.clone(), c.items.clone());
                *state.lock() = Some(c);
                result
            }
        }
    };

    let effective_search_mode = search_mode
        .as_deref()
        .and_then(|s| serde_json::from_value(serde_json::Value::String(s.to_string())).ok())
        .unwrap_or(config.search_mode.clone());
    let effective_sort_order = sort_order
        .as_deref()
        .and_then(|s| serde_json::from_value(serde_json::Value::String(s.to_string())).ok())
        .unwrap_or(config.sort_order.clone());

    // history は軽いので毎回ロード（起動直後も正確な順序に）
    let hist = history::load();
    sort_items_with_order(&mut items, &hist, &effective_sort_order);

    if query.is_empty() {
        return items;
    }
    search::filter(&items, &query, &effective_search_mode)
}

fn sort_items(items: &mut [apps::LaunchItem], hist: &history::History, config: &config::Config) {
    sort_items_with_order(items, hist, &config.sort_order);
}

fn sort_items_with_order(
    items: &mut [apps::LaunchItem],
    hist: &history::History,
    sort_order: &config::SortOrder,
) {
    items.sort_by(|a, b| {
        let a_key = a.history_lookup_key();
        let b_key = b.history_lookup_key();
        let (ac, at) = history::sort_key(hist, a_key);
        let (bc, bt) = history::sort_key(hist, b_key);
        if ac == 0 && bc == 0 {
            return a.name.to_lowercase().cmp(&b.name.to_lowercase());
        }
        match sort_order {
            config::SortOrder::CountFirst => bc.cmp(&ac).then(bt.cmp(&at)),
            config::SortOrder::RecentFirst => bt.cmp(&at).then(bc.cmp(&ac)),
        }
    });
}

#[derive(serde::Serialize)]
struct CompleteResult {
    prefix: String,
    completions: Vec<String>,
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
fn complete_path(
    input: String,
    completion_type: config::CompletionType,
    completion_list: Vec<String>,
    completion_command: Option<String>,
    workdir: Option<String>,
    item_args: Option<Vec<String>>,
    completion_search_mode: Option<config::SearchMode>,
    state: tauri::State<CacheState>,
) -> CompleteResult {
    let (vars, global_search_mode) = {
        let cache = state.lock();
        let vars = cache
            .as_ref()
            .map(|c| c.config.vars.clone())
            .unwrap_or_default();
        let mode = cache
            .as_ref()
            .map(|c| c.config.search_mode.clone())
            .unwrap_or_default();
        (vars, mode)
    };
    // per-app override があればそちらを、なければグローバル設定を使う
    let search_mode = completion_search_mode
        .as_ref()
        .unwrap_or(&global_search_mode);
    // テンプレート args から {{ args }} 前の固定部分をベースパスとして抽出
    let base_path = item_args
        .as_deref()
        .and_then(|a| extract_template_base_path(a, &vars));
    let (prefix, completions) = complete::complete(
        &input,
        &completion_type,
        &completion_list,
        &completion_command,
        &workdir,
        base_path.as_deref(),
        search_mode,
    );
    CompleteResult {
        prefix,
        completions,
    }
}

/// `args` テンプレートの最初の要素から `{{ args }}` 前の固定プレフィックスを取得・展開する
/// 例: `["{{ vars.src_dir }}/{{ args }}"]` → `Some("~/src/")` (vars展開済み)
fn extract_template_base_path(
    args: &[String],
    vars: &std::collections::HashMap<String, String>,
) -> Option<String> {
    let first = args.first()?;
    let pos = first.find("{{ args }}")?;
    let prefix = &first[..pos];
    if prefix.is_empty() {
        return None;
    }
    let ctx = apps::build_template_context(&[], vars, None);
    let rendered = apps::render_template(prefix, &ctx);
    let rendered = rendered.replace('\\', "/");
    if !rendered.ends_with('/') {
        Some(format!("{}/", rendered))
    } else {
        Some(rendered)
    }
}

#[tauri::command]
fn launch_item(
    item: apps::LaunchItem,
    extra_args: Option<Vec<String>>,
    state: tauri::State<CacheState>,
) -> Result<(), String> {
    let extra = extra_args.unwrap_or_default();

    let (vars, history_max_items) = {
        let cache = state.lock();
        let vars = cache
            .as_ref()
            .map(|c| c.config.vars.clone())
            .unwrap_or_default();
        let max = cache
            .as_ref()
            .map(|c| c.config.history_max_items)
            .unwrap_or(1000);
        (vars, max)
    };

    // history 記録
    if !extra.is_empty() && item.history_key.is_none() {
        // args ありで新規実行: combined key のみ記録（base は last_args だけ更新）
        // base も同時に record すると同じ秒になり recent_first の tiebreaker で base が勝ってしまうため
        // item.args にテンプレートが含まれる場合は展開した結果を記録する
        let history_args: Vec<String> = if item.args.iter().any(|a| utils::has_template_syntax(a)) {
            let ctx = apps::build_template_context(&extra, &vars, item.source_file.as_deref());
            item.args
                .iter()
                .map(|a| apps::render_template(a, &ctx))
                .collect()
        } else {
            item.args.iter().chain(extra.iter()).cloned().collect()
        };
        // Config アイテムは name をキーに記録する（同じ exe を使う別エントリと区別するため）
        let record_key = item.history_lookup_key();
        history::record_args(record_key, &history_args, history_max_items);
    } else {
        // args なし or History アイテムの再実行: そのままのキーで記録
        // Config アイテムは name をキーにする（同じ exe を共有する別アプリを区別するため）
        let record_key = item.history_lookup_key();
        history::record(record_key, history_max_items);
    }

    // 起動後にキャッシュを更新（次回表示時に history items が反映される）
    refresh_cache_bg(Arc::clone(state.inner()));

    // extra_args があればテンプレートを展開してから path を確定
    // History アイテムは extra が空でも item.args にすでに引数が入っているので使う
    let template_args = if !extra.is_empty() {
        extra.clone()
    } else {
        item.args.clone()
    };
    let path = if utils::has_template_syntax(&item.path) {
        let ctx = apps::build_template_context(&template_args, &vars, item.source_file.as_deref());
        apps::render_template(&item.path, &ctx)
    } else {
        item.path.clone()
    };

    if apps::is_url(&path) {
        // The Rust opener API uses OS handlers directly; URL scopes only apply to IPC calls.
        crate::opener::open_url(&path)
    } else if matches!(item.source, apps::ItemSource::Path) && extra.is_empty() {
        // args なし → OS 関連付けで開く（フォルダ、ドキュメント等）
        let expanded = utils::expand_path(path.trim_end_matches('/'));
        // Windows: shell: 特殊フォルダは explorer.exe 経由で起動
        #[cfg(target_os = "windows")]
        if apps::is_shell_prefix(&expanded) {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x08000000;
            return std::process::Command::new("explorer.exe")
                .arg(&expanded)
                .creation_flags(CREATE_NO_WINDOW)
                .spawn()
                .map(|_| ())
                .map_err(|e| e.to_string());
        }
        // Windows: 内部正規化（/ 統一）を OS ネイティブ形式（\）に戻す
        #[cfg(target_os = "windows")]
        let expanded = expanded.replace('/', "\\");
        crate::opener::open_path(expanded)
    } else {
        apps::launch_with_extra(&item, extra, &vars)
    }
}

#[tauri::command]
fn get_last_args(path: String) -> Option<String> {
    history::get_last_args(&path)
}

#[tauri::command]
fn get_args_history(path: String) -> Vec<String> {
    let hist = history::load();
    let (config, _) = config::load_config();

    let mut entries: Vec<(String, u32, u64)> = hist
        .entries
        .iter()
        .filter_map(|entry| {
            if entry.key == path {
                entry
                    .args
                    .as_ref()
                    .map(|args| (args.join(" "), entry.count, entry.last_used))
            } else {
                None
            }
        })
        .collect();

    entries.sort_by(|(_, ac, at), (_, bc, bt)| match config.sort_order {
        config::SortOrder::CountFirst => bc.cmp(ac).then(bt.cmp(at)),
        config::SortOrder::RecentFirst => bt.cmp(at).then(bc.cmp(ac)),
    });

    entries.into_iter().map(|(args, _, _)| args).collect()
}

fn apply_autostart(app: &tauri::AppHandle, want_enabled: bool) {
    let mgr = app.autolaunch();
    let is_enabled = mgr.is_enabled().unwrap_or(false);
    if want_enabled && !is_enabled {
        if let Err(e) = mgr.enable() {
            log::warn!("autostart enable failed: {e}");
        }
    } else if !want_enabled && is_enabled {
        if let Err(e) = mgr.disable() {
            log::warn!("autostart disable failed: {e}");
        }
    }
}

/// ホットキー登録計画: launch キー + 各 `[[apps]].hotkey` を1つの `Shortcut` 集合に解決する。
struct HotkeyPlan {
    launch: Shortcut,
    apps: Vec<AppHotkeyPlan>,
    /// 無効な hotkey 文字列・衝突などの警告（人間可読メッセージ）
    warnings: Vec<String>,
}

struct AppHotkeyPlan {
    shortcut: Shortcut,
    entry_index: usize,
    mode: config::AppHotkeyMode,
}

/// `config` から実際に登録すべきショートカットの集合を組み立てる純関数。
/// Tauri アプリを起動せずにテストできるよう、OS 登録処理からは切り離してある。
///
/// 優先順位: launch キーが最優先（無効なら `config::default_launch()` にフォールバック）。
/// `[[apps]]` は config 上の登場順で処理し、launch または既出の app hotkey と
/// `Shortcut`（パース後の mods+key、文字列表記の揺れを吸収）が衝突する場合は
/// 後発をスキップして警告する。
fn plan_hotkey_registrations(config: &config::Config) -> HotkeyPlan {
    let mut warnings = Vec::new();
    let mut seen: std::collections::HashSet<Shortcut> = std::collections::HashSet::new();

    let launch_key = &config.keybindings.launch;
    let launch = launch_key.parse::<Shortcut>().unwrap_or_else(|_| {
        // 無効なキー文字列 → デフォルト (Ctrl+Space) にフォールバック。
        // 警告は get_config_and_warnings() が動的に生成するのでここでは積まない。
        config::default_launch()
            .parse::<Shortcut>()
            .expect("default launch shortcut must be a valid Shortcut")
    });
    seen.insert(launch);

    let mut apps = Vec::new();
    for (entry_index, app) in config.apps.iter().enumerate() {
        let Some(raw) = app.hotkey.as_deref().filter(|h| !h.trim().is_empty()) else {
            continue;
        };
        let shortcut = match raw.parse::<Shortcut>() {
            Ok(s) => s,
            Err(e) => {
                warnings.push(format!(
                    "apps[{entry_index}] \"{}\" hotkey \"{raw}\": invalid shortcut ({e}), skipping",
                    app.name
                ));
                continue;
            }
        };
        if !seen.insert(shortcut) {
            warnings.push(format!(
                "apps[{entry_index}] \"{}\" hotkey \"{raw}\": conflicts with an already-registered shortcut, skipping",
                app.name
            ));
            continue;
        }
        apps.push(AppHotkeyPlan {
            shortcut,
            entry_index,
            mode: app.hotkey_mode.clone(),
        });
    }

    HotkeyPlan {
        launch,
        apps,
        warnings,
    }
}

/// ホットキー押下時に呼ばれるハンドラ。
type HotkeyHandler = Arc<dyn Fn() + Send + Sync>;

/// `shortcut` を登録する。`RegisterHotKey` 系の登録が失敗した場合（修飾なし F12 は
/// OS 予約、他アプリが使用中など）、Windows では低レベルキーボードフックで代替する。
fn register_hotkey(
    app: &tauri::AppHandle,
    shortcut: Shortcut,
    handler: HotkeyHandler,
) -> Result<(), String> {
    let h = Arc::clone(&handler);
    let result = app
        .global_shortcut()
        .on_shortcut(shortcut, move |_app, _shortcut, event| {
            if event.state == ShortcutState::Pressed {
                h();
            }
        });
    match result {
        Ok(()) => Ok(()),
        #[cfg(target_os = "windows")]
        Err(e) => {
            log::info!("register_hotkey: {shortcut:?} rejected ({e}), using keyboard hook");
            kbhook::register(shortcut, handler)
                .map_err(|hook_err| format!("{e}; keyboard hook fallback failed: {hook_err}"))
        }
        #[cfg(not(target_os = "windows"))]
        Err(e) => {
            drop(handler);
            Err(e.to_string())
        }
    }
}

/// launch キーの処理（ランチャーウィンドウの表示/非表示トグル）。
fn on_launch_hotkey(app: &tauri::AppHandle) -> Result<(), String> {
    let window = app
        .get_webview_window("main")
        .ok_or_else(|| "main window is unavailable".to_string())?;
    if window.is_visible().map_err(|e| e.to_string())? {
        debug!("shortcut: window visible → hide");
        window.hide().map_err(|e| e.to_string())?;
        refresh_cache_bg(Arc::clone(app.state::<CacheState>().inner()));
        Ok(())
    } else {
        debug!("shortcut: window hidden → show");
        show_launcher(app)
    }
}

/// ランチャーウィンドウを表示する。表示位置は /save position・/reset position などフロント側
/// からの変更を拾うため毎回ディスクから読み直す。呼び出し元は main thread で呼ばないこと
/// （ディスク I/O を行う）。
fn show_launcher(app: &tauri::AppHandle) -> Result<(), String> {
    let window = app
        .get_webview_window("main")
        .ok_or_else(|| "main window is unavailable".to_string())?;
    let cfg = config::load_config().0;
    position_window(&window, &cfg, cfg.window_width as f64);
    window.show().map_err(|e| e.to_string())?;
    window.set_focus().map_err(|e| e.to_string())?;
    let state = app.state::<Mutex<frontend_delivery::FrontendDelivery>>();
    let mut delivery = state.lock();
    if delivery.shown() {
        window
            .emit("show-launcher", ())
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// The frontend registers its show listener before acknowledging readiness.
/// Deliver only UI state: never show or focus a native window from this handshake.
#[tauri::command]
async fn frontend_ready(app: tauri::AppHandle) -> Result<(), String> {
    let window = app
        .get_webview_window("main")
        .ok_or("main window is unavailable")?;
    let state = app.state::<Mutex<frontend_delivery::FrontendDelivery>>();
    let mut delivery = state.lock();
    if delivery.ready(window.is_visible().map_err(|e| e.to_string())?) {
        window
            .emit("show-launcher", ())
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// `hotkey <KEY>` が指す動作。
#[derive(Debug, PartialEq)]
enum HotkeyTarget {
    /// launch キー（ランチャーの表示/非表示）
    Launch,
    /// `config.apps[index]` の hotkey
    App(usize, config::AppHotkeyMode),
}

/// `key`（config に書かれた hotkey 文字列）に対応する動作を、実際に登録される
/// ホットキー集合（`plan_hotkey_registrations`）から探す。無効な文字列・未登録なら `None`。
fn find_hotkey_target(config: &config::Config, key: &str) -> Option<HotkeyTarget> {
    let wanted = key.parse::<Shortcut>().ok()?;
    let plan = plan_hotkey_registrations(config);
    if wanted == plan.launch {
        return Some(HotkeyTarget::Launch);
    }
    plan.apps
        .into_iter()
        .find(|a| a.shortcut == wanted)
        .map(|a| HotkeyTarget::App(a.entry_index, a.mode))
}

/// Execute once on a worker, never the GUI thread. All callers observe or log failures.
fn execute_command(app: &tauri::AppHandle, cmd: cli::Command) -> Result<(), String> {
    match cmd {
        cli::Command::Show => show_launcher(app),
        cli::Command::Toggle => on_launch_hotkey(app),
        cli::Command::Hotkey(key) => {
            let config = config::load_config().0;
            execute_hotkey(&config, &key, || on_launch_hotkey(app))
        }
        cli::Command::InstallDesktop => Err("install-desktop is a local command".into()),
        #[cfg(target_os = "linux")]
        cli::Command::Resident => Err("resident bootstrap is not an application operation".into()),
    }
}

fn execute_hotkey(
    config: &config::Config,
    key: &str,
    launch: impl FnOnce() -> Result<(), String>,
) -> Result<(), String> {
    match find_hotkey_target(config, key) {
        Some(HotkeyTarget::Launch) => launch(),
        Some(HotkeyTarget::App(index, mode)) => {
            let entry = config
                .apps
                .get(index)
                .ok_or_else(|| format!("hotkey command: apps[{index}] vanished"))?;
            execute_app_hotkey(entry, &mode, config)
        }
        None => Err(format!(
            "hotkey command: \"{key}\" is not a registered hotkey"
        )),
    }
}

/// Linux external requests share the resident FIFO, including ownership-race callbacks.
fn run_command(app: &tauri::AppHandle, cmd: cli::Command) {
    #[cfg(target_os = "linux")]
    if let Err(error) = app.state::<control::CommandQueue>().submit(cmd) {
        log::warn!("resident command: {error}");
    }
    #[cfg(not(target_os = "linux"))]
    {
        let app = app.clone();
        std::thread::spawn(move || {
            if let Err(error) = execute_command(&app, cmd) {
                log::warn!("resident command: {error}");
            }
        });
    }
}

/// `[[apps]].hotkey` の処理（launch / activate / toggle）。
fn on_app_hotkey(entry: &config::AppEntry, mode: &config::AppHotkeyMode) -> Result<(), String> {
    // Native callbacks retain their registered entry, but apply current overrides.
    execute_app_hotkey(entry, mode, &config::load_config().0)
}

fn native_launch_item(entry: &config::AppEntry, cfg: &config::Config) -> apps::LaunchItem {
    let mut item = apps::launch_item_from_entry(entry);
    apps::apply_overrides(&mut item, &cfg.overrides);
    item
}

fn execute_app_hotkey(
    entry: &config::AppEntry,
    mode: &config::AppHotkeyMode,
    cfg: &config::Config,
) -> Result<(), String> {
    let item = native_launch_item(entry, cfg);
    let vars = &cfg.vars;
    let window = app_window::WindowMatch {
        app: entry.window_app.as_deref(),
        title: entry.window_title.as_deref(),
        title_exclude: entry.window_title_exclude.as_deref(),
    };
    match mode {
        config::AppHotkeyMode::Launch => apps::launch_with_extra(&item, Vec::new(), vars),
        config::AppHotkeyMode::Activate => {
            app_window::activate_or_launch(&item, window, false, vars)
        }
        config::AppHotkeyMode::Toggle => app_window::activate_or_launch(&item, window, true, vars),
    }
    .map_err(|e| {
        format!(
            "app hotkey: failed to launch/activate \"{}\": {e}",
            item.name
        )
    })
}

/// Native registrations retain their target and mode until /reload. Only current
/// overrides and template variables are read when the operation executes.
enum NativeOperation {
    Launch,
    App(Arc<config::AppEntry>, config::AppHotkeyMode),
}

struct NativeRequest {
    operation: Arc<NativeOperation>,
    in_flight: Arc<AtomicBool>,
}

impl Drop for NativeRequest {
    fn drop(&mut self) {
        self.in_flight.store(false, Ordering::Release);
    }
}

impl NativeRequest {
    fn acquire(operation: &Arc<NativeOperation>, in_flight: &Arc<AtomicBool>) -> Option<Self> {
        if in_flight.swap(true, Ordering::AcqRel) {
            return None;
        }
        Some(Self {
            operation: Arc::clone(operation),
            in_flight: Arc::clone(in_flight),
        })
    }

    fn execute(&self, app: &tauri::AppHandle) -> Result<(), String> {
        match self.operation.as_ref() {
            NativeOperation::Launch => on_launch_hotkey(app),
            NativeOperation::App(entry, mode) => on_app_hotkey(entry, mode),
        }
    }
}

fn register_native_handler(
    app: &tauri::AppHandle,
    shortcut: Shortcut,
    operation: NativeOperation,
) -> Result<(), String> {
    let handle = app.clone();
    let operation = Arc::new(operation);
    let in_flight = Arc::new(AtomicBool::new(false));
    register_hotkey(
        app,
        shortcut,
        Arc::new(move || {
            let Some(request) = NativeRequest::acquire(&operation, &in_flight) else {
                debug!("native hotkey: previous press still in flight, skipping");
                return;
            };
            #[cfg(target_os = "linux")]
            if let Err(error) = handle
                .state::<control::CommandQueue>()
                .submit_native(request)
            {
                log::warn!("native hotkey: {error}");
            }
            #[cfg(not(target_os = "linux"))]
            {
                let handle = handle.clone();
                std::thread::spawn(move || {
                    if let Err(error) = request.execute(&handle) {
                        log::warn!("native hotkey: {error}");
                    }
                });
            }
        }),
    )
}

fn register_launch_handler(app: &tauri::AppHandle, shortcut: Shortcut) -> Result<(), String> {
    register_native_handler(app, shortcut, NativeOperation::Launch)
}

fn register_app_hotkey_handler(
    app: &tauri::AppHandle,
    shortcut: Shortcut,
    entry: config::AppEntry,
    mode: config::AppHotkeyMode,
) -> Result<(), String> {
    register_native_handler(app, shortcut, NativeOperation::App(Arc::new(entry), mode))
}

/// The Linux shortcut plugin uses X11, not Wayland. Compositor binds use resident control.
fn native_shortcuts_available() -> bool {
    #[cfg(target_os = "linux")]
    {
        let wayland = std::env::var_os("WAYLAND_DISPLAY").is_some_and(|v| !v.is_empty())
            || std::env::var("XDG_SESSION_TYPE").is_ok_and(|v| v.eq_ignore_ascii_case("wayland"));
        !wayland
    }
    #[cfg(not(target_os = "linux"))]
    {
        true
    }
}

/// launch キー + 全 `[[apps]].hotkey` を登録する。呼び出し元 (`setup` / `reload`) は
/// `unregister_all()` 直後にこの関数を呼べば、常に config と一致した状態になる。
///
/// launch キーの登録が OS レベルで失敗した場合のみ `Err` を返す（既存の挙動を維持）。
/// app hotkey の登録失敗はログ警告のみに留め、他のホットキー登録をブロックしない。
fn register_shortcuts(app: &tauri::AppHandle) -> Result<(), String> {
    let config = config::load_config().0;
    #[cfg(target_os = "linux")]
    if config.niri && niri::is_active() {
        std::thread::spawn(|| {
            if let Err(e) = niri_binds::sync() {
                log::warn!("niri binds: {e}");
            }
        });
    }
    if !native_shortcuts_available() {
        return Ok(());
    }
    #[cfg(target_os = "windows")]
    kbhook::clear();
    let plan = plan_hotkey_registrations(&config);
    for w in &plan.warnings {
        log::warn!("register_shortcuts: {w}");
    }

    register_launch_handler(app, plan.launch)?;

    for app_plan in plan.apps {
        let Some(entry) = config.apps.get(app_plan.entry_index) else {
            continue;
        };
        if let Err(e) =
            register_app_hotkey_handler(app, app_plan.shortcut, entry.clone(), app_plan.mode)
        {
            log::warn!(
                "register_shortcuts: failed to register hotkey for app \"{}\": {e}",
                entry.name
            );
        }
    }

    Ok(())
}

#[tauri::command]
fn reload(
    app: tauri::AppHandle,
    state: tauri::State<CacheState>,
    warnings_state: tauri::State<WarningsState>,
) -> Result<(), String> {
    let (cfg, _) = config::load_config();
    if native_shortcuts_available() {
        app.global_shortcut()
            .unregister_all()
            .map_err(|e| e.to_string())?;
    }

    // launch key 警告は get_config_and_warnings() で動的生成するので WarningsState は空にリセット
    // launch キー登録が完全に失敗した場合のみ Err を返す（呼び出し元がエラー表示する）
    register_shortcuts(&app)?;
    *warnings_state.lock() = Vec::new();

    apply_autostart(&app, cfg.auto_start);

    refresh_cache_bg(Arc::clone(state.inner()));
    Ok(())
}

#[tauri::command]
fn exit_app(app: tauri::AppHandle) {
    app.exit(0);
}

fn last_update_check_path() -> std::path::PathBuf {
    config::config_path()
        .parent()
        .unwrap_or(&std::path::PathBuf::from("."))
        .join("last_update_check")
}

fn should_check_update(interval_secs: u64) -> bool {
    if interval_secs == 0 {
        return false;
    }
    let path = last_update_check_path();
    let Ok(meta) = std::fs::metadata(&path) else {
        return true;
    };
    let Ok(modified) = meta.modified() else {
        return true;
    };
    let Ok(elapsed) = modified.elapsed() else {
        return true;
    };
    elapsed.as_secs() >= interval_secs
}

fn record_update_check() {
    let path = last_update_check_path();
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs().to_string())
        .unwrap_or_default();
    match std::fs::write(&path, ts) {
        Ok(_) => log::info!("record_update_check: updated {}", path.display()),
        Err(e) => log::warn!(
            "record_update_check: failed to write {}: {e}",
            path.display()
        ),
    }
}

#[derive(Debug, PartialEq)]
enum InstallMethod {
    Portable,
    Scoop,
    Homebrew,
    Standard,
}

fn detect_install_method() -> InstallMethod {
    let exe = std::env::current_exe().ok();

    let exe_str = exe
        .as_ref()
        .map(|p| p.to_string_lossy().to_lowercase())
        .unwrap_or_default();

    // パッケージマネージャーのパスを先に判定（portable.txt より優先）
    if exe_str.contains("\\scoop\\apps\\") {
        return InstallMethod::Scoop;
    }
    if exe_str.contains("/homebrew/") || exe_str.contains("/cellar/") {
        return InstallMethod::Homebrew;
    }

    // portable.txt が exe の隣にあればポータブルモード
    if exe
        .as_ref()
        .and_then(|p| p.parent().map(|d| d.join("portable.txt")))
        .map(|p| p.exists())
        .unwrap_or(false)
    {
        return InstallMethod::Portable;
    }

    InstallMethod::Standard
}

#[tauri::command]
async fn install_update(app: tauri::AppHandle) -> Result<(), String> {
    match detect_install_method() {
        InstallMethod::Portable => install_update_portable(&app).await,

        InstallMethod::Scoop => {
            #[cfg(target_os = "windows")]
            {
                use std::os::windows::process::CommandExt;
                // CREATE_BREAKAWAY_FROM_JOB: PowerShell を Windows Job Object の外で起動する。
                // shun が Windows Terminal 等の Job Object 内で動いている場合、通常の spawn では
                // PowerShell も同じ Job Object に入り、shun 終了と同時に kill される。
                // このフラグで Job Object から脱出させることで PowerShell が生き残れる。
                // CREATE_NEW_CONSOLE: shun の終了後も Scoop の進捗とエラーを表示する。
                const CREATE_BREAKAWAY_FROM_JOB: u32 = 0x0100_0000;
                const CREATE_NEW_CONSOLE: u32 = 0x0000_0010;

                log::info!("install_update: Scoop install detected, checking for updates...");
                let updater = app.updater().map_err(|e| e.to_string())?;
                if updater.check().await.map_err(|e| e.to_string())?.is_none() {
                    log::info!("install_update: no update available (already up to date)");
                    return Ok(());
                }

                let pid = std::process::id();
                let current_exe = std::env::current_exe()
                    .map_err(|e| format!("failed to get current exe: {e}"))?;
                // scoop update 後の起動先: .../apps/shun/current/shun.exe
                let launch = current_exe
                    .parent()
                    .and_then(|p| p.parent())
                    .map(|p| p.join("current").join("shun.exe"))
                    .filter(|p| p.exists())
                    .unwrap_or_else(|| current_exe.clone());
                let launch_str = launch.to_string_lossy().replace('\'', "''");

                // PowerShell の全出力を残すための Transcript パス
                let log_path = config::config_dir().join("scoop_update.log");
                let log_path_str = log_path.to_string_lossy().replace('\'', "''");
                // 古い Transcript は毎回クリアして追記ループを避ける
                let _ = std::fs::remove_file(&log_path);

                // PowerShell: このプロセス (pid) の終了を待ってから scoop update shun を実行し、再起動する
                let ps_cmd = build_scoop_ps_cmd(pid, &launch_str, &log_path_str);

                log::info!(
                    "install_update(scoop): pid={pid} current_exe={} launch={} log={}",
                    current_exe.display(),
                    launch.display(),
                    log_path.display()
                );
                log::debug!("install_update(scoop): ps_cmd={ps_cmd}");

                let _ = app.emit(
                    "update-log",
                    serde_json::json!({
                        "line": format!(
                            "Opening Scoop update window (log: {})",
                            log_path.display()
                        )
                    }),
                );
                tokio::time::sleep(std::time::Duration::from_millis(500)).await;

                // current_dir(%TEMP%): shun の CWD が `~\scoop\apps\shun\current\` に
                // なっていた場合、子プロセスの PowerShell がその junction を掴んでしまい
                // `scoop update shun` の `Remove-Item current` が「使用中」で失敗する。
                let ps_cwd = std::env::temp_dir();
                diag::log_update_spawn(
                    "scoop",
                    "powershell",
                    &[
                        "-NoProfile".into(),
                        "-ExecutionPolicy".into(),
                        "Bypass".into(),
                        "-Command".into(),
                        "<ps_cmd; see debug log>".into(),
                    ],
                );
                let child = std::process::Command::new("powershell")
                    .args([
                        "-NoProfile",
                        "-ExecutionPolicy",
                        "Bypass",
                        "-Command",
                        &ps_cmd,
                    ])
                    .creation_flags(CREATE_BREAKAWAY_FROM_JOB | CREATE_NEW_CONSOLE)
                    .current_dir(&ps_cwd)
                    .spawn()
                    .map_err(|e| format!("failed to spawn powershell: {e}"))?;
                log::info!(
                    "install_update(scoop): spawned powershell pid={}",
                    child.id()
                );
                diag::log_update_exit("scoop");
                app.exit(0);
                Ok(())
            }
            #[cfg(not(target_os = "windows"))]
            {
                Ok(())
            }
        }

        InstallMethod::Homebrew => {
            // 最新版かどうか確認 — 更新なければ何もしない
            let updater = app.updater().map_err(|e| e.to_string())?;
            if updater.check().await.map_err(|e| e.to_string())?.is_none() {
                return Ok(());
            }
            // shun 起動中はアプリがロックされるため、終了後に update を実行する
            let _ = app.emit(
                "update-log",
                serde_json::json!({ "line": "Quitting shun to run: brew upgrade --cask shun ..." }),
            );
            tokio::time::sleep(std::time::Duration::from_millis(500)).await;
            // brew upgrade 完了後に shun を再起動する
            let brew_script = "sleep 1 && HOMEBREW_NO_AUTO_UPDATE=1 HOMEBREW_NO_INTERACTIVE=1 brew upgrade --cask shun && open -a shun";
            diag::log_update_spawn("brew", "sh", &["-c".to_string(), brew_script.to_string()]);
            std::process::Command::new("sh")
                .args(["-c", brew_script])
                .spawn()
                .map_err(|e| format!("failed to spawn brew upgrade: {e}"))?;
            diag::log_update_exit("brew");
            app.exit(0);
            Ok(())
        }

        InstallMethod::Standard => {
            let updater = app.updater().map_err(|e| e.to_string())?;
            if let Some(update) = updater.check().await.map_err(|e| e.to_string())? {
                let app_prog = app.clone();
                let downloaded = Arc::new(AtomicU64::new(0));
                let downloaded_c = Arc::clone(&downloaded);
                update
                    .download_and_install(
                        move |chunk, total| {
                            let d = downloaded_c.fetch_add(chunk as u64, Ordering::SeqCst)
                                + chunk as u64;
                            let _ = app_prog.emit(
                                "update-progress",
                                serde_json::json!({ "downloaded": d, "total": total }),
                            );
                        },
                        || {},
                    )
                    .await
                    .map_err(|e| e.to_string())?;
                #[cfg(target_os = "macos")]
                {
                    strip_macos_quarantine_before_restart();
                    relaunch_after_update_macos(&app)?;
                }
                #[cfg(not(target_os = "macos"))]
                {
                    // app.restart() re-executes the current exe with the same args and env
                    let exe = std::env::current_exe()
                        .map(|p| p.display().to_string())
                        .unwrap_or_else(|e| format!("<unknown: {e}>"));
                    let args: Vec<String> = std::env::args().skip(1).collect();
                    diag::log_update_spawn("restart", &exe, &args);
                    diag::log_update_exit("restart");
                    app.restart();
                }
            }
            Ok(())
        }
    }
}

/// macOS の `app.restart()` は内部で新しいプロセスを spawn した後、spawn の成否に関わらず
/// 無条件に `exit(0)` する実装になっている (tauri 2.11 `tauri::process::restart_macos_app`)。
/// spawn が失敗しても構わず exit してしまうため、update 自体は正常に完了しているのに
/// 「アプリが跡形もなく消えて二度と起動してこない」という事態になり得る
/// (2026-09-26 実機で発生・確認済み: update 後 launchctl 上は exit status 0 のまま消滅)。
///
/// そのため macOS の update 経路では `app.restart()` を使わず、自前で spawn した結果を
/// 確認してから旧プロセスを終了する。spawn に失敗した場合は旧プロセスを生かしたまま
/// `Err` を返し、フロントエンドにエラーとして表示させる方が無音消滅よりはるかにマシ。
#[cfg(target_os = "macos")]
fn relaunch_after_update_macos(app: &tauri::AppHandle) -> Result<(), String> {
    let exe = std::env::current_exe()
        .map_err(|e| format!("relaunch_after_update: failed to resolve current exe: {e}"))?;
    let args: Vec<std::ffi::OsString> = std::env::args_os().skip(1).collect();
    let args_log: Vec<String> = args
        .iter()
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    diag::log_update_spawn("relaunch_macos", &exe.display().to_string(), &args_log);
    std::process::Command::new(&exe).args(&args).spawn().map_err(|e| {
        format!(
            "relaunch_after_update: failed to spawn {}: {e} — keeping this instance running instead of exiting blindly",
            exe.display()
        )
    })?;
    diag::log_update_exit("relaunch_macos");
    app.exit(0);
    Ok(())
}

/// macOS 向け配布物は Apple の code signing / notarization を行っていない未署名ビルドのため、
/// curl でダウンロードした .app に付与される `com.apple.quarantine` 拡張属性が update 後の
/// バンドルにも残ったままだと、update 完了直後の `app.restart()` が Gatekeeper にサイレントに
/// ブロックされ、自動再起動に失敗する (Finder から手動でダブルクリックした場合は Gatekeeper の
/// 確認を経て起動できる)。応急対応として `xattr -dr` で quarantine 属性を再帰的に除去する。
/// 失敗しても update 自体は継続させる (致命的エラーにしない)。
/// `xattr` の完了は `MACOS_QUARANTINE_STRIP_TIMEOUT` で打ち切る — ネットワークホームディレクトリ
/// 等での I/O 詰まりで無期限にブロックし、直後の `app.restart()` を永久に妨げないようにするため。
#[cfg(target_os = "macos")]
const MACOS_QUARANTINE_STRIP_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(15);

#[cfg(target_os = "macos")]
fn strip_macos_quarantine_before_restart() {
    let exe = match std::env::current_exe() {
        Ok(p) => p,
        Err(e) => {
            log::warn!("strip_macos_quarantine: failed to get current exe: {e}");
            return;
        }
    };
    let Some(bundle_root) = utils::macos_app_bundle_root(&exe) else {
        log::warn!(
            "strip_macos_quarantine: could not resolve .app bundle root from {}",
            exe.display()
        );
        return;
    };
    if !bundle_root.exists() {
        log::warn!(
            "strip_macos_quarantine: resolved bundle root does not exist: {}",
            bundle_root.display()
        );
        return;
    }

    let mut child = match std::process::Command::new("xattr")
        .args(["-dr", "com.apple.quarantine"])
        .arg(&bundle_root)
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
    {
        Ok(c) => c,
        Err(e) => {
            log::warn!("strip_macos_quarantine: failed to spawn xattr: {e}");
            return;
        }
    };

    let start = std::time::Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                if status.success() {
                    log::info!(
                        "strip_macos_quarantine: removed com.apple.quarantine from {}",
                        bundle_root.display()
                    );
                } else {
                    let mut stderr_buf = String::new();
                    if let Some(mut stderr) = child.stderr.take() {
                        use std::io::Read;
                        let _ = stderr.read_to_string(&mut stderr_buf);
                    }
                    log::warn!("strip_macos_quarantine: xattr exited with {status}: {stderr_buf}");
                }
                return;
            }
            Ok(None) => {
                if start.elapsed() >= MACOS_QUARANTINE_STRIP_TIMEOUT {
                    log::warn!(
                        "strip_macos_quarantine: xattr timed out after {:?}, killing and continuing restart",
                        MACOS_QUARANTINE_STRIP_TIMEOUT
                    );
                    let _ = child.kill();
                    let _ = child.wait();
                    return;
                }
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            Err(e) => {
                log::warn!("strip_macos_quarantine: failed to wait on xattr: {e}");
                return;
            }
        }
    }
}

async fn install_update_portable(app: &tauri::AppHandle) -> Result<(), String> {
    // まずバージョン確認 — 最新版なら何もしない
    let updater = app.updater().map_err(|e| e.to_string())?;
    if updater.check().await.map_err(|e| e.to_string())?.is_none() {
        return Ok(());
    }

    let current_exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let exe_dir = current_exe
        .parent()
        .ok_or("cannot find exe dir")?
        .to_path_buf();

    // GitHub の latest release から portable zip をストリーミングダウンロード
    let client = reqwest::Client::builder()
        .user_agent("shun-updater")
        .build()
        .map_err(|e| e.to_string())?;

    let zip_url = "https://github.com/yukimemi/shun/releases/latest/download/shun-windows-x64.zip";
    let response = client
        .get(zip_url)
        .send()
        .await
        .map_err(|e| e.to_string())?;
    let total = response.content_length();
    let mut downloaded: u64 = 0;
    let mut buf = Vec::new();
    let mut stream = response.bytes_stream();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|e| e.to_string())?;
        downloaded += chunk.len() as u64;
        buf.extend_from_slice(&chunk);
        let _ = app.emit(
            "update-progress",
            serde_json::json!({ "downloaded": downloaded, "total": total }),
        );
    }
    // zip から shun.exe を取り出す
    let cursor = std::io::Cursor::new(buf);
    let mut archive = zip::ZipArchive::new(cursor).map_err(|e| e.to_string())?;

    let exe_index = (0..archive.len())
        .find(|&i| {
            archive
                .by_index(i)
                .map(|f| f.name().ends_with("shun.exe"))
                .unwrap_or(false)
        })
        .ok_or("shun.exe not found in zip")?;

    let new_exe_path = exe_dir.join("shun_update.exe");
    {
        let mut zip_file = archive.by_index(exe_index).map_err(|e| e.to_string())?;
        let mut out = std::fs::File::create(&new_exe_path).map_err(|e| e.to_string())?;
        std::io::copy(&mut zip_file, &mut out).map_err(|e| e.to_string())?;
    }

    // 旧 exe をリネーム（Windows は実行中でもリネーム可）→ 新 exe を配置
    let old_exe_path = exe_dir.join("shun_old.exe");
    let _ = std::fs::remove_file(&old_exe_path); // 前回残留をクリーンアップ
    std::fs::rename(&current_exe, &old_exe_path).map_err(|e| e.to_string())?;
    std::fs::rename(&new_exe_path, &current_exe).map_err(|e| e.to_string())?;

    // 新 exe を起動して自分は終了
    diag::log_update_spawn("portable", &current_exe.display().to_string(), &[]);
    std::process::Command::new(&current_exe)
        .spawn()
        .map_err(|e| e.to_string())?;
    diag::log_update_exit("portable");
    app.exit(0);
    Ok(())
}

#[tauri::command]
fn list_config_files() -> Vec<String> {
    let mut names = vec!["config.toml".to_string()];
    for path in config::extra_config_files() {
        if let Some(name) = path.file_name() {
            names.push(name.to_string_lossy().to_string());
        }
    }
    names
}

#[tauri::command]
fn delete_config_file(name: String) -> Result<(), String> {
    if name == "config.toml" {
        return Err("config.toml cannot be deleted".to_string());
    }
    let p = config::config_dir().join(&name);
    if p.exists() {
        std::fs::remove_file(&p).map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[tauri::command]
fn open_config(name: Option<String>) -> Result<(), String> {
    let path = match name.as_deref() {
        None | Some("config.toml") => config::config_path(),
        Some(n) => {
            let p = config::config_dir().join(n);
            // 存在しなければ空で作成
            if !p.exists() {
                std::fs::write(&p, "").map_err(|e| e.to_string())?;
            }
            p
        }
    };
    open_with_editor(path)
}

#[tauri::command]
fn open_history(_app: tauri::AppHandle) -> Result<(), String> {
    let path = history::history_path();
    open_with_editor(path)
}

/// `/config` `/history` は `config.editor_command`（例: `"todoke"`, `"code -n"`）が
/// 設定されていればそれで開く。GUI 起動（LaunchAgent 経由の自動起動含む）では
/// シェルの rc ファイル（`.zshenv` 等）の export を継承しないため `$EDITOR` には頼らない。
/// 未設定、または起動失敗時は OS のファイル関連付けにフォールバックする。
fn open_with_editor(path: std::path::PathBuf) -> Result<(), String> {
    let editor_command = config::load_config().0.editor_command;
    if let Some(cmd) = editor_command.as_deref() {
        if let Some((program, args)) = split_editor_command(cmd) {
            match editor_base_command(program).args(args).arg(&path).spawn() {
                Ok(_) => return Ok(()),
                Err(e) => {
                    log::warn!(
                        "open_with_editor: editor_command \"{cmd}\" failed to spawn ({e}); falling back to OS file association"
                    );
                }
            }
        }
    }
    crate::opener::open_path(path)
}

/// `editor_command` を空白区切りでプログラム名と引数に分解する（クォート非対応）。
/// 空文字列・空白のみの場合は `None`（呼び出し元は OS 関連付けにフォールバックする）。
fn split_editor_command(cmd: &str) -> Option<(&str, Vec<&str>)> {
    let mut parts = cmd.split_whitespace();
    let program = parts.next()?;
    Some((program, parts.collect()))
}

/// `editor_command` のプログラム名から起動用の `Command` を組み立てる。
/// Unix では PATH で解決し、Linux の子プロセス環境だけ AppImage の設定を除く。
#[cfg(not(target_os = "windows"))]
fn editor_base_command(program: &str) -> std::process::Command {
    crate::child_process::command(program)
}

/// Windows の `Command::new` は `.exe` しか補完せず PATHEXT を見ないため、
/// `code`（実体は `code.cmd`）のような拡張子なしのシムは spawn に失敗する。
/// `apps::launch` と同じ `resolve_windows_cmd` で PATHEXT / `App Paths` を解決する。
/// エディタは裏で開けばよいので `.cmd` / `.bat` / `.ps1` はコンソールを出さない
/// （`apps::launch` が CLI ツール向けに CREATE_NEW_CONSOLE を使うのとは異なる）。
#[cfg(target_os = "windows")]
fn editor_base_command(program: &str) -> std::process::Command {
    use crate::apps::ResolvedCmd;
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x08000000;
    match crate::apps::resolve_windows_cmd(program) {
        ResolvedCmd::Cmd(resolved) | ResolvedCmd::Bat(resolved) => {
            let mut c = std::process::Command::new("cmd");
            c.args(["/c", &resolved]);
            c.creation_flags(CREATE_NO_WINDOW);
            c
        }
        ResolvedCmd::Ps1(resolved) => {
            let mut c = std::process::Command::new("powershell");
            c.args([
                "-NoProfile",
                "-ExecutionPolicy",
                "ByPass",
                "-File",
                &resolved,
            ]);
            c.creation_flags(CREATE_NO_WINDOW);
            c
        }
        // PATH 上で見つかった実行ファイルは絶対パスで起動する（素のコマンド名だと
        // 相対パス扱いで os error 2 になることがある）。
        ResolvedCmd::Exe(resolved) => std::process::Command::new(resolved),
        // 絶対パス指定・PATHEXT でも解決できない場合は元の文字列をそのまま渡す
        // （spawn 失敗時は呼び出し元が OS 関連付けにフォールバックする）。
        ResolvedCmd::Other => std::process::Command::new(program),
    }
}

#[tauri::command]
fn delete_history_item(key: String) -> Result<(), String> {
    history::delete(&key).map_err(|e| e.to_string())
}

#[tauri::command]
fn save_to_local(
    window: tauri::WebviewWindow,
    key: String,
    value: String,
) -> Result<String, String> {
    use toml_edit::DocumentMut;
    let path = config::local_config_path();
    let content = if path.exists() {
        std::fs::read_to_string(&path).unwrap_or_default()
    } else {
        String::new()
    };

    let mut doc = content
        .parse::<DocumentMut>()
        .unwrap_or_else(|_| DocumentMut::new());

    let display = match key.as_str() {
        "search_mode" => {
            doc["search_mode"] = toml_edit::value(value.clone());
            format!("search_mode = {:?}", value)
        }
        "sort_order" => {
            doc["sort_order"] = toml_edit::value(value.clone());
            format!("sort_order = {:?}", value)
        }
        "theme" => {
            if !doc.contains_key("theme") {
                doc["theme"] = toml_edit::Item::Table(toml_edit::Table::new());
            }
            doc["theme"]["preset"] = toml_edit::value(value.clone());
            format!("theme.preset = {:?}", value)
        }
        "monitor" => {
            let cursor = window.cursor_position().map_err(|e| e.to_string())?;
            let monitors = window.available_monitors().map_err(|e| e.to_string())?;
            let index = monitors
                .iter()
                .position(|m| {
                    let pos = m.position();
                    let size = m.size();
                    cursor.x >= pos.x as f64
                        && cursor.x < (pos.x + size.width as i32) as f64
                        && cursor.y >= pos.y as f64
                        && cursor.y < (pos.y + size.height as i32) as f64
                })
                .unwrap_or(0) as i64;
            doc["monitor"] = toml_edit::value(index);
            format!("monitor = {}", index)
        }
        "position" => {
            let pos = window.outer_position().map_err(|e| e.to_string())?;
            let scale = window.scale_factor().map_err(|e| e.to_string())?;
            let lx = pos.x as f64 / scale;
            let ly = pos.y as f64 / scale;
            doc["position_x"] = toml_edit::value(lx);
            doc["position_y"] = toml_edit::value(ly);
            format!("position = ({}, {})", lx, ly)
        }
        "size" => {
            let size = window.inner_size().map_err(|e| e.to_string())?;
            let scale = window.scale_factor().map_err(|e| e.to_string())?;
            let lw = (size.width as f64 / scale).round() as i64;
            doc["window_width"] = toml_edit::value(lw);
            format!("window_width = {}", lw)
        }
        _ => return Err(format!("unknown setting: {}", key)),
    };

    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    std::fs::write(&path, doc.to_string()).map_err(|e| e.to_string())?;

    Ok(format!("{} saved to config.local.toml", display))
}

#[tauri::command]
fn reset_local(key: String) -> Result<String, String> {
    use toml_edit::DocumentMut;
    let path = config::local_config_path();
    let content = if path.exists() {
        std::fs::read_to_string(&path).unwrap_or_default()
    } else {
        return Ok(format!("{} not set in config.local.toml", key));
    };

    let mut doc = content
        .parse::<DocumentMut>()
        .unwrap_or_else(|_| DocumentMut::new());

    let display = match key.as_str() {
        "search_mode" => {
            doc.remove("search_mode");
            "search_mode".to_string()
        }
        "sort_order" => {
            doc.remove("sort_order");
            "sort_order".to_string()
        }
        "theme" => {
            doc.remove("theme");
            "theme".to_string()
        }
        "monitor" => {
            doc.remove("monitor");
            "monitor".to_string()
        }
        "position" => {
            doc.remove("position_x");
            doc.remove("position_y");
            "position".to_string()
        }
        "size" => {
            doc.remove("window_width");
            "size".to_string()
        }
        _ => return Err(format!("unknown setting: {}", key)),
    };

    std::fs::write(&path, doc.to_string()).map_err(|e| e.to_string())?;
    Ok(format!(
        "{} reset (removed from config.local.toml)",
        display
    ))
}

#[tauri::command]
fn read_preview(path: String, max_lines: usize) -> String {
    use std::io::BufRead;
    let expanded = crate::utils::expand_path(&path);
    let Ok(file) = std::fs::File::open(&expanded) else {
        return String::new();
    };
    let reader = std::io::BufReader::new(file);
    let mut lines = Vec::new();
    for line in reader.lines().take(max_lines) {
        match line {
            Ok(l) => lines.push(l),
            Err(_) => return String::new(), // バイナリファイルは空を返す
        }
    }
    lines.join("\n")
}

#[tauri::command]
fn adjust_for_preview(window: tauri::WebviewWindow, show: bool, preview_width: u32) {
    let cfg = config::load_config().0;
    let total_width = if show {
        cfg.window_width as f64 + preview_width as f64
    } else {
        cfg.window_width as f64
    };
    position_window(&window, &cfg, total_width);
}

fn position_window(window: &tauri::WebviewWindow, cfg: &config::Config, win_w: f64) {
    // saved position があればそこへ（画面外チェック付き）
    if let (Some(sx), Some(sy)) = (cfg.position_x, cfg.position_y) {
        if let Ok(monitors) = window.available_monitors() {
            let on_screen = monitors.iter().any(|m| {
                let scale = m.scale_factor();
                let pos = m.position();
                let size = m.size();
                let mx = pos.x as f64 / scale;
                let my = pos.y as f64 / scale;
                let mw = size.width as f64 / scale;
                let mh = size.height as f64 / scale;
                sx >= mx && sx < mx + mw && sy >= my && sy < my + mh
            });
            if on_screen {
                window
                    .set_position(tauri::LogicalPosition::new(sx, sy))
                    .ok();
                return;
            }
        }
    }

    // saved position なし or 画面外 → モニター中央上部へ
    let monitors = match window.available_monitors() {
        Ok(m) => m,
        Err(_) => return,
    };
    if monitors.is_empty() {
        return;
    }

    let monitor = match &cfg.monitor {
        config::MonitorTarget::Named(s) if s == "primary" => window
            .primary_monitor()
            .ok()
            .flatten()
            .or_else(|| monitors.into_iter().next()),
        config::MonitorTarget::Index(i) => monitors.into_iter().nth(*i),
        _ => {
            let cursor = match window.cursor_position() {
                Ok(p) => p,
                Err(_) => return,
            };
            monitors.into_iter().find(|m| {
                let pos = m.position();
                let size = m.size();
                cursor.x >= pos.x as f64
                    && cursor.x < (pos.x + size.width as i32) as f64
                    && cursor.y >= pos.y as f64
                    && cursor.y < (pos.y + size.height as i32) as f64
            })
        }
    };

    let monitor = match monitor {
        Some(m) => m,
        None => return,
    };

    let scale = monitor.scale_factor();
    let pos = monitor.position();
    let size = monitor.size();

    let mon_x = pos.x as f64 / scale;
    let mon_y = pos.y as f64 / scale;
    let mon_w = size.width as f64 / scale;
    let mon_h = size.height as f64 / scale;

    let x = mon_x + (mon_w - win_w) / 2.0;
    let y = mon_y + mon_h * 0.25;

    window.set_position(tauri::LogicalPosition::new(x, y)).ok();
}

/// `pid` の終了を待ち、`scoop update shun` を実行し、`launch_str` を再起動する
/// PowerShell コマンド文字列を生成する。
///
/// `launch_str` / `log_path_str` はシングルクォートをエスケープ済み（`'` → `''`）であること。
/// `log_path_str` には PowerShell Transcript（scoop update の全出力）を書き出す。
#[cfg(target_os = "windows")]
fn build_scoop_ps_cmd(pid: u32, launch_str: &str, log_path_str: &str) -> String {
    format!(
        "$Host.UI.RawUI.WindowTitle = 'shun update (Scoop)'; \
         $ProgressPreference = 'Continue'; \
         Set-Location -LiteralPath $env:TEMP; \
         try {{ Start-Transcript -LiteralPath '{log_path_str}' -Force | Out-Null }} catch {{}}; \
         Write-Host 'Updating shun via Scoop. Please wait for shun to restart.'; \
         Write-Host 'Log: {log_path_str}'; \
         Write-Output \"[shun-updater] waiting for pid {pid} to exit...\"; \
         while (Get-Process -Id {pid} -ErrorAction SilentlyContinue) \
         {{ Start-Sleep -Milliseconds 100 }}; \
         $exitCode = 0; \
         try {{ \
             $scoopCmd = (Get-Command scoop -ErrorAction SilentlyContinue).Source; \
             if (-not $scoopCmd) {{ $scoopCmd = Join-Path $env:USERPROFILE 'scoop\\shims\\scoop.cmd' }}; \
             Write-Output \"[shun-updater] scoopCmd=$scoopCmd\"; \
             if (-not (Test-Path -LiteralPath $scoopCmd)) {{ throw 'scoop command not found' }}; \
             Write-Output '[shun-updater] running: scoop update shun'; \
             $LASTEXITCODE = 0; \
             & $scoopCmd update shun 2>&1 | ForEach-Object {{ Write-Output \"[scoop] $_\" }}; \
             Write-Output \"[shun-updater] scoop exit code = $LASTEXITCODE\"; \
             if ($LASTEXITCODE -ne 0) {{ throw \"Scoop update failed (exit code $LASTEXITCODE)\" }}; \
             Write-Host 'Update complete.' \
         }} catch {{ \
             Write-Host \"[shun-updater] ERROR: $_\" -ForegroundColor Red; \
             $exitCode = 1 \
         }}; \
         try {{ \
             if (-not (Test-Path -LiteralPath '{launch_str}')) {{ throw 'shun executable not found: {launch_str}' }}; \
             Write-Output ('[shun-updater] launching ' + '{launch_str}'); \
             Start-Process -FilePath '{launch_str}' -ErrorAction Stop \
         }} catch {{ \
             Write-Host \"[shun-updater] Restart failed: $_\" -ForegroundColor Red; \
             $exitCode = 1 \
         }}; \
         if ($exitCode -ne 0) {{ \
             Write-Host 'See the update log: {log_path_str}' -ForegroundColor Yellow \
         }}; \
         try {{ Stop-Transcript | Out-Null }} catch {{}}; \
         if ($exitCode -ne 0) {{ Read-Host 'Press Enter to close this window' | Out-Null }}; \
         exit $exitCode"
    )
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
type WarningsState = Arc<Mutex<Vec<(String, String)>>>;

pub fn run() {
    // `shun install-desktop`: GUI なしで .desktop エントリを書いて終了する（Linux）。
    #[cfg(target_os = "linux")]
    {
        let args: Vec<String> = std::env::args().skip(1).collect();
        if cli::parse(&args) == Some(cli::Command::InstallDesktop) {
            std::process::exit(match desktop::install() {
                Ok((status, path)) => {
                    println!("{status:?}: {}", path.display());
                    0
                }
                Err(e) => {
                    eprintln!("install-desktop: {e}");
                    1
                }
            });
        }
        let command = cli::parse(&args).unwrap_or(cli::Command::Show);
        match control::try_forward(&command) {
            Ok(true) => return,
            Ok(false) => {}
            Err(control::ForwardError::Unavailable(error)) => {
                eprintln!("shun: {error}; continuing with normal startup");
            }
            Err(control::ForwardError::Failed(error)) => {
                eprintln!("shun: {error}");
                std::process::exit(1);
            }
        }
    }
    diag::capture_parent_info();
    let (config, _) = config::load_config();
    // WarningsState はランタイムエラー（keybinding 登録失敗など）のみ保持
    // config parse エラーは get_config_warnings() で毎回新鮮に取得する
    let warnings_state: WarningsState = Arc::new(Mutex::new(Vec::new()));

    // 起動時にキャッシュを初期構築（バックグラウンド）
    let cache: CacheState = Arc::new(Mutex::new(None));
    refresh_cache_bg(Arc::clone(&cache));

    let log_cfg = config.log.clone();
    let log_level = log_cfg.to_level_filter();
    let log_rotation = log_cfg.to_rotation_strategy();
    let log_max_size = log_cfg.max_file_size_kb * 1024;
    let log_retention_days = log_cfg.retention_days;

    let builder = tauri::Builder::default()
        .manage(Mutex::new(frontend_delivery::FrontendDelivery::default()))
        .manage(cache)
        .manage(warnings_state)
        .plugin(
            tauri_plugin_log::Builder::new()
                .level(log_level)
                .rotation_strategy(log_rotation)
                .max_file_size(log_max_size.into())
                .targets([
                    tauri_plugin_log::Target::new(tauri_plugin_log::TargetKind::LogDir {
                        file_name: None,
                    }),
                    tauri_plugin_log::Target::new(tauri_plugin_log::TargetKind::Stdout),
                ])
                .build(),
        )
        .plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
            // 2個目の起動を検知 → 引数があればそのコマンド（toggle / hotkey <KEY> ...）、
            // なければ既存ウィンドウを前面に表示。args[0] はプログラム名。
            // Activation bootstrap must not synthesize Show while the owner initializes.
            if let Some(cmd) = cli::secondary_command(args.get(1..).unwrap_or(&[])) {
                run_command(app, cmd);
            }
        }));
    #[cfg(target_os = "linux")]
    let builder = builder.manage(control::CommandQueue::default());
    let builder = if native_shortcuts_available() {
        builder.plugin(tauri_plugin_global_shortcut::Builder::new().build())
    } else {
        builder
    };
    builder
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            None,
        ))
        .setup(move |app| {
            diag::log_startup_environment();
            if log_retention_days > 0 {
                if let Ok(dir) = app.path().app_log_dir() {
                    let stem = app.package_info().name.clone();
                    let n = diag::prune_old_logs(
                        &dir,
                        &stem,
                        std::time::Duration::from_secs(log_retention_days * 86400),
                    );
                    if n > 0 {
                        info!(
                            "pruned {n} rotated log file(s) older than {log_retention_days} days"
                        );
                    }
                }
            }
            let window = app.get_webview_window("main").unwrap();
            window.hide().ok();

            // Disable WebView2 browser accelerator keys (Ctrl+S, Ctrl+P, etc.)
            // so all key combinations reach JavaScript keybinding handlers.
            #[cfg(target_os = "windows")]
            window
                .with_webview(|webview| {
                    use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2Settings3;
                    use windows_core::Interface;
                    let settings = unsafe {
                        webview
                            .controller()
                            .CoreWebView2()
                            .unwrap()
                            .Settings()
                            .unwrap()
                    };
                    if let Ok(s3) = settings.cast::<ICoreWebView2Settings3>() {
                        unsafe { s3.SetAreBrowserAcceleratorKeysEnabled(false).ok() };
                    }
                })
                .ok();

            let cache = Arc::clone(app.state::<CacheState>().inner());

            // hide_on_blur: フォーカスが外れたら自動非表示（設定は毎回 load_config で確認）
            // ドラッグハンドル操作中の一時的なフォーカス喪失を誤検知しないよう、
            // 150ms の遅延後に is_focused() で再確認してから非表示にする。
            // 世代カウンタ (blur_gen) で最後の blur タスクのみ hide+refresh を実行し、
            // 連続した Focused(false) イベントによる重複処理を防ぐ。
            {
                let window_blur = window.clone();
                let cache_blur = Arc::clone(&cache);
                let blur_gen = Arc::new(AtomicU64::new(0));
                window.on_window_event(move |event| {
                    if let tauri::WindowEvent::Focused(false) = event {
                        let gen = blur_gen.fetch_add(1, Ordering::Relaxed) + 1;
                        let window_check = window_blur.clone();
                        let cache_check = Arc::clone(&cache_blur);
                        let blur_gen_check = Arc::clone(&blur_gen);
                        tauri::async_runtime::spawn(async move {
                            tokio::time::sleep(std::time::Duration::from_millis(150)).await;
                            // 最新の blur タスクでなければスキップ
                            if blur_gen_check.load(Ordering::Relaxed) != gen {
                                return;
                            }
                            // config 読み込み (ディスク I/O) はここで行う。on_window_event は
                            // ネイティブのイベントループスレッドで呼ばれるため、メインスレッドを
                            // ブロックしないよう非同期タスク側にディスク I/O を寄せてある。
                            if !config::load_config().0.hide_on_blur {
                                return;
                            }
                            if window_check.is_focused().unwrap_or(false) {
                                return; // フォーカスが戻った → ドラッグによる一時的な blur
                            }
                            window_check.hide().ok();
                            refresh_cache_bg(cache_check);
                        });
                    }
                });
            }

            // portable 更新後の残留ファイルをクリーンアップ
            if let Ok(exe) = std::env::current_exe() {
                if let Some(dir) = exe.parent() {
                    let _ = std::fs::remove_file(dir.join("shun_old.exe"));
                    let _ = std::fs::remove_file(dir.join("shun_update.exe"));
                }
            }

            // バックグラウンドでアップデートチェック（設定した間隔で定期実行）
            let interval = config.update_check_interval;
            let app_for_update = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                if interval == 0 {
                    return;
                }
                loop {
                    if should_check_update(interval) {
                        log::info!("update check triggered (interval={interval}s)");
                        match app_for_update.updater() {
                            Err(e) => log::warn!("update check: failed to get updater: {e}"),
                            Ok(updater) => match updater.check().await {
                                Err(e) => log::warn!("update check: check() failed: {e}"),
                                Ok(None) => {
                                    log::info!("update check: no update available");
                                    record_update_check();
                                }
                                Ok(Some(update)) => {
                                    log::info!(
                                        "update check: new version found: {}",
                                        update.version
                                    );
                                    record_update_check();
                                    let _ = app_for_update
                                        .emit("update-available", update.version.clone());
                                }
                            },
                        }
                    }
                    tokio::time::sleep(std::time::Duration::from_secs(interval)).await;
                }
            });

            // システムトレイ
            let tray_menu = Menu::with_items(
                app,
                &[
                    &MenuItem::with_id(app, "show", "Show shun", true, None::<&str>)?,
                    &MenuItem::with_id(app, "config", "Config", true, None::<&str>)?,
                    &MenuItem::with_id(app, "exit", "Exit", true, None::<&str>)?,
                ],
            )?;
            TrayIconBuilder::new()
                .icon(app.default_window_icon().unwrap().clone())
                .menu(&tray_menu)
                .tooltip("shun")
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "show" => run_command(app, cli::Command::Show),
                    "config" => {
                        let path = config::config_path();
                        if let Err(e) = open_with_editor(path) {
                            log::warn!("tray Config: failed to open config file: {e}");
                        }
                    }
                    "exit" => {
                        app.exit(0);
                    }
                    _ => {}
                })
                .build(app)?;

            // launch key 警告は get_config_and_warnings() で動的生成するので WarningsState は不要
            // 登録が完全失敗した場合は setup error として伝播する
            if let Err(e) = register_shortcuts(app.handle()) {
                log::warn!(
                    "Shortcut registration failed: {e}. App will start without a global shortcut."
                );
            }

            // auto_start 設定に応じてログイン時自動起動を登録/解除
            apply_autostart(app.handle(), config.auto_start);

            // AppImage にはない .desktop エントリ/アイコンを用意する（ランチャーに出すため）。
            // 自分が書いたエントリ以外は触らない。
            #[cfg(target_os = "linux")]
            if config.desktop_integration && desktop::is_appimage() {
                std::thread::spawn(|| match desktop::install() {
                    Ok((desktop::Installed::Created | desktop::Installed::Updated, path)) => {
                        info!("desktop entry written: {}", path.display());
                    }
                    Ok(_) => {}
                    Err(e) => log::warn!("desktop entry: {e}"),
                });
            }

            // State and the hidden main window are ready. Start control before accepting
            // startup commands; D-Bus activation has no CLI action to duplicate.
            #[cfg(target_os = "linux")]
            control::start(app.handle())?;
            let args: Vec<String> = std::env::args().skip(1).collect();
            if let Some(cmd) = cli::startup_command(&args) {
                run_command(app.handle(), cmd);
            }

            // Config にエラーがある場合は起動時にウィンドウを表示して警告を見せる
            // （launch shortcut が変わっていてウィンドウを開けなくなる問題を防ぐ）
            let (config_at_start, startup_warnings) = config::load_config();
            let launch_is_invalid = config_at_start
                .keybindings
                .launch
                .parse::<Shortcut>()
                .is_err();
            let has_warnings = !startup_warnings.is_empty() || launch_is_invalid;
            let has_warnings = has_warnings && cli::allows_startup_warning(&args);
            if has_warnings {
                log::warn!("Config has errors at startup — showing window immediately");
                run_command(app.handle(), cli::Command::Show);
            }

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            frontend_ready,
            get_config_and_warnings,
            should_round_corners,
            get_apps,
            search_items,
            launch_item,
            complete_path,
            exit_app,
            list_config_files,
            open_config,
            delete_config_file,
            open_history,
            delete_history_item,
            save_to_local,
            reset_local,
            reload,
            get_last_args,
            get_args_history,
            install_update,
            read_preview,
            adjust_for_preview
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

#[cfg(all(test, target_os = "windows"))]
mod tests {
    use super::build_scoop_ps_cmd;

    const LOG: &str = "C:/Users/test/AppData/Roaming/shun/scoop_update.log";

    #[test]
    fn scoop_ps_cmd_waits_for_pid() {
        let cmd = build_scoop_ps_cmd(42, "C:/scoop/apps/shun/current/shun.exe", LOG);
        assert!(cmd.contains("Get-Process -Id 42"));
        assert!(cmd.contains("Start-Sleep -Milliseconds 100"));
    }

    #[test]
    fn scoop_ps_cmd_runs_scoop_update() {
        let cmd = build_scoop_ps_cmd(1, "shun.exe", LOG);
        assert!(cmd.contains("scoop update shun"));
        assert!(cmd.contains("& $scoopCmd update shun"));
    }

    #[test]
    fn scoop_ps_cmd_launches_exe_after_update() {
        let cmd = build_scoop_ps_cmd(1, "C:/scoop/apps/shun/current/shun.exe", LOG);
        assert!(cmd.contains("Test-Path -LiteralPath 'C:/scoop/apps/shun/current/shun.exe'"));
        assert!(cmd.contains("Start-Process -FilePath 'C:/scoop/apps/shun/current/shun.exe'"));
    }

    #[test]
    fn scoop_ps_cmd_escapes_single_quotes_in_path() {
        let launch_str = "C:/user's/scoop/shun.exe".replace('\'', "''");
        let cmd = build_scoop_ps_cmd(1, &launch_str, LOG);
        assert!(cmd.contains("C:/user''s/scoop/shun.exe"));
    }

    #[test]
    fn scoop_ps_cmd_starts_transcript_at_log_path() {
        let cmd = build_scoop_ps_cmd(1, "shun.exe", LOG);
        // `-LiteralPath` は `[` / `]` を含むパスでも安全に扱うため `-Path` より推奨
        assert!(cmd.contains(&format!("Start-Transcript -LiteralPath '{LOG}'")));
        assert!(cmd.contains("Stop-Transcript"));
    }

    #[test]
    fn scoop_ps_cmd_falls_back_to_shims_scoop_cmd() {
        let cmd = build_scoop_ps_cmd(1, "shun.exe", LOG);
        assert!(cmd.contains("Get-Command scoop"));
        assert!(cmd.contains("scoop\\shims\\scoop.cmd"));
    }

    #[test]
    fn scoop_ps_cmd_logs_scoop_exit_code() {
        let cmd = build_scoop_ps_cmd(1, "shun.exe", LOG);
        assert!(cmd.contains("$LASTEXITCODE"));
    }

    /// shun の CWD が scoop の `current` junction の中にあると、子プロセスの
    /// PowerShell がそれを継承して掴んでしまい、`scoop update shun` が
    /// `Remove-Item current` で「使用中」エラーになる。Set-Location で安全地帯へ移動。
    #[test]
    fn scoop_ps_cmd_escapes_junction_before_update() {
        let cmd = build_scoop_ps_cmd(1, "shun.exe", LOG);
        assert!(cmd.contains("Set-Location -LiteralPath $env:TEMP"));
    }
}

#[cfg(test)]
mod hotkey_plan_tests {
    use super::plan_hotkey_registrations;
    use crate::config::{AppEntry, AppHotkeyMode, CompletionType, Config};

    fn app_with_hotkey(name: &str, hotkey: Option<&str>, mode: AppHotkeyMode) -> AppEntry {
        AppEntry {
            name: name.to_string(),
            path: "some.exe".to_string(),
            args: vec![],
            workdir: None,
            completion: CompletionType::default(),
            completion_list: vec![],
            completion_command: None,
            completion_search_mode: None,
            hotkey: hotkey.map(|s| s.to_string()),
            hotkey_mode: mode,
            window_app: None,
            window_title: None,
            window_title_exclude: None,
        }
    }

    #[test]
    fn native_registration_retains_entry_and_mode_with_current_overrides() {
        use super::{native_launch_item, NativeOperation, NativeRequest};
        use std::sync::{atomic::AtomicBool, Arc};
        let mut config = Config::default();
        config.apps.push(app_with_hotkey(
            "registered",
            Some("F11"),
            AppHotkeyMode::Toggle,
        ));
        let entry = Arc::new(config.apps[0].clone());
        let operation = Arc::new(NativeOperation::App(
            Arc::clone(&entry),
            AppHotkeyMode::Toggle,
        ));
        config.apps[0].hotkey = Some("F12".into());
        config.apps[0].path = "edited.exe".into();
        config.apps[0].hotkey_mode = AppHotkeyMode::Launch;
        config.apps.push(app_with_hotkey(
            "replacement",
            Some("F11"),
            AppHotkeyMode::Activate,
        ));
        let guard = Arc::new(AtomicBool::new(false));
        let request = NativeRequest::acquire(&operation, &guard).unwrap();
        let NativeOperation::App(captured, mode) = request.operation.as_ref() else {
            panic!("app operation")
        };
        assert!(Arc::ptr_eq(captured, &entry));
        assert_eq!(*mode, AppHotkeyMode::Toggle);
        assert_eq!(native_launch_item(captured, &config).path, "some.exe");
        config.overrides = toml::from_str::<Config>(
            r#"
            [[overrides]]
            name = "registered"
            path = "override.exe"
            args = ["current"]
        "#,
        )
        .unwrap()
        .overrides;
        let item = native_launch_item(captured, &config);
        assert_eq!(item.path, "override.exe");
        assert_eq!(item.args, vec!["current"]);
    }

    #[test]
    fn native_guard_coalesces_only_until_request_finishes_or_is_dropped() {
        use super::{NativeOperation, NativeRequest};
        use std::sync::{atomic::AtomicBool, Arc};
        let operation = Arc::new(NativeOperation::Launch);
        let guard = Arc::new(AtomicBool::new(false));
        let request = NativeRequest::acquire(&operation, &guard).unwrap();
        assert!(NativeRequest::acquire(&operation, &guard).is_none());
        drop(request);
        assert!(NativeRequest::acquire(&operation, &guard).is_some());
        assert!(NativeRequest::acquire(&operation, &guard).is_some());
    }

    #[test]
    fn no_apps_registers_only_launch() {
        let config = Config::default();
        let plan = plan_hotkey_registrations(&config);
        assert!(plan.apps.is_empty());
        assert!(plan.warnings.is_empty());
    }

    #[test]
    fn app_without_hotkey_is_skipped() {
        let mut config = Config::default();
        config
            .apps
            .push(app_with_hotkey("NoHotkey", None, AppHotkeyMode::Launch));
        let plan = plan_hotkey_registrations(&config);
        assert!(plan.apps.is_empty());
        assert!(plan.warnings.is_empty());
    }

    #[test]
    fn valid_app_hotkey_is_planned_with_its_mode() {
        let mut config = Config::default();
        config.apps.push(app_with_hotkey(
            "Neovide",
            Some("Ctrl+Alt+N"),
            AppHotkeyMode::Toggle,
        ));
        let plan = plan_hotkey_registrations(&config);
        assert_eq!(plan.apps.len(), 1);
        assert_eq!(plan.apps[0].entry_index, 0);
        assert_eq!(plan.apps[0].mode, AppHotkeyMode::Toggle);
        assert!(plan.warnings.is_empty());
    }

    #[test]
    fn invalid_app_hotkey_string_warns_and_is_skipped() {
        let mut config = Config::default();
        config.apps.push(app_with_hotkey(
            "Broken",
            Some("not a shortcut !!!"),
            AppHotkeyMode::Launch,
        ));
        let plan = plan_hotkey_registrations(&config);
        assert!(plan.apps.is_empty());
        assert_eq!(plan.warnings.len(), 1);
        assert!(plan.warnings[0].contains("Broken"));
    }

    #[test]
    fn app_hotkey_conflicting_with_launch_key_is_skipped() {
        let mut config = Config::default();
        // launch のデフォルトは "Ctrl+Space"。大文字小文字・空白表記が違っても衝突検出できること。
        config.apps.push(app_with_hotkey(
            "ClashesWithLaunch",
            Some("ctrl+space"),
            AppHotkeyMode::Activate,
        ));
        let plan = plan_hotkey_registrations(&config);
        assert!(plan.apps.is_empty());
        assert_eq!(plan.warnings.len(), 1);
        assert!(plan.warnings[0].contains("conflicts"));
    }

    #[test]
    fn later_app_hotkey_conflicting_with_earlier_app_is_skipped() {
        let mut config = Config::default();
        config.apps.push(app_with_hotkey(
            "First",
            Some("Ctrl+Alt+N"),
            AppHotkeyMode::Launch,
        ));
        config.apps.push(app_with_hotkey(
            "Second",
            Some("Ctrl+Alt+N"),
            AppHotkeyMode::Toggle,
        ));
        let plan = plan_hotkey_registrations(&config);
        // 先勝ち: config 順で最初の "First" だけが登録される
        assert_eq!(plan.apps.len(), 1);
        assert_eq!(plan.apps[0].entry_index, 0);
        assert_eq!(plan.warnings.len(), 1);
        assert!(plan.warnings[0].contains("Second"));
    }

    #[test]
    fn invalid_launch_key_falls_back_to_default_without_warning() {
        let mut config = Config::default();
        config.keybindings.launch = "not a shortcut !!!".to_string();
        let plan = plan_hotkey_registrations(&config);
        // フォールバック後の launch は default_launch ("Ctrl+Space") と等価であること
        assert_eq!(
            plan.launch,
            crate::config::default_launch().parse().unwrap()
        );
        // launch 自体の警告は get_config_and_warnings() 側が動的に出すのでここには積まない
        assert!(plan.warnings.is_empty());
    }

    #[test]
    fn hotkey_command_resolves_launch_and_app_keys() {
        use super::{find_hotkey_target, HotkeyTarget};
        let mut config = Config::default();
        config.keybindings.launch = "Ctrl+Space".to_string();
        config
            .apps
            .push(app_with_hotkey("A", Some("F10"), AppHotkeyMode::Toggle));
        config.apps.push(app_with_hotkey(
            "B",
            Some("Ctrl+Alt+N"),
            AppHotkeyMode::Activate,
        ));

        assert_eq!(
            find_hotkey_target(&config, "ctrl+space"),
            Some(HotkeyTarget::Launch)
        );
        assert_eq!(
            find_hotkey_target(&config, "F10"),
            Some(HotkeyTarget::App(0, AppHotkeyMode::Toggle))
        );
        // Matching goes through parsed shortcuts, so spelling differences don't matter.
        assert_eq!(
            find_hotkey_target(&config, "alt+ctrl+n"),
            Some(HotkeyTarget::App(1, AppHotkeyMode::Activate))
        );
        assert_eq!(find_hotkey_target(&config, "F11"), None);
        assert_eq!(find_hotkey_target(&config, "not a key"), None);
    }

    #[test]
    fn hotkey_command_ignores_losing_duplicate_hotkeys() {
        use super::{find_hotkey_target, HotkeyTarget};
        let mut config = Config::default();
        config.keybindings.launch = "F10".to_string();
        config
            .apps
            .push(app_with_hotkey("Loser", Some("F10"), AppHotkeyMode::Launch));
        // launch always wins over an app claiming the same key
        assert_eq!(
            find_hotkey_target(&config, "F10"),
            Some(HotkeyTarget::Launch)
        );
    }

    #[test]
    fn executing_invalid_or_unregistered_hotkeys_reports_an_error_without_action() {
        let config = Config::default();
        for key in ["not a shortcut !!!", "F11"] {
            let result = super::execute_hotkey(&config, key, || {
                panic!("invalid/unregistered hotkey must not run an operation")
            });
            assert!(result.unwrap_err().contains("not a registered hotkey"));
        }
    }

    #[test]
    fn executing_launch_hotkey_once_preserves_the_operation_error() {
        let config = Config::default();
        let mut calls = 0;
        let result = super::execute_hotkey(&config, &config.keybindings.launch, || {
            calls += 1;
            Err("window operation failed".into())
        });
        assert_eq!(calls, 1);
        assert_eq!(result.unwrap_err(), "window operation failed");
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn executing_app_hotkey_returns_the_actual_launch_failure() {
        let directory = tempfile::tempdir().unwrap();
        let mut config = Config::default();
        let mut entry = app_with_hotkey("Missing target", Some("F11"), AppHotkeyMode::Launch);
        entry.path = directory
            .path()
            .join("does-not-exist")
            .to_string_lossy()
            .into_owned();
        config.apps.push(entry);
        let error = super::execute_hotkey(&config, "F11", || {
            panic!("app key must not execute the launcher action")
        })
        .unwrap_err();
        assert!(error.contains("failed to launch/activate"));
        assert!(error.contains("Missing target"));
    }
}

#[cfg(test)]
mod editor_command_tests {
    use super::split_editor_command;

    #[test]
    fn splits_program_and_args() {
        assert_eq!(split_editor_command("todoke"), Some(("todoke", vec![])));
        assert_eq!(
            split_editor_command("code -n --wait"),
            Some(("code", vec!["-n", "--wait"]))
        );
    }

    #[test]
    fn collapses_repeated_whitespace() {
        assert_eq!(
            split_editor_command("  code   -n  "),
            Some(("code", vec!["-n"]))
        );
    }

    #[test]
    fn empty_or_blank_yields_none() {
        assert_eq!(split_editor_command(""), None);
        assert_eq!(split_editor_command("   "), None);
    }
}
