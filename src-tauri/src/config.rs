use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// [theme] セクション。preset 名 + 個別カラー上書き。
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ThemeConfig {
    /// プリセット名: "catppuccin-mocha" | "catppuccin-latte" | "nord" | "dracula" | "tokyo-night" | "one-half-dark" | "solarized-dark" | "solarized-light"
    #[serde(default)]
    pub preset: String,
    // 個別カラー上書き (省略可)
    pub bg: Option<String>,
    pub surface: Option<String>,
    pub overlay: Option<String>,
    pub muted: Option<String>,
    pub text: Option<String>,
    pub blue: Option<String>,
    pub purple: Option<String>,
    pub green: Option<String>,
    pub red: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "snake_case")]
pub enum SearchMode {
    #[default]
    Fuzzy, // ファジー検索 (デフォルト)
    Exact,       // 部分一致
    Migemo,      // migemo 検索（日本語ローマ字入力で日本語ファイル名を検索）
    FuzzyMigemo, // fuzzy と migemo の OR（union）
    ExactMigemo, // exact と migemo の OR（union）
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "snake_case")]
pub enum SortOrder {
    #[default]
    CountFirst, // 回数 -> 直近 -> アルファベット (デフォルト)
    RecentFirst, // 直近 -> 回数 -> アルファベット
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "snake_case")]
pub enum IconStyle {
    #[default]
    Unicode, // Unicode symbols (≈ = あ # ⌚)
    Svg, // Inline SVG icons
}

/// ランチャーを表示するモニターの指定
/// - "cursor"  : カーソルのあるモニター (デフォルト)
/// - "primary" : プライマリモニター
/// - "0", "1", … : インデックス指定
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(untagged)]
pub enum MonitorTarget {
    Named(String), // "cursor" | "primary"
    Index(usize),  // 0, 1, 2, …
}

impl Default for MonitorTarget {
    fn default() -> Self {
        MonitorTarget::Named("cursor".to_string())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Config {
    #[serde(default)]
    pub keybindings: Keybindings,
    #[serde(default)]
    pub search_mode: SearchMode,
    #[serde(default)]
    pub sort_order: SortOrder,
    #[serde(default)]
    pub hide_on_blur: bool,
    #[serde(default = "default_true")]
    pub auto_start: bool,
    /// Linux only: keep the AppImage's `.desktop` entry and icon in place.
    #[serde(default = "default_true")]
    pub desktop_integration: bool,
    /// Linux/niri only: sync included binds and install public D-Bus activation (opt-in).
    #[serde(default)]
    pub niri: bool,
    #[serde(default = "default_update_check_interval")]
    pub update_check_interval: u64,
    #[serde(default = "default_window_width")]
    pub window_width: u32,
    #[serde(default = "default_max_items")]
    pub max_items: usize,
    #[serde(default = "default_max_completions")]
    pub max_completions: usize,
    #[serde(default = "default_font_size")]
    pub font_size: u32,
    #[serde(default = "default_opacity")]
    pub opacity: f64,
    #[serde(default = "default_history_max_items")]
    pub history_max_items: usize,
    #[serde(default)]
    pub theme: ThemeConfig,
    #[serde(default)]
    pub log: LogConfig,
    #[serde(default)]
    pub icon_style: IconStyle,
    #[serde(default)]
    pub monitor: MonitorTarget,
    pub position_x: Option<f64>,
    pub position_y: Option<f64>,
    #[serde(default = "default_preview_width")]
    pub preview_width: u32,
    #[serde(default = "default_max_preview_lines")]
    pub max_preview_lines: usize,
    #[serde(default = "default_true")]
    pub preview_args: bool,
    #[serde(default = "default_true")]
    pub preview_search: bool,
    #[serde(default)]
    pub vars: HashMap<String, String>,
    /// `/config` `/history` で使うエディタコマンド。未設定なら OS のファイル関連付けで開く。
    /// "todoke", "code -n" のように空白区切りでコマンド+引数を指定できる（クォート非対応）。
    #[serde(default)]
    pub editor_command: Option<String>,
    #[serde(default)]
    pub apps: Vec<AppEntry>,
    #[serde(default)]
    pub scan_dirs: Vec<ScanDir>,
    #[serde(default)]
    pub overrides: Vec<AppOverride>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Keybindings {
    #[serde(default = "default_launch")]
    pub launch: String,
    #[serde(default = "default_next")]
    pub next: String,
    #[serde(default = "default_prev")]
    pub prev: String,
    #[serde(default = "default_confirm")]
    pub confirm: String,
    #[serde(default = "default_arg_mode")]
    pub arg_mode: String,
    #[serde(default = "default_accept_word")]
    pub accept_word: String,
    #[serde(default = "default_accept_line")]
    pub accept_line: String,
    #[serde(default = "default_delete_word")]
    pub delete_word: String,
    #[serde(default = "default_delete_line")]
    pub delete_line: String,
    #[serde(default = "default_run_query")]
    pub run_query: String,
    #[serde(default = "default_close")]
    pub close: String,
    #[serde(default = "default_delete_item")]
    pub delete_item: String,
    #[serde(default = "default_cycle_search_mode")]
    pub cycle_search_mode: String,
    #[serde(default = "default_cycle_sort_order")]
    pub cycle_sort_order: String,
    #[serde(default = "default_toggle_preview")]
    pub toggle_preview: String,
    #[serde(default = "default_preview_scroll_down")]
    pub preview_scroll_down: String,
    #[serde(default = "default_preview_scroll_up")]
    pub preview_scroll_up: String,
}

pub fn default_launch() -> String {
    "Ctrl+Space".to_string()
}
fn default_next() -> String {
    "Ctrl+n".to_string()
}
fn default_prev() -> String {
    "Ctrl+p".to_string()
}
fn default_confirm() -> String {
    "Enter".to_string()
}
fn default_arg_mode() -> String {
    "Tab".to_string()
}
fn default_accept_word() -> String {
    "Ctrl+f".to_string()
}
fn default_accept_line() -> String {
    "Ctrl+e".to_string()
}
fn default_delete_word() -> String {
    "Ctrl+w".to_string()
}
fn default_delete_line() -> String {
    "Ctrl+u".to_string()
}
fn default_run_query() -> String {
    "Shift+Enter".to_string()
}
fn default_close() -> String {
    "Escape".to_string()
}
fn default_delete_item() -> String {
    "Ctrl+d".to_string()
}
fn default_cycle_search_mode() -> String {
    "Ctrl+Shift+m".to_string()
}
fn default_cycle_sort_order() -> String {
    "Ctrl+Shift+o".to_string()
}
fn default_toggle_preview() -> String {
    "Ctrl+Shift+p".to_string()
}
fn default_preview_scroll_down() -> String {
    "Ctrl+j".to_string()
}
fn default_preview_scroll_up() -> String {
    "Ctrl+k".to_string()
}
fn default_true() -> bool {
    true
}
fn default_log_level() -> String {
    // info (not warn) so the startup/update environment records are kept by default
    "info".to_string()
}
fn default_log_max_file_size_kb() -> u64 {
    2048 // 2 MB
}
fn default_log_rotation() -> String {
    // 16 rotated generations + the active file: worst case 17 x 2 MB = 34 MB.
    "16".to_string()
}
fn default_log_retention_days() -> u64 {
    30
}
fn default_update_check_interval() -> u64 {
    3600
}
fn default_window_width() -> u32 {
    620
}
fn default_preview_width() -> u32 {
    400
}
fn default_max_preview_lines() -> usize {
    500
}
fn default_max_items() -> usize {
    8
}
fn default_max_completions() -> usize {
    6
}
fn default_font_size() -> u32 {
    14
}
fn default_opacity() -> f64 {
    1.0
}
fn default_history_max_items() -> usize {
    1000
}

impl Default for Keybindings {
    fn default() -> Self {
        Self {
            launch: default_launch(),
            next: default_next(),
            prev: default_prev(),
            confirm: default_confirm(),
            arg_mode: default_arg_mode(),
            accept_word: default_accept_word(),
            accept_line: default_accept_line(),
            delete_word: default_delete_word(),
            delete_line: default_delete_line(),
            run_query: default_run_query(),
            close: default_close(),
            delete_item: default_delete_item(),
            cycle_search_mode: default_cycle_search_mode(),
            cycle_sort_order: default_cycle_sort_order(),
            toggle_preview: default_toggle_preview(),
            preview_scroll_down: default_preview_scroll_down(),
            preview_scroll_up: default_preview_scroll_up(),
        }
    }
}

/// `[[apps]]` の `hotkey` が押された時の動作。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "snake_case")]
pub enum AppHotkeyMode {
    #[default]
    Launch, // 押すたびに新規プロセスとして起動する (デフォルト)
    Activate, // 起動済みならフォアグラウンドへ、未起動なら新規起動する
    Toggle,   // フォアグラウンドならそのウィンドウを最小化、そうでなければ Activate と同じ
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "snake_case")]
pub enum CompletionType {
    #[default]
    Path, // ファイルシステム補完 (デフォルト)
    None,    // 補完なし
    List,    // completion_list から補完
    Command, // completion_command の出力から補完
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppEntry {
    pub name: String,
    pub path: String,
    #[serde(default)]
    pub args: Vec<String>,
    pub workdir: Option<String>,
    #[serde(default)]
    pub completion: CompletionType,
    #[serde(default)]
    pub completion_list: Vec<String>,
    pub completion_command: Option<String>,
    /// アプリ単位の補完検索モード上書き (省略時はグローバルの search_mode を使用)
    pub completion_search_mode: Option<SearchMode>,
    /// このアプリ専用のグローバルホットキー (省略可)。`Shortcut` としてパース可能な文字列
    /// (例: `"Ctrl+Alt+N"`)。省略時はホットキー登録なし。
    pub hotkey: Option<String>,
    /// `hotkey` が押された時の動作。省略時は `"launch"`。
    #[serde(default)]
    pub hotkey_mode: AppHotkeyMode,
    /// `hotkey_mode = "activate"` / `"toggle"` でウィンドウ/プロセスを探す際に照合するアプリ名
    /// (全 OS 共通)。省略時は `path` の file stem（`name` は使わない）。
    /// `wt` → `WindowsTerminal` のように起動スタブと実プロセスが異なる場合や、macOS の
    /// `.app` 名を指定したい場合に使う。
    pub window_app: Option<String>,
    /// activate / toggle の対象を、タイトルにこの文字列を含むウィンドウに限定する
    /// (Windows / macOS のみ、大文字小文字無視の部分一致。macOS は Accessibility 権限が必要 —
    /// 未許可ならログを出してアプリ単位の動作にフォールバックする)。
    /// 同じアプリの複数ウィンドウを区別する用途。
    pub window_title: Option<String>,
    /// タイトルにこの文字列を含むウィンドウを activate / toggle の対象から除外する
    /// (Windows / macOS のみ、大文字小文字無視の部分一致)。
    pub window_title_exclude: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScanDir {
    pub path: String,
    #[serde(default)]
    pub recursive: bool,
    pub extensions: Option<Vec<String>>,
}

/// スキャンで登録されたアイテムへの上書き設定。name で大文字小文字を無視してマッチする。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppOverride {
    /// stem 名マッチ（大文字小文字無視）
    #[serde(default)]
    pub name: String,
    /// 拡張子マッチ（"xlsx", "pdf" など、ドットなし）
    pub ext: Option<String>,
    /// 実行ファイルの上書き（ext マッチ時に元ファイルを {{ file_path }} 等で参照できる）
    pub path: Option<String>,
    pub completion: Option<CompletionType>,
    #[serde(default)]
    pub completion_list: Vec<String>,
    pub completion_command: Option<String>,
    pub args: Option<Vec<String>>,
    pub workdir: Option<String>,
}

/// [log] セクション
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LogConfig {
    /// ログレベル: "debug" | "info" | "warn" | "error" | "off"
    #[serde(default = "default_log_level")]
    pub level: String,
    /// ローテーション前の最大ファイルサイズ (KB, デフォルト: 2048 = 2MB)
    #[serde(default = "default_log_max_file_size_kb")]
    pub max_file_size_kb: u64,
    /// ローテーション戦略: "keep_one" | "keep_all" | 数値 (世代数, デフォルト: 16)
    #[serde(default = "default_log_rotation")]
    pub rotation: String,
    /// ローテーション済みログをこの日数より古ければ起動時に削除 (デフォルト: 30, 0 = 削除しない)
    #[serde(default = "default_log_retention_days")]
    pub retention_days: u64,
}

impl Default for LogConfig {
    fn default() -> Self {
        Self {
            level: default_log_level(),
            max_file_size_kb: default_log_max_file_size_kb(),
            rotation: default_log_rotation(),
            retention_days: default_log_retention_days(),
        }
    }
}

impl LogConfig {
    pub fn to_level_filter(&self) -> log::LevelFilter {
        match self.level.to_lowercase().as_str() {
            "debug" => log::LevelFilter::Debug,
            "info" => log::LevelFilter::Info,
            "warn" => log::LevelFilter::Warn,
            "error" => log::LevelFilter::Error,
            "off" => log::LevelFilter::Off,
            _ => log::LevelFilter::Warn,
        }
    }

    pub fn to_rotation_strategy(&self) -> tauri_plugin_log::RotationStrategy {
        match self.rotation.to_lowercase().as_str() {
            "keep_all" => tauri_plugin_log::RotationStrategy::KeepAll,
            s => match s.parse::<usize>() {
                // KeepSome(0) would underflow inside the plugin's rotate()
                Ok(n) if n >= 1 => tauri_plugin_log::RotationStrategy::KeepSome(n),
                _ => tauri_plugin_log::RotationStrategy::KeepOne,
            },
        }
    }
}

impl Default for Config {
    fn default() -> Self {
        Self {
            keybindings: Keybindings::default(),
            search_mode: SearchMode::default(),
            sort_order: SortOrder::default(),
            hide_on_blur: false,
            auto_start: default_true(),
            desktop_integration: default_true(),
            niri: false,
            update_check_interval: default_update_check_interval(),
            window_width: default_window_width(),
            max_items: default_max_items(),
            max_completions: default_max_completions(),
            font_size: default_font_size(),
            opacity: default_opacity(),
            history_max_items: default_history_max_items(),
            theme: ThemeConfig::default(),
            log: LogConfig::default(),
            icon_style: IconStyle::default(),
            monitor: MonitorTarget::default(),
            position_x: None,
            position_y: None,
            preview_width: default_preview_width(),
            max_preview_lines: default_max_preview_lines(),
            preview_args: default_true(),
            preview_search: default_true(),
            vars: HashMap::new(),
            editor_command: None,
            apps: vec![],
            scan_dirs: vec![],
            overrides: vec![],
        }
    }
}

// ---------------------------------------------------------------------------
// toml::Value レベルの vars 展開・マージ helpers
// ---------------------------------------------------------------------------

#[cfg(test)]
fn loader_options() -> teravars::LoadOptions {
    use teravars::MergePolicy;
    let mut options = teravars::LoadOptions::new()
        .with_render_mode(teravars::RenderMode::MergeBeforeRender)
        .default_merge_policy(MergePolicy::Replace)
        .preserve_unresolved(true)
        .recover_errors(true)
        .independent_roots(true)
        .raw_vars_single_pass(true)
        .preserve_comment_only(true)
        .defer_function("now");
    for name in crate::utils::LAUNCH_TIME_VARS {
        options = options.defer(*name);
    }
    for key in APPEND_KEYS {
        options = options.merge_policy(*key, MergePolicy::AppendArray);
    }
    for key in TABLE_MERGE_KEYS {
        options = options.merge_policy(*key, MergePolicy::ShallowTable);
    }
    options
}

/// 配列を追記するキー（mergeではなくappend）
const APPEND_KEYS: &[&str] = &["apps", "scan_dirs", "overrides"];
/// サブテーブルをキー単位でマージするキー
const TABLE_MERGE_KEYS: &[&str] = &["vars", "keybindings", "theme", "log"];

/// `{{ vars.* }}` / `{{ env.* }}` / `{{ os }}` (および `{% if os == "..." %}` 等の
/// 制御構文) を解決する Tera コンテキストを作る。`{{ args }}` は対象外（launch 時に
/// 別途処理される）。
fn build_vars_ctx(vars: &HashMap<String, String>) -> tera::Context {
    let mut ctx = tera::Context::new();
    ctx.insert("vars", vars);
    let env_map: HashMap<String, String> = std::env::vars().collect();
    ctx.insert("env", &env_map);
    // "windows" | "macos" | "linux" など (`std::env::consts::OS`)。
    // `[[apps]].path` / `hotkey` などを OS ごとに出し分けるのに使う。
    ctx.insert("os", std::env::consts::OS);
    ctx
}

/// toml::Value ツリーの全 String を Tera で展開する（再帰）。
///
/// `args` / `file_*` など launch 時にしか決まらない変数を参照する文字列は
/// ここでは展開せず、そのまま launch 時に回す。`{% if args %}` のような制御構文は
/// 未定義 ident が黙って false 扱いになり、ここで展開するとブロックごと消えてしまうため。
fn expand_value(val: &mut toml::Value, ctx: &tera::Context) {
    match val {
        toml::Value::String(s)
            if crate::utils::has_template_syntax(s)
                && !crate::utils::references_launch_time_var(s) =>
        {
            if let Ok(rendered) = tera::Tera::one_off(s, ctx, false) {
                *s = rendered;
            }
        }
        toml::Value::Array(arr) => arr.iter_mut().for_each(|v| expand_value(v, ctx)),
        toml::Value::Table(t) => t.iter_mut().for_each(|(_, v)| expand_value(v, ctx)),
        _ => {}
    }
}

/// マージ済み toml::Value 全体を vars/env/os で展開する。[vars] セクション自体は
/// 展開しない。`vars` が空でも `{{ env.* }}` / `{{ os }}` は常に使えるようにするため、
/// 空チェックでの早期リターンはしない。
fn expand_config_vars(root: &mut toml::Value, vars: &HashMap<String, String>) {
    let ctx = build_vars_ctx(vars);
    if let toml::Value::Table(table) = root {
        for (key, v) in table.iter_mut() {
            if key != "vars" {
                expand_value(v, &ctx);
            }
        }
    }
}

/// extra を base にマージする（toml::Value レベル）。
/// - APPEND_KEYS: 配列を末尾に追記（非配列同士・型不一致は上書き）
/// - TABLE_MERGE_KEYS: サブテーブルをキー単位でシャローマージ（extra が優先）
/// - その他: extra で上書き
///
/// Why not whole-table `teravars::deep_merge`: `deep_merge` recursively merges
/// every table and appends every array, whereas shun only appends `APPEND_KEYS`
/// and shallow-merges `TABLE_MERGE_KEYS` while replacing all other tables/arrays
/// (including nested entries under `TABLE_MERGE_KEYS` and unknown top-level keys).
/// A future loader migration must use the explicit merge policies.
fn merge_toml(base: &mut toml::Value, extra: toml::Value) {
    let (toml::Value::Table(base_t), toml::Value::Table(extra_t)) = (base, extra) else {
        return;
    };
    for (key, extra_val) in extra_t {
        if APPEND_KEYS.contains(&key.as_str()) {
            if let Some(toml::Value::Array(base_arr)) = base_t.get_mut(&key) {
                if let toml::Value::Array(extra_arr) = extra_val {
                    base_arr.extend(extra_arr);
                    continue;
                }
            }
        } else if TABLE_MERGE_KEYS.contains(&key.as_str()) {
            if let Some(toml::Value::Table(base_sub)) = base_t.get_mut(&key) {
                if let toml::Value::Table(extra_sub) = extra_val {
                    base_sub.extend(extra_sub);
                    continue;
                }
            }
        }
        base_t.insert(key, extra_val);
    }
}

/// ファイルを toml::Value として読み込む。失敗時は空テーブルを返し warnings に追記。
fn read_toml_value(path: &Path, name: &str, warnings: &mut Vec<(String, String)>) -> toml::Value {
    match std::fs::read_to_string(path) {
        Ok(content) => match toml::from_str::<toml::Value>(&content) {
            Ok(v) => v,
            Err(e) => {
                warnings.push((name.to_string(), e.to_string()));
                toml::Value::Table(Default::default())
            }
        },
        Err(e) => {
            warnings.push((name.to_string(), format!("Failed to read: {e}")));
            toml::Value::Table(Default::default())
        }
    }
}

/// toml::Value から vars セクションを抽出する。
fn extract_vars(root: &toml::Value) -> HashMap<String, String> {
    root.get("vars")
        .and_then(|v| v.as_table())
        .map(|t| {
            t.iter()
                .filter_map(|(k, v)| v.as_str().map(|s| (k.clone(), s.to_string())))
                .collect()
        })
        .unwrap_or_default()
}

pub fn config_path() -> PathBuf {
    config_dir().join("config.toml")
}

pub fn local_config_path() -> PathBuf {
    config_dir().join("config.local.toml")
}

/// `~/.config/shun/config.toml` が存在すればそのディレクトリを優先し、
/// なければ OS 標準の設定ディレクトリ (Windows: %APPDATA%, macOS: Application Support) に
/// フォールバックする。Linux は元々 dirs_next::config_dir() が `~/.config` を返すため
/// 両者が一致し、この分岐は実質 no-op になる（Windows/macOS 向けの分岐）。
fn resolve_config_dir(home: Option<PathBuf>, fallback: PathBuf) -> PathBuf {
    if let Some(home) = home {
        let xdg_dir = home.join(".config").join("shun");
        if xdg_dir.join("config.toml").exists() {
            return xdg_dir;
        }
    }
    fallback
}

pub fn config_dir() -> PathBuf {
    let fallback = dirs_next::config_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("shun");
    resolve_config_dir(dirs_next::home_dir(), fallback)
}

/// 指定ディレクトリ内の `config.*.toml` ファイルをアルファベット順に返す（`config.toml` 自身は除く）。
///
/// Why not `teravars::discover_config_files`: defaults filter via `path.is_file()`
/// (dropping dangling symlinks and directories), reject `config..toml`, fail
/// on enumeration errors, and rank `config.local.toml` last. The configurable
/// discovery API addresses those differences, but 0.9.0 still skips non-Unicode
/// filenames that shun historically includes using lossy conversion.
pub(crate) fn extra_config_files_in(dir: &Path) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir)
        .ok()
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let path = e.path();
            let name = path.file_name()?.to_string_lossy().to_string();
            if name.starts_with("config.") && name.ends_with(".toml") && name != "config.toml" {
                Some(path)
            } else {
                None
            }
        })
        .collect();
    files.sort();
    files
}

/// config.*.toml ファイルをアルファベット順に返す（config.toml 自身は除く）
pub fn extra_config_files() -> Vec<PathBuf> {
    extra_config_files_in(&config_dir())
}

#[cfg(test)]
fn teravars_report(dir: &Path) -> teravars::LoadReport {
    let paths = teravars::discover_config_files_with(
        dir,
        &teravars::DiscoveryOptions {
            allow_empty_extra: true,
            file_type: teravars::DiscoveryFileType::AnyEntry,
            errors: teravars::DiscoveryErrors::Ignore,
            ..Default::default()
        },
    )
    .unwrap();
    let mut ctx = teravars::Context::new();
    ctx.insert("os", std::env::consts::OS);
    ctx.insert("env", &std::env::vars().collect::<HashMap<_, _>>());
    teravars::load_merged_report(paths, &mut teravars::Engine::new(), &ctx, &loader_options())
}

fn merged_config(dir: &Path) -> (toml::Value, Vec<(String, String)>) {
    let mut warnings = Vec::new();
    let mut merged = read_toml_value(&dir.join("config.toml"), "config.toml", &mut warnings);
    let local_path = dir.join("config.local.toml");
    for extra_path in extra_config_files_in(dir) {
        if extra_path == local_path {
            continue;
        }
        let fname = extra_path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        let extra = read_toml_value(&extra_path, &fname, &mut warnings);
        merge_toml(&mut merged, extra);
    }
    if local_path.exists() {
        let fname = local_path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| "config.local.toml".to_string());
        let extra = read_toml_value(&local_path, &fname, &mut warnings);
        merge_toml(&mut merged, extra);
    }
    let vars = extract_vars(&merged);
    expand_config_vars(&mut merged, &vars);
    (merged, warnings)
}

/// Load base, alphabetical extras, then local.
///
/// Why not `teravars::load_merged_with`: v0.7.0 rendered raw TOML, breaking
/// Windows backslashes, unresolved expressions and final-var overrides; also
/// lacked per-root recovery and preservation of raw vars and runtime blocks.
/// v0.8.0 added merge-before-render and recovery, but rejected independent
/// roots with the same identity, indirect runtime expansion and comment-only
/// literals. v0.9.0 resolves those three differences with opt-in policies;
/// its Tera 2 parser still cannot render valid Tera 1 load-time syntax such as
/// dotted numeric array indices. The pinned probes show both the improvements
/// and the remaining blocker. Keep native loading until compatible rendering
/// is available or the owner explicitly accepts changed template semantics.
/// Document-level blocks remain invalid TOML; quoted templated keys stay
/// literal. Per-source rendering is not equivalent.
pub(crate) fn load_config_from_dir(dir: &Path) -> (Config, Vec<(String, String)>) {
    let path = dir.join("config.toml");

    if !path.exists() {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let _ = std::fs::write(&path, default_config_toml());
        return (Config::default(), Vec::new());
    }

    let (merged, mut warnings) = merged_config(dir);

    // ③ 展開済み toml::Value を Config にパース
    let config = toml::to_string(&merged)
        .ok()
        .and_then(|s| toml::from_str::<Config>(&s).ok())
        .unwrap_or_else(|| {
            warnings.push((
                "config.toml".to_string(),
                "Failed to parse config after vars expansion".to_string(),
            ));
            Config::default()
        });

    (config, warnings)
}

pub fn load_config() -> (Config, Vec<(String, String)>) {
    load_config_from_dir(&config_dir())
}

fn default_config_toml() -> String {
    r##"# Search mode: "fuzzy" (default) | "exact" | "migemo" (romaji → Japanese)
search_mode = "fuzzy"

# Sort order: "count_first" (default) | "recent_first"
sort_order = "count_first"

# Auto-hide when the launcher loses focus
hide_on_blur = false

# Start automatically at login (default: true); set to false to disable
auto_start = true

# Linux only: write shun's .desktop entry and icon for AppImage (default: true)
desktop_integration = true

# Linux/niri only: sync shun-binds.kdl and install public D-Bus cold activation
# Requires an existing include; disabled by default; never modifies niri's main config
niri = false

# Update check interval in seconds (0 to disable)
update_check_interval = 3600

# Launcher window width in pixels
window_width = 620

# Max items shown in the results list
max_items = 8

# Max items shown in the completion dropdown
max_completions = 6

# Font size in pixels (default: 14)
# font_size = 14

# Window opacity 0.0–1.0 (default: 1.0)
# opacity = 1.0

# Maximum number of history entries to keep (default: 1000)
# history_max_items = 1000

# Status badge icon style: "unicode" (default) | "svg"
# icon_style = "unicode"

# Monitor to show the launcher on: "cursor" (default) | "primary" | 0 | 1 | ...
# monitor = "cursor"

# Preview panel: show when browsing files in args mode (default: true)
# preview_args = true

# Preview panel: show when navigating search results (default: false)
# preview_search = true

# Preview panel width in pixels (default: 400)
# preview_width = 400

# Max lines to load for file preview (default: 500)
# max_preview_lines = 500

# Editor command used by /config and /history (default: unset → OS file association)
# Space-separated command + args (no quoting support), e.g. "code -n" or "todoke"
# editor_command = "todoke"

[keybindings]
launch            = "Ctrl+Space"   # Global hotkey to show/hide
next              = "Ctrl+n"
prev              = "Ctrl+p"
confirm           = "Enter"
arg_mode          = "Tab"
accept_word       = "Ctrl+f"      # Accept next word of ghost text
accept_line       = "Ctrl+e"      # Accept full ghost text
delete_word       = "Ctrl+w"      # Delete word before cursor
delete_line       = "Ctrl+u"      # Delete to beginning of line
run_query         = "Shift+Enter" # Run typed query directly (skip history results)
close             = "Escape"
delete_item       = "Ctrl+d"      # Delete selected history item
cycle_search_mode   = "Ctrl+Shift+m" # Cycle search mode (fuzzy → exact → migemo)
cycle_sort_order    = "Ctrl+Shift+o" # Cycle sort order (count_first ↔ recent_first)
toggle_preview      = "Ctrl+Shift+p" # Toggle file preview panel
preview_scroll_down = "Ctrl+j"       # Scroll preview panel down
preview_scroll_up   = "Ctrl+k"       # Scroll preview panel up

# Theme — preset + optional per-color overrides
# preset: "catppuccin-mocha" (default) | "catppuccin-latte" | "nord" | "dracula" | "tokyo-night" | "one-half-dark" | "solarized-dark" | "solarized-light"
# [theme]
# preset  = "nord"
# bg      = "#1a1a2e"
# surface = "#16213e"
# overlay = "#0f3460"
# muted   = "#533483"
# text    = "#e0e0e0"
# blue    = "#88c0d0"
# purple  = "#b48ead"
# green   = "#a3be8c"
# red     = "#bf616a"

# Logging — rotated by size; files older than retention_days are pruned at startup
# Defaults keep roughly a month: 2 MB x (16 rotated + 1 active) = 34 MB worst case
# [log]
# level            = "info"   # "debug" | "info" (default) | "warn" | "error" | "off"
# max_file_size_kb = 2048
# rotation         = "16"     # number of rotated files to keep | "keep_one" | "keep_all"
# retention_days   = 30       # 0 = never prune by age

# User-defined variables — reference with {{ vars.my_var }} in path/args
# [vars]
# src_dir  = "~/src/github.com/yourname"
# work_dir = "C:/work"

# Register apps individually
# [[apps]]
# name                   = "My Editor"
# path                   = "nvim"
# args                   = ["--flag"]
# workdir                = "~/src"
# completion             = "path"     # "path" | "none" | "list" | "command"
# completion_list        = ["start", "stop", "restart"]
# completion_command     = "git branch --format='%(refname:short)'"
# completion_search_mode = "fuzzy"    # "fuzzy" | "exact" | "migemo"
# hotkey                 = "Ctrl+Alt+N" # optional per-app global hotkey
# hotkey_mode            = "launch"     # "launch" (default) | "activate" | "toggle"
# window_app             = "WindowsTerminal" # app/process name to match for activate/toggle (default: stem of path)
# window_title           = "Yazi"            # Windows/macOS: also require this substring in the window title
# window_title_exclude   = "Yazi"            # Windows/macOS: skip windows whose title contains this substring

# Auto-register scripts from directories (non-existent paths are silently ignored)
# Windows
# [[scan_dirs]]
# path       = "~/bin"
# recursive  = false
# extensions = ["exe", "bat", "ps1", "cmd"]

# macOS / Linux
# [[scan_dirs]]
# path       = "~/.local/bin"
# recursive  = false
# extensions = ["sh", "py"]
"##
    .to_string()
}

#[cfg(test)]
fn merge_local_config(base: &mut Config, local_content: &str) -> Result<(), String> {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("config.toml"),
        toml::to_string(base).unwrap(),
    )
    .unwrap();
    std::fs::write(dir.path().join("config.local.toml"), local_content).unwrap();
    let (config, warnings) = load_config_from_dir(dir.path());
    *base = config;
    if let Some((_, warning)) = warnings.into_iter().next() {
        Err(warning)
    } else {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn teravars_fatal_load_report_surfaces_error() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        std::fs::write(&path, "invalid = [").unwrap();
        let report = teravars::load_merged_report(
            [path],
            &mut teravars::Engine::new(),
            &teravars::Context::new(),
            &loader_options().recover_errors(false),
        );
        assert!(report.error.is_some());
        assert!(report.diagnostics.iter().any(|d| !d.recovered));
    }

    #[test]
    fn teravars_nested_includes_use_final_vars_and_include_first_precedence() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir(root.join("nested")).unwrap();
        std::fs::write(
            root.join("nested/leaf.toml"),
            "[[apps]]\nname = 'leaf'\npath = '{{ vars.dir }}/leaf'\n",
        )
        .unwrap();
        std::fs::write(
            root.join("nested/parent.toml"),
            "include = ['leaf.toml']\nwindow_width = 800\n[[apps]]\nname = 'parent'\npath = 'parent'\n",
        )
        .unwrap();
        std::fs::write(
            root.join("config.toml"),
            "include = ['nested/parent.toml']\nwindow_width = 700\n[vars]\ndir = '/base'\n[[apps]]\nname = 'base'\npath = 'base'\n",
        )
        .unwrap();
        std::fs::write(root.join("config.local.toml"), "[vars]\ndir = '/local'\n").unwrap();

        let report = teravars_report(root);
        assert!(report.error.is_none() && report.diagnostics.is_empty());
        assert!(!report.rendered.merged.config.contains_key("include"));
        let cfg: Config = toml::Value::Table(report.rendered.merged.config)
            .try_into()
            .unwrap();
        assert_eq!(cfg.window_width, 700);
        assert_eq!(
            cfg.apps.iter().map(|a| a.name.as_str()).collect::<Vec<_>>(),
            ["leaf", "parent", "base"]
        );
        assert_eq!(cfg.apps[0].path, "/local/leaf");

        // Until migration, include is an ignored unknown key in production.
        let (native, warnings) = load_config_from_dir(root);
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(native.apps.len(), 1);
        assert_eq!(native.apps[0].name, "base");
    }

    #[test]
    fn teravars_failed_include_rolls_back_root_and_attributes_diagnostic() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let bad_root = root.join("config.a.toml");
        let broken = root.join("broken.toml");
        std::fs::write(root.join("config.toml"), "window_width = 700\n").unwrap();
        std::fs::write(
            root.join("good.toml"),
            "window_width = 900\n[[apps]]\nname = 'good'\npath = 'good'\n",
        )
        .unwrap();
        std::fs::write(&broken, "invalid = [").unwrap();
        std::fs::write(&bad_root, "include = ['good.toml', 'broken.toml']\n").unwrap();
        std::fs::write(
            root.join("config.local.toml"),
            "include = ['good.toml']\nmax_items = 3\n",
        )
        .unwrap();

        let report = teravars_report(root);
        assert!(report.error.is_none());
        assert_eq!(report.diagnostics.len(), 1);
        let diagnostic = &report.diagnostics[0];
        assert!(diagnostic.recovered);
        assert_eq!(diagnostic.location.source.as_path(), Some(broken.as_path()));
        assert_eq!(
            diagnostic.included_from[0].source.as_path(),
            Some(bad_root.as_path())
        );
        let cfg: Config = toml::Value::Table(report.rendered.merged.config)
            .try_into()
            .unwrap();
        assert_eq!(cfg.window_width, 900);
        assert_eq!(cfg.max_items, 3);
        assert_eq!(cfg.apps.len(), 1);
        assert_eq!(cfg.apps[0].name, "good");

        let (native, warnings) = load_config_from_dir(root);
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(native.window_width, 700);
        assert_eq!(native.max_items, 3);
        assert!(native.apps.is_empty());
    }

    #[test]
    fn teravars_rejects_cyclic_and_runtime_dependent_includes() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::write(root.join("config.toml"), "window_width = 700\n").unwrap();
        std::fs::write(root.join("config.a.toml"), "include = ['cycle.toml']\n").unwrap();
        std::fs::write(root.join("cycle.toml"), "include = ['config.a.toml']\n").unwrap();
        std::fs::write(
            root.join("config.b.toml"),
            "include = ['{{ args }}.toml']\n",
        )
        .unwrap();
        let report = teravars_report(root);
        assert!(report.error.is_none());
        assert_eq!(report.diagnostics.len(), 2);
        assert!(report.diagnostics.iter().all(|d| d.recovered));
        assert_eq!(
            report.rendered.merged.config["window_width"].as_integer(),
            Some(700)
        );
        assert_eq!(report.diagnostics[0].included_from.len(), 2);
        assert!(matches!(
            report.diagnostics[1].kind,
            teravars::DiagnosticKind::InvalidInclude(_)
        ));
    }

    #[test]
    fn load_time_runtime_reference_boundaries() {
        let cfg = apply_vars(
            r#"
[vars]
args = "load"
file_path = "path"
my_args_dir = "/tmp"
[[apps]]
name = "{{ vars.args }}"
path = "{{ vars.file_path }}"
args = ["{% for a in args_list %}{{ a }}{% endfor %}", "{% if file_ext %}x{% endif %}", "{{ now() }} {{ args }}", "{{ file_other | default(value='fallback') }}", "{{ argsx | default(value='fallback') }}", "{{ vars.my_args_dir }}"]
"#,
        );
        assert_eq!(cfg.apps[0].name, "load");
        assert_eq!(cfg.apps[0].path, "path");
        assert_eq!(
            cfg.apps[0].args[0],
            "{% for a in args_list %}{{ a }}{% endfor %}"
        );
        assert_eq!(cfg.apps[0].args[1], "{% if file_ext %}x{% endif %}");
        assert_eq!(cfg.apps[0].args[2], "{{ now() }} {{ args }}");
        assert_eq!(cfg.apps[0].args[3], "fallback");
        assert_eq!(cfg.apps[0].args[4], "fallback");
        assert_eq!(cfg.apps[0].args[5], "/tmp");
    }

    #[test]
    fn bare_runtime_word_preserves_launch_template() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("config.toml"),
            "[vars]\nlabel = 'hello'\n[[apps]]\nname = 'Tool'\npath = 'tool'\nargs = ['args {{ vars.label }}']\n",
        )
        .unwrap();
        let (cfg, warnings) = load_config_from_dir(dir.path());
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(cfg.apps[0].args[0], "args {{ vars.label }}");
        let ctx = crate::apps::build_template_context(&["extra".to_string()], &cfg.vars, None);
        assert_eq!(
            crate::apps::render_template(&cfg.apps[0].args[0], &ctx),
            "args hello"
        );

        // launch_with_extra uses template syntax in the loaded arguments to
        // decide whether to append extra arguments. Teravars renders this
        // string eagerly, changing that decision even with exact deferrals.
        let report = teravars_report(dir.path());
        assert!(report.error.is_none() && report.diagnostics.is_empty());
        assert_eq!(
            report.rendered.merged.config["apps"][0]["args"][0].as_str(),
            Some("args hello")
        );
    }

    #[test]
    fn tera1_load_time_builtins_remain_available() {
        let cfg = apply_vars(
            r#"
[[apps]]
name = "{{ 42 | as_str }}"
path = "tool"
[[apps]]
name = "{{ now() }}"
path = "tool"
hotkey = '{{ now(utc=true) | date(format="%Y%m%d") }}'
"#,
        );
        assert_eq!(cfg.apps[0].name, "42");
        assert!(cfg.apps[1].name.contains('T'));
        assert!(!cfg.apps[1].name.contains("{{"));
        let date = cfg.apps[1].hotkey.as_deref().unwrap();
        assert_eq!(date.len(), 8);
        assert!(date.bytes().all(|b| b.is_ascii_digit()));
    }

    #[test]
    fn tera1_dotted_array_index_renders_in_application_name() {
        let dir = tempfile::tempdir().unwrap();
        let template = r#"{% set items = ["first", "second"] %}{{ items.0 }}"#;
        std::fs::write(
            dir.path().join("config.toml"),
            format!("[[apps]]\nname = '{template}'\npath = 'tool'\n"),
        )
        .unwrap();
        assert_eq!(
            tera::Tera::one_off(template, &tera::Context::new(), false).unwrap(),
            "first"
        );
        let (cfg, warnings) = load_config_from_dir(dir.path());
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(cfg.apps[0].name, "first");
        let report = teravars_report(dir.path());
        assert!(report.error.is_none() && report.diagnostics.is_empty());
        assert_eq!(
            report.rendered.merged.config["apps"][0]["name"].as_str(),
            Some(template),
            "teravars 0.9.0 cannot render Tera 1 dotted numeric indices"
        );
    }

    #[cfg(unix)]
    #[test]
    fn non_unicode_extra_names_are_loaded_and_listed() {
        use std::os::unix::ffi::OsStrExt;
        let dir = tempfile::tempdir().unwrap();
        let extra = dir
            .path()
            .join(std::ffi::OsStr::from_bytes(b"config.\xff.toml"));
        std::fs::write(dir.path().join("config.toml"), "window_width = 700").unwrap();
        std::fs::write(&extra, "window_width = 900").unwrap();
        assert_eq!(extra_config_files_in(dir.path()), [extra]);
        let (cfg, warnings) = load_config_from_dir(dir.path());
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(cfg.window_width, 900);
    }

    // --- [log] ---

    #[test]
    fn log_defaults_keep_about_a_month() {
        let l = LogConfig::default();
        assert_eq!(l.level, "info");
        assert_eq!(l.max_file_size_kb, 2048);
        assert_eq!(l.retention_days, 30);
        assert!(matches!(
            l.to_rotation_strategy(),
            tauri_plugin_log::RotationStrategy::KeepSome(16)
        ));
    }

    #[test]
    fn log_existing_keys_still_parse() {
        let c: Config = toml::from_str(
            "[log]\nlevel = \"debug\"\nmax_file_size_kb = 512\nrotation = \"keep_one\"\n",
        )
        .unwrap();
        assert_eq!(c.log.max_file_size_kb, 512);
        assert_eq!(c.log.retention_days, 30);
        assert!(matches!(
            c.log.to_rotation_strategy(),
            tauri_plugin_log::RotationStrategy::KeepOne
        ));
        let c: Config =
            toml::from_str("[log]\nrotation = \"keep_all\"\nretention_days = 0\n").unwrap();
        assert!(matches!(
            c.log.to_rotation_strategy(),
            tauri_plugin_log::RotationStrategy::KeepAll
        ));
        assert_eq!(c.log.retention_days, 0);
    }

    #[test]
    fn log_rotation_zero_falls_back_to_keep_one() {
        let c: Config = toml::from_str("[log]\nrotation = \"0\"\n").unwrap();
        assert!(matches!(
            c.log.to_rotation_strategy(),
            tauri_plugin_log::RotationStrategy::KeepOne
        ));
    }

    // --- defaults ---

    #[test]
    fn config_default_values() {
        let c = Config::default();
        assert_eq!(c.search_mode, SearchMode::Fuzzy);
        assert_eq!(c.sort_order, SortOrder::CountFirst);
        assert!(!c.hide_on_blur);
        assert!(c.auto_start);
        assert_eq!(c.update_check_interval, 3600);
        assert_eq!(c.window_width, 620);
        assert_eq!(c.max_items, 8);
        assert_eq!(c.max_completions, 6);
        assert!(c.vars.is_empty());
        assert!(c.apps.is_empty());
        assert!(c.scan_dirs.is_empty());
        assert!(c.overrides.is_empty());
    }

    #[test]
    fn parse_vars_section() {
        let toml = r#"
[vars]
src_dir  = "~/src"
work_dir = "C:/work"
"#;
        let c: Config = toml::from_str(toml).unwrap();
        assert_eq!(c.vars.get("src_dir").map(|s| s.as_str()), Some("~/src"));
        assert_eq!(c.vars.get("work_dir").map(|s| s.as_str()), Some("C:/work"));
    }

    #[test]
    fn parse_theme_preset() {
        let toml = r#"
[theme]
preset = "nord"
"#;
        let c: Config = toml::from_str(toml).unwrap();
        assert_eq!(c.theme.preset, "nord");
        assert!(c.theme.bg.is_none());
    }

    #[test]
    fn parse_theme_with_overrides() {
        let toml = r##"
[theme]
preset = "dracula"
bg     = "#282a36"
text   = "#f8f8f2"
"##;
        let c: Config = toml::from_str(toml).unwrap();
        assert_eq!(c.theme.preset, "dracula");
        assert_eq!(c.theme.bg.as_deref(), Some("#282a36"));
        assert_eq!(c.theme.text.as_deref(), Some("#f8f8f2"));
        assert!(c.theme.blue.is_none());
    }

    #[test]
    fn theme_default_is_empty_preset() {
        let c = Config::default();
        assert_eq!(c.theme.preset, "");
        assert!(c.theme.bg.is_none());
    }

    #[test]
    fn parse_window_and_list_settings() {
        let toml = "window_width = 900\nmax_items = 12\nmax_completions = 10";
        let c: Config = toml::from_str(toml).unwrap();
        assert_eq!(c.window_width, 900);
        assert_eq!(c.max_items, 12);
        assert_eq!(c.max_completions, 10);
    }

    #[test]
    fn keybindings_default_values() {
        let kb = Keybindings::default();
        assert_eq!(kb.launch, "Ctrl+Space");
        assert_eq!(kb.next, "Ctrl+n");
        assert_eq!(kb.prev, "Ctrl+p");
        assert_eq!(kb.confirm, "Enter");
        assert_eq!(kb.arg_mode, "Tab");
        assert_eq!(kb.accept_word, "Ctrl+f");
        assert_eq!(kb.accept_line, "Ctrl+e");
        assert_eq!(kb.delete_word, "Ctrl+w");
        assert_eq!(kb.delete_line, "Ctrl+u");
        assert_eq!(kb.run_query, "Shift+Enter");
        assert_eq!(kb.close, "Escape");
        assert_eq!(kb.delete_item, "Ctrl+d");
    }

    // --- TOML parsing ---

    #[test]
    fn parse_search_mode_and_sort_order() {
        let toml = r#"search_mode = "exact"
sort_order = "recent_first""#;
        let c: Config = toml::from_str(toml).unwrap();
        assert_eq!(c.search_mode, SearchMode::Exact);
        assert_eq!(c.sort_order, SortOrder::RecentFirst);
    }

    #[test]
    fn parse_hide_on_blur() {
        let c: Config = toml::from_str("hide_on_blur = true").unwrap();
        assert!(c.hide_on_blur);
    }

    #[test]
    fn parse_auto_start() {
        let c: Config = toml::from_str("auto_start = false").unwrap();
        assert!(!c.auto_start);
    }

    #[test]
    fn editor_command_defaults_to_none() {
        let c = Config::default();
        assert_eq!(c.editor_command, None);
        let c: Config = toml::from_str("").unwrap();
        assert_eq!(c.editor_command, None);
    }

    #[test]
    fn parse_editor_command() {
        let c: Config = toml::from_str(r#"editor_command = "code -n""#).unwrap();
        assert_eq!(c.editor_command.as_deref(), Some("code -n"));
    }

    #[test]
    fn parse_partial_keybindings_keeps_defaults() {
        let toml = r#"
[keybindings]
next = "Ctrl+j"
"#;
        let c: Config = toml::from_str(toml).unwrap();
        assert_eq!(c.keybindings.next, "Ctrl+j");
        assert_eq!(c.keybindings.prev, "Ctrl+p"); // default intact
        assert_eq!(c.keybindings.close, "Escape");
    }

    #[test]
    fn parse_apps_entry() {
        let toml = r#"
[[apps]]
name = "MyApp"
path = "C:/apps/myapp.exe"
completion = "list"
completion_list = ["start", "stop"]
"#;
        let c: Config = toml::from_str(toml).unwrap();
        assert_eq!(c.apps.len(), 1);
        assert_eq!(c.apps[0].name, "MyApp");
        assert_eq!(c.apps[0].completion, CompletionType::List);
        assert_eq!(c.apps[0].completion_list, vec!["start", "stop"]);
    }

    #[test]
    fn parse_completion_type_variants() {
        let toml = r#"
[[apps]]
name = "A"
path = "/a"
completion = "none"

[[apps]]
name = "B"
path = "/b"
completion = "command"
completion_command = "echo foo"
"#;
        let c: Config = toml::from_str(toml).unwrap();
        assert_eq!(c.apps[0].completion, CompletionType::None);
        assert_eq!(c.apps[1].completion, CompletionType::Command);
        assert_eq!(c.apps[1].completion_command.as_deref(), Some("echo foo"));
    }

    #[test]
    fn app_entry_hotkey_defaults_to_none_and_launch_mode() {
        let toml = r#"
[[apps]]
name = "Neovide"
path = "neovide"
"#;
        let c: Config = toml::from_str(toml).unwrap();
        assert_eq!(c.apps[0].hotkey, None);
        assert_eq!(c.apps[0].hotkey_mode, AppHotkeyMode::Launch);
    }

    #[test]
    fn parse_app_hotkey_and_mode() {
        let toml = r#"
[[apps]]
name        = "Neovide"
path        = "neovide"
hotkey      = "Ctrl+Alt+N"
hotkey_mode = "toggle"
"#;
        let c: Config = toml::from_str(toml).unwrap();
        assert_eq!(c.apps[0].hotkey.as_deref(), Some("Ctrl+Alt+N"));
        assert_eq!(c.apps[0].hotkey_mode, AppHotkeyMode::Toggle);
    }

    #[test]
    fn parse_app_hotkey_mode_activate() {
        let toml = r#"
[[apps]]
name        = "A"
path        = "/a"
hotkey_mode = "activate"
"#;
        let c: Config = toml::from_str(toml).unwrap();
        assert_eq!(c.apps[0].hotkey_mode, AppHotkeyMode::Activate);
    }

    #[test]
    fn parse_window_app() {
        let toml = r#"
[[apps]]
name       = "A"
path       = "/a"
window_app = "Code"
"#;
        let c: Config = toml::from_str(toml).unwrap();
        assert_eq!(c.apps[0].window_app.as_deref(), Some("Code"));
    }

    #[test]
    fn parse_overrides_entry() {
        let toml = r#"
[[overrides]]
name = "scoop"
completion = "list"
completion_list = ["install", "update"]
"#;
        let c: Config = toml::from_str(toml).unwrap();
        assert_eq!(c.overrides.len(), 1);
        assert_eq!(c.overrides[0].name, "scoop");
        assert_eq!(c.overrides[0].completion_list, vec!["install", "update"]);
    }

    #[test]
    fn invalid_toml_falls_back_to_default() {
        let bad = "NOT VALID TOML !!!@#$";
        let c: Config = toml::from_str(bad).unwrap_or_default();
        assert_eq!(c.search_mode, SearchMode::Fuzzy);
    }

    // --- merge_local_config ---

    #[test]
    fn merge_local_appends_scan_dirs() {
        let mut base = Config::default();
        base.scan_dirs.push(ScanDir {
            path: "~/base".to_string(),
            recursive: false,
            extensions: None,
        });
        let local = r#"
[[scan_dirs]]
path = "~/local"
recursive = true
"#;
        merge_local_config(&mut base, local).unwrap();
        assert_eq!(base.scan_dirs.len(), 2);
        assert_eq!(base.scan_dirs[1].path, "~/local");
        assert!(base.scan_dirs[1].recursive);
    }

    #[test]
    fn merge_local_appends_apps() {
        let mut base = Config::default();
        let local = r#"
[[apps]]
name = "LocalApp"
path = "/local/app"
"#;
        merge_local_config(&mut base, local).unwrap();
        assert_eq!(base.apps.len(), 1);
        assert_eq!(base.apps[0].name, "LocalApp");
    }

    #[test]
    fn merge_local_scalar_overrides_only_when_present() {
        let mut base = Config {
            search_mode: SearchMode::Exact,
            ..Default::default()
        };
        // hide_on_blur だけ上書き、search_mode はそのまま
        let local = "hide_on_blur = true";
        merge_local_config(&mut base, local).unwrap();
        assert_eq!(base.search_mode, SearchMode::Exact); // 変わらない
        assert!(base.hide_on_blur); // 上書きされた
    }

    #[test]
    fn merge_local_keybinding_partial_override() {
        let mut base = Config::default();
        base.keybindings.next = "Ctrl+j".to_string();
        let local = r#"
[keybindings]
prev = "Ctrl+k"
"#;
        merge_local_config(&mut base, local).unwrap();
        assert_eq!(base.keybindings.next, "Ctrl+j"); // 変わらない
        assert_eq!(base.keybindings.prev, "Ctrl+k"); // 上書きされた
        assert_eq!(base.keybindings.close, "Escape"); // デフォルトのまま
    }

    #[test]
    fn merge_local_invalid_toml_is_ignored() {
        let mut base = Config {
            search_mode: SearchMode::Exact,
            ..Default::default()
        };
        assert!(merge_local_config(&mut base, "NOT VALID !!!@#$").is_err());
        assert_eq!(base.search_mode, SearchMode::Exact); // 変わらない
    }

    // --- vars 展開 ---

    fn apply_vars(toml_str: &str) -> Config {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("config.toml"), toml_str).unwrap();
        let (cfg, warnings) = load_config_from_dir(dir.path());
        assert!(warnings.is_empty(), "{warnings:?}");
        cfg
    }

    #[test]
    fn os_variable_available_without_vars_section() {
        // [vars] セクションが無くても {{ os }} / {% if os %} が使えることを確認する
        // （expand_config_vars の空チェック早期リターンを廃止したことの回帰テスト）
        let c = apply_vars(
            r#"
[[apps]]
name = "{{ os }}"
path = "dummy"
"#,
        );
        assert_eq!(c.apps[0].name, std::env::consts::OS);
    }

    #[test]
    fn os_conditional_control_only_block_expands() {
        // "{{" を一切含まない制御構文のみの文字列も展開されることを確認する
        let c = apply_vars(
            r#"
[[apps]]
name = "Terminal"
path = "dummy"
hotkey = '{% if os == "windows" %}F12{% else %}F13{% endif %}'
"#,
        );
        let expected = if std::env::consts::OS == "windows" {
            "F12"
        } else {
            "F13"
        };
        assert_eq!(c.apps[0].hotkey.as_deref(), Some(expected));
    }

    #[test]
    fn launch_time_control_blocks_survive_config_load() {
        // {% if args %} は config ロード時のコンテキストに args が無いため、
        // 展開してしまうと「引数なし」で確定して消える。launch 時まで温存されること。
        let c = apply_vars(
            r#"
[vars]
dir = "/tmp"

[[apps]]
name = "grep"
path = "rg"
args = ["{% if args %}--fixed-strings{% endif %}", "{% if args %}{{ args }}{% else %}.{% endif %}"]
"#,
        );
        assert_eq!(
            c.apps[0].args,
            vec![
                "{% if args %}--fixed-strings{% endif %}".to_string(),
                "{% if args %}{{ args }}{% else %}.{% endif %}".to_string(),
            ]
        );
    }

    #[test]
    fn launch_time_vars_skipped_but_os_still_expanded_elsewhere() {
        // launch 時変数を参照しない文字列は従来どおりロード時に展開される
        let c = apply_vars(
            r#"
[[apps]]
name = '{% if os == "linux" %}L{% else %}X{% endif %}'
path = "{{ args }}"
"#,
        );
        let expected = if std::env::consts::OS == "linux" {
            "L"
        } else {
            "X"
        };
        assert_eq!(c.apps[0].name, expected);
        assert_eq!(c.apps[0].path, "{{ args }}");
    }

    #[test]
    fn vars_expanded_in_theme_preset() {
        let c = apply_vars(
            r#"
[vars]
color = "dark"

[theme]
preset = "solarized-{{ vars.color }}"
"#,
        );
        assert_eq!(c.theme.preset, "solarized-dark");
    }

    #[test]
    fn vars_expanded_in_app_name() {
        let c = apply_vars(
            r#"
[vars]
prefix = "My"

[[apps]]
name = "{{ vars.prefix }} Editor"
path = "nvim"
"#,
        );
        assert_eq!(c.apps[0].name, "My Editor");
    }

    #[test]
    fn vars_expanded_in_scan_dirs_path() {
        let c = apply_vars(
            r#"
[vars]
src = "~/src"

[[scan_dirs]]
path = "{{ vars.src }}/scripts"
recursive = false
"#,
        );
        assert_eq!(c.scan_dirs[0].path, "~/src/scripts");
    }

    #[test]
    fn vars_expanded_in_completion_search_mode_enum() {
        // enum フィールドも toml::Value レベルで展開されるので機能する
        let c = apply_vars(
            r#"
[vars]
mode = "migemo"

[[apps]]
name = "Test"
path = "test"
completion_search_mode = "{{ vars.mode }}"
"#,
        );
        assert_eq!(c.apps[0].completion_search_mode, Some(SearchMode::Migemo));
    }

    #[test]
    fn vars_section_not_self_expanded() {
        // [vars] 自体は展開されない（値の中に {{ }} があっても展開しない）
        let toml_str = r#"
[vars]
a = "hello"
b = "{{ vars.a }} world"
"#;
        assert_eq!(apply_vars(toml_str).vars["b"], "{{ vars.a }} world");
    }

    #[test]
    fn vars_expanded_in_workdir() {
        let c = apply_vars(
            r#"
[vars]
src = "~/src"

[[apps]]
name = "Git"
path = "git"
workdir = "{{ vars.src }}/myproject"
"#,
        );
        assert_eq!(c.apps[0].workdir.as_deref(), Some("~/src/myproject"));
    }

    // --- resolve_config_dir ---

    #[test]
    fn resolve_config_dir_prefers_xdg_when_config_toml_exists() {
        let home = tempfile::tempdir().unwrap();
        let fallback = tempfile::tempdir().unwrap();
        let xdg_dir = home.path().join(".config").join("shun");
        std::fs::create_dir_all(&xdg_dir).unwrap();
        std::fs::write(xdg_dir.join("config.toml"), "").unwrap();

        let resolved = resolve_config_dir(
            Some(home.path().to_path_buf()),
            fallback.path().to_path_buf(),
        );
        assert_eq!(resolved, xdg_dir);
    }

    #[test]
    fn resolve_config_dir_falls_back_when_xdg_config_toml_missing() {
        let home = tempfile::tempdir().unwrap();
        let fallback = tempfile::tempdir().unwrap();

        let resolved = resolve_config_dir(
            Some(home.path().to_path_buf()),
            fallback.path().to_path_buf(),
        );
        assert_eq!(resolved, fallback.path());
    }

    #[test]
    fn resolve_config_dir_falls_back_when_home_is_none() {
        let fallback = tempfile::tempdir().unwrap();

        let resolved = resolve_config_dir(None, fallback.path().to_path_buf());
        assert_eq!(resolved, fallback.path());
    }

    // --- load_config_from_dir / merge_toml / extra_config_files_in end-to-end ---

    #[test]
    fn load_config_from_dir_respects_file_order_and_local_last() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("config.toml"),
            r##"
window_width = 600

[keybindings]
next = "Ctrl+j"
prev = "Ctrl+k"

[theme]
preset = "nord"
bg = "#111111"

[log]
level = "warn"
retention_days = 10

[vars]
a = "from-base"
shared = "base"

[[apps]]
name = "BaseApp"
path = "base"

[[scan_dirs]]
path = "~/base"

[[overrides]]
name = "base_ov"
"##,
        )
        .unwrap();
        std::fs::write(
            dir.path().join("config.a.toml"),
            r#"
window_width = 700

[[apps]]
name = "AApp"
path = "a"

[[scan_dirs]]
path = "~/a"

[[overrides]]
name = "a_ov"
"#,
        )
        .unwrap();
        std::fs::write(
            dir.path().join("config.yui.toml"),
            r##"
window_width = 800

[theme]
bg = "#222222"

[vars]
shared = "yui"

[[apps]]
name = "YuiApp"
path = "yui"

[[scan_dirs]]
path = "~/yui"

[[overrides]]
name = "yui_ov"
"##,
        )
        .unwrap();
        std::fs::write(
            dir.path().join("config.local.toml"),
            r#"
window_width = 900

[keybindings]
prev = "Ctrl+p"

[log]
level = "debug"

[vars]
shared = "local"

[[apps]]
name = "LocalApp"
path = "local"

[[scan_dirs]]
path = "~/local"

[[overrides]]
name = "local_ov"
"#,
        )
        .unwrap();

        let (cfg, warnings) = load_config_from_dir(dir.path());
        assert!(warnings.is_empty(), "unexpected warnings: {warnings:?}");
        assert_eq!(cfg.window_width, 900);
        assert_eq!(cfg.keybindings.next, "Ctrl+j");
        assert_eq!(cfg.keybindings.prev, "Ctrl+p");
        assert_eq!(cfg.theme.preset, "nord");
        assert_eq!(cfg.theme.bg.as_deref(), Some("#222222"));
        assert_eq!(cfg.log.level, "debug");
        assert_eq!(cfg.log.retention_days, 10);
        assert_eq!(cfg.vars.get("a").map(String::as_str), Some("from-base"));
        assert_eq!(cfg.vars.get("shared").map(String::as_str), Some("local"));

        let app_names: Vec<&str> = cfg.apps.iter().map(|a| a.name.as_str()).collect();
        assert_eq!(app_names, vec!["BaseApp", "AApp", "YuiApp", "LocalApp"]);
        let scan_paths: Vec<&str> = cfg.scan_dirs.iter().map(|s| s.path.as_str()).collect();
        assert_eq!(scan_paths, vec!["~/base", "~/a", "~/yui", "~/local"]);
        let ov_names: Vec<&str> = cfg.overrides.iter().map(|o| o.name.as_str()).collect();
        assert_eq!(ov_names, vec!["base_ov", "a_ov", "yui_ov", "local_ov"]);
    }

    #[test]
    fn merge_toml_preserves_shallow_table_and_replace_policies() {
        let base_content = r#"
custom_arr = ["a", "b"]

[custom_table]
keep_only_if_deep = true
shared = "base"

[theme]
preset = "nord"
nested = { a = 1, b = 2 }
nested_arr = [1, 2]

[[apps]]
name = "Base"
path = "base"
"#;
        let extra_content = r#"
custom_arr = ["c"]

[custom_table]
shared = "extra"

[theme]
nested = { b = 20 }
nested_arr = [3]

[[apps]]
name = "Extra"
path = "extra"
"#;
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("config.toml"), base_content).unwrap();
        std::fs::write(dir.path().join("config.local.toml"), extra_content).unwrap();
        let (base, warnings) = merged_config(dir.path());
        assert!(warnings.is_empty(), "{warnings:?}");

        // APPEND_KEYS are appended
        let apps = base["apps"].as_array().unwrap();
        assert_eq!(apps.len(), 2);
        assert_eq!(apps[0]["name"].as_str(), Some("Base"));
        assert_eq!(apps[1]["name"].as_str(), Some("Extra"));

        // Non-APPEND_KEYS arrays and non-TABLE_MERGE_KEYS tables are replaced wholesale
        assert_eq!(
            base["custom_arr"]
                .as_array()
                .unwrap()
                .iter()
                .map(|v| v.as_str().unwrap())
                .collect::<Vec<_>>(),
            vec!["c"]
        );
        assert!(base["custom_table"].get("keep_only_if_deep").is_none());
        assert_eq!(base["custom_table"]["shared"].as_str(), Some("extra"));

        // TABLE_MERGE_KEYS are shallow-merged (nested tables/arrays replaced, sibling keys kept)
        assert_eq!(base["theme"]["preset"].as_str(), Some("nord"));
        assert!(base["theme"]["nested"].get("a").is_none());
        assert_eq!(base["theme"]["nested"]["b"].as_integer(), Some(20));
        assert_eq!(
            base["theme"]["nested_arr"]
                .as_array()
                .unwrap()
                .iter()
                .map(|v| v.as_integer().unwrap())
                .collect::<Vec<_>>(),
            vec![3]
        );

        // Malformed table-on-table under an APPEND_KEYS entry still replaces rather than deep-merging
        std::fs::write(dir.path().join("config.toml"), "[apps]\na = 1\n").unwrap();
        std::fs::write(dir.path().join("config.local.toml"), "[apps]\nb = 2\n").unwrap();
        let (malformed_base, warnings) = merged_config(dir.path());
        assert!(warnings.is_empty(), "{warnings:?}");
        assert!(malformed_base["apps"].get("a").is_none());
        assert_eq!(malformed_base["apps"]["b"].as_integer(), Some(2));
    }

    #[test]
    fn load_config_from_dir_creates_default_when_missing() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("nested-config");
        let (cfg, warnings) = load_config_from_dir(&target);
        assert!(warnings.is_empty());
        assert_eq!(cfg.window_width, Config::default().window_width);
        assert!(target.join("config.toml").is_file());
        let second = dir.path().join("with-extras");
        std::fs::create_dir(&second).unwrap();
        std::fs::write(second.join("config.local.toml"), "window_width = 999").unwrap();
        let (cfg, warnings) = load_config_from_dir(&second);
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(cfg.window_width, Config::default().window_width);
        assert!(second.join("config.toml").is_file());
    }

    #[test]
    fn malformed_base_recovers_but_invalid_config_type_falls_back() {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path().join("config.toml");
        let extra = dir.path().join("config.a.toml");
        std::fs::write(&base, "broken = [").unwrap();
        std::fs::write(&extra, "window_width = 999").unwrap();
        let (cfg, warnings) = load_config_from_dir(dir.path());
        assert_eq!(cfg.window_width, 999);
        assert_eq!(warnings.len(), 1);
        assert_eq!(warnings[0].0, "config.toml");

        std::fs::write(&base, "window_width = 700").unwrap();
        std::fs::write(&extra, "window_width = 'invalid'").unwrap();
        let (cfg, warnings) = load_config_from_dir(dir.path());
        assert_eq!(cfg.window_width, Config::default().window_width);
        assert_eq!(warnings.len(), 1);
        assert_eq!(warnings[0].0, "config.toml");
        assert_eq!(warnings[0].1, "Failed to parse config after vars expansion");
    }

    #[test]
    fn load_config_from_dir_local_vars_override_base_templates() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("config.toml"),
            r#"
[vars]
dir = "/base"

[[apps]]
name = "Tool"
path = "{{ vars.dir }}/tool"
"#,
        )
        .unwrap();
        std::fs::write(
            dir.path().join("config.local.toml"),
            r#"
[vars]
dir = "/local"
"#,
        )
        .unwrap();

        let (cfg, warnings) = load_config_from_dir(dir.path());
        assert!(warnings.is_empty(), "unexpected warnings: {warnings:?}");
        assert_eq!(cfg.apps[0].path, "/local/tool");
    }

    #[test]
    fn load_config_from_dir_preserves_raw_vars_section() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("config.toml"),
            r#"
[vars]
a = "hello"
b = "{{ vars.a }} world"

[[apps]]
name = "Raw vars"
path = "{{ vars.b }}"
"#,
        )
        .unwrap();

        let (cfg, warnings) = load_config_from_dir(dir.path());
        assert!(warnings.is_empty(), "unexpected warnings: {warnings:?}");
        assert_eq!(
            cfg.vars.get("b").map(String::as_str),
            Some("{{ vars.a }} world")
        );
        assert_eq!(cfg.apps[0].path, "{{ vars.a }} world");
    }

    #[test]
    fn load_config_from_dir_rejects_document_level_blocks_and_recovers() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("config.toml"), "window_width = 700\n").unwrap();
        std::fs::write(
            dir.path().join("config.block.toml"),
            "{% if os == \"never\" %}\n[[apps]]\nname = \"x\"\npath = \"y\"\n{% endif %}\n",
        )
        .unwrap();
        std::fs::write(dir.path().join("config.local.toml"), "max_items = 3\n").unwrap();

        let (cfg, warnings) = load_config_from_dir(dir.path());
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert_eq!(warnings[0].0, "config.block.toml");
        assert!(cfg.apps.is_empty());
        assert_eq!(cfg.window_width, 700);
        assert_eq!(cfg.max_items, 3);
    }

    #[test]
    fn load_config_from_dir_does_not_render_templated_keys() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("config.toml"),
            "[vars]\nkey = \"name\"\n\"{{ vars.key }}\" = \"value\"\n",
        )
        .unwrap();

        let (cfg, warnings) = load_config_from_dir(dir.path());
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(cfg.vars["{{ vars.key }}"], "value");
        assert!(!cfg.vars.contains_key("name"));
    }

    #[test]
    fn load_config_from_dir_expands_indirect_runtime_templates_once() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("config.toml"),
            r#"
[vars]
runtime = "{{ args }}"

[[apps]]
name = "literal {# comment #}"
path = "prefix {{ vars.runtime }}"
"#,
        )
        .unwrap();

        let (cfg, warnings) = load_config_from_dir(dir.path());
        assert!(warnings.is_empty(), "unexpected warnings: {warnings:?}");
        assert_eq!(cfg.apps[0].name, "literal {# comment #}");
        assert_eq!(cfg.apps[0].path, "prefix {{ args }}");
        assert_eq!(cfg.vars["runtime"], "{{ args }}");

        let report = teravars_report(dir.path());
        assert!(report.error.is_none() && report.diagnostics.is_empty());
        let app = &report.rendered.merged.config["apps"][0];
        assert_eq!(app["name"].as_str(), Some("literal {# comment #}"));
        assert_eq!(app["path"].as_str(), Some("prefix {{ args }}"));
    }

    #[test]
    fn load_config_from_dir_appends_independent_roots_with_same_file_identity() {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path().join("config.toml");
        let alias = dir.path().join("config.alias.toml");
        std::fs::write(&base, "[[apps]]\nname = 'Tool'\npath = 'tool'\n").unwrap();
        std::fs::hard_link(&base, &alias).unwrap();

        let (cfg, warnings) = load_config_from_dir(dir.path());
        assert!(warnings.is_empty(), "unexpected warnings: {warnings:?}");
        assert_eq!(cfg.apps.len(), 2);
        assert!(cfg.apps.iter().all(|app| app.name == "Tool"));

        let report = teravars_report(dir.path());
        assert!(report.error.is_none());
        assert!(report.diagnostics.is_empty());
        assert_eq!(
            report.rendered.merged.config["apps"]
                .as_array()
                .unwrap()
                .len(),
            2
        );
    }

    #[test]
    fn load_config_from_dir_reports_and_recovers_from_broken_extra_and_local() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("config.toml"),
            r#"
[[apps]]
name = "Base"
path = "base"
"#,
        )
        .unwrap();
        std::fs::write(dir.path().join("config.broken.toml"), "NOT VALID TOML = [").unwrap();
        std::fs::write(
            dir.path().join("config.yui.toml"),
            r#"
[[apps]]
name = "Yui"
path = "yui"
"#,
        )
        .unwrap();
        std::fs::write(dir.path().join("config.local.toml"), "ALSO BROKEN = [[").unwrap();
        // A directory matching config.*.toml is also surfaced as a per-file read warning
        std::fs::create_dir(dir.path().join("config.dir.toml")).unwrap();

        let (cfg, warnings) = load_config_from_dir(dir.path());
        let app_names: Vec<&str> = cfg.apps.iter().map(|a| a.name.as_str()).collect();
        assert_eq!(app_names, vec!["Base", "Yui"]);

        let warned_files: Vec<&str> = warnings.iter().map(|(f, _)| f.as_str()).collect();
        assert_eq!(
            warned_files,
            vec!["config.broken.toml", "config.dir.toml", "config.local.toml"]
        );
    }

    #[test]
    fn load_config_from_dir_handles_windows_backslash_vars_and_undefined_exprs() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("config.toml"),
            r#"
[vars]
win_dir = 'C:\Users\me\bin'

[[apps]]
name = "WinTool"
path = "{{ vars.win_dir }}/tool.exe"

[[apps]]
name = "UnknownVar"
path = "{{ unknown_var }}/tool"
"#,
        )
        .unwrap();

        let (cfg, warnings) = load_config_from_dir(dir.path());
        assert!(warnings.is_empty(), "unexpected warnings: {warnings:?}");
        assert_eq!(cfg.apps[0].path, r"C:\Users\me\bin/tool.exe");
        assert_eq!(cfg.apps[1].path, "{{ unknown_var }}/tool");
    }

    #[test]
    fn load_config_from_dir_preserves_mixed_load_and_launch_templates_end_to_end() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("config.toml"),
            r#"
[vars]
prefix = "My"
bin_dir = "/opt/bin"

[[apps]]
name = "{{ vars.prefix }} Mixed"
path = "{{ vars.bin_dir }}/{{ args }}"
hotkey = '{% if os == "windows" %}F12{% else %}F13{% endif %}'
args = [
    "diff",
    "{{ args_list.0 }}",
    "{{ args_list.1 | default(value='HEAD') }}",
    "{% if args %}--fixed-strings{% endif %}",
    '~/memo/{{ now() | date(format="%Y%m%d") }}-{{ args }}.md',
]

[[overrides]]
ext = "xlsx"
path = "viewer"
args = ["{{ file_path }}", "{{ file_stem }}.csv"]
workdir = "{{ file_dir }}"
"#,
        )
        .unwrap();

        let (cfg, warnings) = load_config_from_dir(dir.path());
        assert!(warnings.is_empty(), "unexpected warnings: {warnings:?}");
        assert_eq!(cfg.apps[0].name, "My Mixed");
        let expected_hotkey = if std::env::consts::OS == "windows" {
            "F12"
        } else {
            "F13"
        };
        assert_eq!(cfg.apps[0].hotkey.as_deref(), Some(expected_hotkey));
        // Mixed load + launch expressions survive config load untouched
        assert_eq!(cfg.apps[0].path, "{{ vars.bin_dir }}/{{ args }}");
        assert_eq!(cfg.apps[0].args[1], "{{ args_list.0 }}");
        assert_eq!(
            cfg.apps[0].args[2],
            "{{ args_list.1 | default(value='HEAD') }}"
        );
        assert_eq!(
            cfg.apps[0].args[3],
            "{% if args %}--fixed-strings{% endif %}"
        );
        assert_eq!(
            cfg.apps[0].args[4],
            r#"~/memo/{{ now() | date(format="%Y%m%d") }}-{{ args }}.md"#
        );
        assert_eq!(
            cfg.overrides[0].args.as_deref(),
            Some(
                &[
                    "{{ file_path }}".to_string(),
                    "{{ file_stem }}.csv".to_string()
                ][..]
            )
        );
        assert_eq!(cfg.overrides[0].workdir.as_deref(), Some("{{ file_dir }}"));

        // Verify launch-time rendering resolves all deferred expressions with merged vars
        let extra = vec!["main".to_string()];
        let ctx = crate::apps::build_template_context(&extra, &cfg.vars, Some("/docs/report.xlsx"));
        assert_eq!(
            crate::apps::render_template(&cfg.apps[0].path, &ctx),
            "/opt/bin/main"
        );
        assert_eq!(
            crate::apps::render_template(&cfg.apps[0].args[1], &ctx),
            "main"
        );
        assert_eq!(
            crate::apps::render_template(&cfg.apps[0].args[2], &ctx),
            "HEAD"
        );
        assert_eq!(
            crate::apps::render_template(&cfg.apps[0].args[3], &ctx),
            "--fixed-strings"
        );
        let memo_arg = crate::apps::render_template(&cfg.apps[0].args[4], &ctx);
        assert!(
            memo_arg.starts_with("~/memo/")
                && memo_arg.ends_with("-main.md")
                && memo_arg.len() == "~/memo/YYYYMMDD-main.md".len(),
            "unexpected memo arg: {memo_arg}"
        );
        assert_eq!(
            crate::apps::render_template(&cfg.overrides[0].args.as_ref().unwrap()[0], &ctx),
            "/docs/report.xlsx"
        );
        assert_eq!(
            crate::apps::render_template(&cfg.overrides[0].args.as_ref().unwrap()[1], &ctx),
            "report.csv"
        );
        assert_eq!(
            crate::apps::render_template(cfg.overrides[0].workdir.as_deref().unwrap(), &ctx),
            "/docs"
        );
    }

    #[test]
    fn extra_config_files_in_preserves_alphabetical_order_and_double_dot() {
        let dir = tempfile::tempdir().unwrap();
        for name in [
            "config.toml",
            "config..toml",
            "config.a.toml",
            "config.local.toml",
            "config.z.toml",
            "other.toml",
        ] {
            std::fs::write(dir.path().join(name), "").unwrap();
        }

        let names: Vec<String> = extra_config_files_in(dir.path())
            .into_iter()
            .map(|p| p.file_name().unwrap().to_string_lossy().to_string())
            .collect();
        assert_eq!(
            names,
            vec![
                "config..toml",
                "config.a.toml",
                "config.local.toml",
                "config.z.toml",
            ]
        );

        let missing = dir.path().join("does-not-exist");
        assert!(extra_config_files_in(&missing).is_empty());
    }

    fn try_create_file_symlink(target: &Path, link: &Path) -> bool {
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(target, link).is_ok()
        }
        #[cfg(windows)]
        {
            match std::os::windows::fs::symlink_file(target, link) {
                Ok(()) => true,
                // Unprivileged Windows without Developer Mode returns ERROR_PRIVILEGE_NOT_HELD (1314)
                Err(e) if e.raw_os_error() == Some(1314) => false,
                Err(e) => panic!("unexpected symlink error: {e}"),
            }
        }
    }

    #[test]
    fn load_config_from_dir_handles_symlinked_dotfiles_and_dangling_symlink() {
        let dotfiles = tempfile::tempdir().unwrap();
        let target = dotfiles.path().join("rendered-yui.toml");
        std::fs::write(
            &target,
            r#"
[[apps]]
name = "FromDotfiles"
path = "dotfiles-app"
"#,
        )
        .unwrap();

        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("config.toml"),
            r#"
[[apps]]
name = "Base"
path = "base"
"#,
        )
        .unwrap();

        if !try_create_file_symlink(&target, &dir.path().join("config.yui.toml")) {
            return;
        }
        let dangling_target = dotfiles.path().join("missing.toml");
        assert!(try_create_file_symlink(
            &dangling_target,
            &dir.path().join("config.dangling.toml")
        ));

        assert!(try_create_file_symlink(
            &dangling_target,
            &dir.path().join("config.local.toml")
        ));
        let (cfg, warnings) = load_config_from_dir(dir.path());
        let app_names: Vec<&str> = cfg.apps.iter().map(|a| a.name.as_str()).collect();
        assert_eq!(app_names, vec!["Base", "FromDotfiles"]);
        assert_eq!(warnings.len(), 1);
        assert_eq!(warnings[0].0, "config.dangling.toml");
    }
}
