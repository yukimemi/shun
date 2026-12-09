use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

use teravars::{Context, Engine};

use crate::config::{AppEntry, AppOverride, CompletionType, Config, ScanDir};

/// `[[apps]]` エントリ (`item.name` をキーに) が最後に spawn したプロセスの pid。
///
/// macOS の `app_window::activate_or_launch` が「shun 自身が起動した、まさにこの
/// インスタンス」を window_title 等の曖昧なタイトル一致に頼らず直接操作するために使う
/// （同名の複数インスタンスが実行中でも取り違えない）。プロセス寿命全体で保持する
/// 単純なキャッシュ — エントリごとに直近の pid だけ分かればよく、履歴や永続化は不要。
static LAUNCHED_PIDS: std::sync::LazyLock<
    std::sync::Mutex<std::collections::HashMap<String, u32>>,
> = std::sync::LazyLock::new(|| std::sync::Mutex::new(std::collections::HashMap::new()));

/// `name` のエントリが直近に spawn した pid を記録する。
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub fn record_launched_pid(name: &str, pid: u32) {
    LAUNCHED_PIDS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .insert(name.to_string(), pid);
}

/// `name` のエントリが直近に spawn した pid を返す（記録が無ければ `None`）。
/// 呼び出し側はさらに、そのプロセスがまだ生きているかを別途確認する必要がある。
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub fn launched_pid(name: &str) -> Option<u32> {
    LAUNCHED_PIDS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .get(name)
        .copied()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LaunchItem {
    pub name: String,
    pub path: String,
    pub args: Vec<String>,
    pub workdir: Option<String>,
    pub source: ItemSource,
    #[serde(default)]
    pub completion: CompletionType,
    #[serde(default)]
    pub completion_list: Vec<String>,
    pub completion_command: Option<String>,
    pub completion_search_mode: Option<crate::config::SearchMode>,
    /// history での sort キー。`path\targs` 形式。None なら path を使う。
    #[serde(default)]
    pub history_key: Option<String>,
    /// History template input and which saved fields were replaced by current overrides.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub history_input: Option<HistoryInput>,
    /// override で path が差し替えられた場合の元ファイルパス。
    /// テンプレート内で {{ file_path }} 等として参照できる。
    #[serde(default)]
    pub source_file: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HistoryInput {
    args: Vec<String>,
    #[serde(default)]
    literal_path: bool,
    render_args: bool,
    render_workdir: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum ItemSource {
    Config,
    ScanDir,
    System,
    Url,
    Path,
    History,
}

impl LaunchItem {
    /// history への記録・参照に使うキーを返す。
    /// - History アイテム（再実行）: `history_key`（`key\targs` 形式）をそのまま使う。
    /// - Config アイテム: `name` を使う。複数の Config が同じ exe（例: `powershell`）を
    ///   共有しても name で区別でき、recent_first / count_first が正しく効く。
    /// - それ以外（ScanDir, Path, Url など）: `path` を使う。
    pub fn history_lookup_key(&self) -> &str {
        if let Some(hk) = &self.history_key {
            hk
        } else if matches!(self.source, ItemSource::Config) {
            &self.name
        } else {
            &self.path
        }
    }
}

/// Render a launch-time preview. Failed previews must not become filesystem paths.
pub fn render_template(template: &str, ctx: &Context) -> Result<String, String> {
    render_field(&mut Engine::new(), template, ctx, false).map(|(text, _)| text)
}

/// Name under which each field is analysed; Tera 2's documented
/// `get_template_variables` reports which context roots it references.
const FIELD_TEMPLATE: &str = "shun-launch-field";

/// Render `template`, returning the text and whether it references the extra-argument
/// variables (`args` / `args_list`). The reference set comes from Tera's own analysis of the
/// parsed template, so literal words such as `"args"` inside text or string literals, and
/// members such as `vars.args`, are not references.
fn render_field(
    engine: &mut Engine,
    template: &str,
    ctx: &Context,
    allow_foreign: bool,
) -> Result<(String, bool), String> {
    if !crate::utils::has_template_syntax(template) {
        return Ok((template.to_string(), false));
    }
    let tera = engine.tera_mut();
    if let Err(error) = tera.add_raw_template(FIELD_TEMPLATE, template) {
        if allow_foreign && is_syntax_error(&error) && has_go_format_markers(template) {
            return Ok((template.to_string(), false));
        }
        return Err(error.to_string());
    }
    let uses_args = tera
        .get_template_variables(FIELD_TEMPLATE)
        .map(|names| {
            crate::config::LAUNCH_TIME_NAMES
                .iter()
                .any(|n| names.contains(n))
        })
        .unwrap_or(false);
    engine
        .render(template, ctx)
        .map(|text| (text, uses_args))
        .map_err(|e| e.to_string())
}

// Tera distinguishes lexer/parser errors from reference validation errors.
// teravars re-exports TeraError but not ErrorKind, so compare its public kind
// against a parser error rather than inspecting diagnostic text or Go syntax.
fn is_syntax_error(error: &teravars::TeraError) -> bool {
    static SYNTAX_ERROR: std::sync::LazyLock<teravars::TeraError> =
        std::sync::LazyLock::new(|| {
            Engine::new_minimal()
                .tera_mut()
                .add_raw_template("syntax", "{{")
                .unwrap_err()
        });
    std::mem::discriminant(error.kind()) == std::mem::discriminant(SYNTAX_ERROR.kind())
}

// Only fall back for recognizable foreign syntax. This is a marker check,
// not a Go parser: a complete Go action must contain a dot selector or be
// a block terminator. Native syntax errors must not become launch arguments.
fn has_go_format_markers(template: &str) -> bool {
    static SELECTOR: std::sync::LazyLock<regex::Regex> =
        std::sync::LazyLock::new(|| regex::Regex::new(r"(?:^|\s)\.(?:[A-Za-z_]|\s|$)").unwrap());
    if template.contains("{%") {
        return false;
    }
    let mut has_selector = false;
    for action in template.split("{{").skip(1) {
        let Some((expression, _)) = action.split_once("}}") else {
            return false;
        };
        let expression = expression.trim();
        if SELECTOR.is_match(expression) {
            has_selector = true;
        } else if !matches!(expression, "end" | "else") {
            return false;
        }
    }
    has_selector
}

pub fn build_template_context(
    extra_args: &[String],
    vars: &std::collections::HashMap<String, String>,
    source_file: Option<&str>,
) -> Context {
    let mut ctx = Context::new();
    ctx.insert("args", &extra_args.join(" "));
    ctx.insert("args_list", extra_args);
    let env_map: std::collections::HashMap<String, String> = std::env::vars().collect();
    ctx.insert("env", &env_map);
    // ユーザー定義変数を {{ vars.xxx }} として使えるようにする
    ctx.insert("vars", vars);
    // "windows" | "macos" | "linux" (`std::env::consts::OS`)。OS ごとの出し分け用。
    ctx.insert("os", std::env::consts::OS);
    // override で差し替えられた元ファイルのパス変数
    if let Some(sf) = source_file {
        let p = std::path::Path::new(sf);
        ctx.insert("file_path", sf);
        ctx.insert(
            "file_name",
            p.file_name().and_then(|n| n.to_str()).unwrap_or(""),
        );
        ctx.insert(
            "file_stem",
            p.file_stem().and_then(|n| n.to_str()).unwrap_or(""),
        );
        ctx.insert(
            "file_ext",
            p.extension().and_then(|n| n.to_str()).unwrap_or(""),
        );
        ctx.insert(
            "file_dir",
            p.parent().and_then(|d| d.to_str()).unwrap_or(""),
        );
    }
    ctx
}

/// `path` / `args` / `workdir` after launch-time rendering.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedLaunch {
    pub path: String,
    pub args: Vec<String>,
    pub workdir: Option<String>,
    pub(crate) path_consumes_args: bool,
}

/// Render an item's launch-time templates and decide where `extra_args` go.
///
/// If `path` or any `args` entry references `args` / `args_list` (in a value or a control
/// block, directly or through a variable that already expanded to such a reference at load
/// time) the extra arguments are consumed by the template. Otherwise they are appended to the
/// rendered `args`; `workdir` templates never consume them.
pub fn resolve_launch(
    item: &LaunchItem,
    extra_args: &[String],
    vars: &std::collections::HashMap<String, String>,
) -> Result<ResolvedLaunch, String> {
    resolve_launch_with_engine(item, extra_args, vars, Engine::new())
}

fn resolve_launch_with_engine(
    item: &LaunchItem,
    extra_args: &[String],
    vars: &std::collections::HashMap<String, String>,
    mut engine: Engine,
) -> Result<ResolvedLaunch, String> {
    let mut render = |field: &str, template: &str, ctx: &Context| {
        render_field(&mut engine, template, ctx, field == "args")
            .map_err(|error| format!("{}: {field} template: {error}", item.name))
    };
    if let Some(input) = item
        .history_input
        .as_ref()
        .filter(|_| matches!(item.source, ItemSource::History) && extra_args.is_empty())
    {
        let path_ctx = build_template_context(&input.args, vars, item.source_file.as_deref());
        let (path, path_consumes_args) = if input.literal_path {
            (item.path.clone(), false)
        } else {
            render("path", &item.path, &path_ctx)?
        };
        return Ok(ResolvedLaunch {
            path,
            args: if input.render_args {
                item.args
                    .iter()
                    .map(|a| render("args", a, &path_ctx).map(|v| v.0))
                    .collect::<Result<_, _>>()?
            } else {
                item.args.clone()
            },
            workdir: if input.render_workdir {
                item.workdir
                    .as_deref()
                    .map(|w| render("workdir", w, &path_ctx).map(|v| v.0))
                    .transpose()?
            } else {
                item.workdir.clone()
            },
            path_consumes_args,
        });
    }
    let ctx = build_template_context(extra_args, vars, item.source_file.as_deref());
    let (path, path_consumes_args) = if matches!(
        item.source,
        ItemSource::Path | ItemSource::Url | ItemSource::ScanDir | ItemSource::System
    ) && item
        .source_file
        .as_ref()
        .is_none_or(|original| original == &item.path)
    {
        (item.path.clone(), false)
    } else if extra_args.is_empty() && crate::utils::has_template_syntax(&item.path) {
        let item_ctx = build_template_context(&item.args, vars, item.source_file.as_deref());
        let fallback = render("path", &item.path, &item_ctx);
        if matches!(item.source, ItemSource::History)
            || fallback.as_ref().is_ok_and(|v| is_url(&v.0))
        {
            fallback?
        } else {
            render("path", &item.path, &ctx)?
        }
    } else {
        render("path", &item.path, &ctx)?
    };
    let mut consumed = path_consumes_args;
    let mut args = Vec::with_capacity(item.args.len() + extra_args.len());
    for arg in &item.args {
        let (rendered, uses_args) = render("args", arg, &ctx)?;
        consumed |= uses_args;
        args.push(rendered);
    }
    let workdir = item
        .workdir
        .as_deref()
        .map(|w| render("workdir", w, &ctx).map(|v| v.0))
        .transpose()?;
    if !consumed {
        args.extend(extra_args.iter().cloned());
    }
    Ok(ResolvedLaunch {
        path,
        args,
        workdir,
        path_consumes_args,
    })
}

pub fn launch_with_extra(
    item: &LaunchItem,
    extra_args: Vec<String>,
    vars: &std::collections::HashMap<String, String>,
) -> Result<(), String> {
    launch(&resolved_item(item, &extra_args, vars)?.0)
}

/// `item` with its templates rendered and `extra_args` placed by `resolve_launch`.
pub(crate) fn resolved_item(
    item: &LaunchItem,
    extra_args: &[String],
    vars: &std::collections::HashMap<String, String>,
) -> Result<(LaunchItem, bool), String> {
    let prepared = PreparedLaunch::from_resolved(item, resolve_launch(item, extra_args, vars)?);
    Ok((prepared.item, prepared.path_consumes_args))
}

pub(crate) enum HistoryRecord<'a> {
    Base(&'a str),
    Args {
        key: &'a str,
        args: &'a [String],
        launch: Option<crate::history::HistoryLaunch>,
    },
}

pub(crate) struct PreparedLaunch {
    pub item: LaunchItem,
    path_consumes_args: bool,
}

impl PreparedLaunch {
    pub(crate) fn new(
        item: &LaunchItem,
        extra: &[String],
        vars: &std::collections::HashMap<String, String>,
    ) -> Result<Self, String> {
        Ok(Self::from_resolved(
            item,
            resolve_launch(item, extra, vars)?,
        ))
    }

    pub(crate) fn dispatch_and_record(
        item: &LaunchItem,
        extra: &[String],
        vars: &std::collections::HashMap<String, String>,
        dispatch: impl FnOnce(&LaunchItem) -> Result<(), String>,
        record: impl FnOnce(HistoryRecord<'_>),
    ) -> Result<(), String> {
        let prepared = Self::new(item, extra, vars)?;
        dispatch(&prepared.item)?;
        record(prepared.history(item, extra));
        Ok(())
    }

    fn from_resolved(item: &LaunchItem, resolved: ResolvedLaunch) -> Self {
        let mut item = item.clone();
        item.path = resolved.path;
        item.args = resolved.args;
        item.workdir = resolved.workdir;
        Self {
            item,
            path_consumes_args: resolved.path_consumes_args,
        }
    }

    pub(crate) fn history<'a>(
        &'a self,
        original: &'a LaunchItem,
        extra: &'a [String],
    ) -> HistoryRecord<'a> {
        let key = original.history_lookup_key();
        if extra.is_empty() || original.history_key.is_some() {
            return HistoryRecord::Base(key);
        }
        // Path templates need their original input for replay; other items save the final args.
        if self.path_consumes_args {
            HistoryRecord::Args {
                key,
                args: extra,
                launch: Some(crate::history::HistoryLaunch {
                    args: self.item.args.clone(),
                    workdir: self.item.workdir.clone(),
                }),
            }
        } else {
            HistoryRecord::Args {
                key,
                args: &self.item.args,
                launch: None,
            }
        }
    }
}

/// The process-level effect of launching an item, before anything is executed.
pub(crate) enum LaunchPlan {
    /// Spawn this command (program, arguments and working directory are final).
    Spawn(std::process::Command),
    /// Hand the file to its OS association.
    #[cfg(any(target_os = "windows", target_os = "macos"))]
    OpenAssociated(String),
}

pub fn launch(item: &LaunchItem) -> Result<(), String> {
    #[cfg(any(target_os = "windows", target_os = "macos"))]
    let mut cmd = match launch_plan(item) {
        LaunchPlan::OpenAssociated(path) => {
            return tauri_plugin_opener::open_path(&path, None::<&str>).map_err(|e| e.to_string());
        }
        LaunchPlan::Spawn(cmd) => cmd,
    };
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    let LaunchPlan::Spawn(mut cmd) = launch_plan(item);

    let delegated_to_open = cmd.get_program() == "open";
    let child = cmd.spawn().map_err(|e| e.to_string())?;
    // `open` 経由の起動は、spawn した pid が `open` 自体（すぐ終了する）でアプリ本体ではない
    // ため記録しない — 記録すると macOS の activate_after_launch が決して現れない pid を
    // 待ち続けてしまう。`open` はそれ自体がアプリを前面化するので、後段の特定は不要。
    if !delegated_to_open {
        record_launched_pid(&item.name, child.id());
    }
    Ok(())
}

/// `launch` が実行する内容（実行ファイル・引数・作業ディレクトリ）を組み立てる。
/// 実際のプロセス起動はしないので、テストで最終的な Command を検査できる。
pub(crate) fn launch_plan(item: &LaunchItem) -> LaunchPlan {
    let path = crate::utils::expand_path(&item.path);
    // Windows: 内部正規化（/ 統一）を OS ネイティブ形式（\）に戻す
    #[cfg(target_os = "windows")]
    let path = path.replace('/', "\\");
    let expanded_args: Vec<String> = item
        .args
        .iter()
        .map(|a| crate::utils::expand_path(a))
        .collect();

    // 共通処理: ユーザー引数と作業ディレクトリを cmd に追加するクロージャ
    let add_common = |c: &mut std::process::Command| {
        if !expanded_args.is_empty() {
            c.args(&expanded_args);
        }
        if let Some(workdir) = &item.workdir {
            c.current_dir(crate::utils::expand_path(workdir));
        }
    };

    let mut cmd = crate::child_process::command(&path);
    add_common(&mut cmd);

    // Windows の .lnk / .cmd / .bat ファイルは cmd /c で起動
    #[cfg(target_os = "windows")]
    let cmd = {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x08000000;
        const CREATE_NEW_CONSOLE: u32 = 0x00000010;
        let p = path.to_lowercase();
        if p.ends_with(".lnk") {
            // .lnk は start 経由: cmd 自体は非表示でよい
            let mut c = std::process::Command::new("cmd");
            c.args(["/c", "start", "", &path]);
            c.creation_flags(CREATE_NO_WINDOW);
            add_common(&mut c);
            c
        } else if p.ends_with(".cmd") || p.ends_with(".bat") {
            // .cmd/.bat は新しいコンソールウィンドウで起動
            let mut c = std::process::Command::new("cmd");
            c.args(["/c", &path]);
            c.creation_flags(CREATE_NEW_CONSOLE);
            add_common(&mut c);
            c
        } else if p.ends_with(".ps1") {
            // .ps1 は新しいコンソールウィンドウで powershell 起動
            let mut c = std::process::Command::new("powershell");
            c.args(["-NoProfile", "-ExecutionPolicy", "ByPass", "-File", &path]);
            c.creation_flags(CREATE_NEW_CONSOLE);
            add_common(&mut c);
            c
        } else {
            // 拡張子なしのコマンド（scoop, npm, git など）は PATHEXT で解決
            match resolve_windows_cmd(&path) {
                ResolvedCmd::Cmd(resolved) | ResolvedCmd::Bat(resolved) => {
                    let mut c = std::process::Command::new("cmd");
                    c.args(["/c", &resolved]);
                    c.creation_flags(CREATE_NEW_CONSOLE);
                    add_common(&mut c);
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
                    c.creation_flags(CREATE_NEW_CONSOLE);
                    add_common(&mut c);
                    c
                }
                ResolvedCmd::Exe(resolved) => {
                    // PATH 上の実行ファイル (wtp → ...\wtp.exe)。open_path に渡すと
                    // 素のコマンド名が相対ファイルパス扱いになり os error 2 になる。
                    let mut c = std::process::Command::new(resolved);
                    add_common(&mut c);
                    c
                }
                ResolvedCmd::Other => {
                    // .exe 以外の非スクリプトファイル (.xlsx, .pdf, .py 等) かつ
                    // args/workdir 指定なし → OS 関連付けで開く
                    if expanded_args.is_empty() && item.workdir.is_none() {
                        return LaunchPlan::OpenAssociated(path);
                    }
                    cmd
                }
            }
        }
    };

    // macOS: System アイテム (.app バンドル等) と Path アイテム (ファイル/ディレクトリ) は
    // `open` コマンド経由で起動する。
    // 実行bit なし かつ args/workdir なしのファイル (.xlsx, .pdf 等) も OS 関連付けで開く。
    #[cfg(target_os = "macos")]
    let mut cmd = {
        let use_open = matches!(item.source, ItemSource::System | ItemSource::Path)
            || path.to_lowercase().ends_with(".app");
        if use_open {
            // `open` は `--args` セパレータが必要なので add_common は使えない
            let mut c = std::process::Command::new("open");
            c.arg(&path);
            if !expanded_args.is_empty() {
                c.arg("--args");
                c.args(&expanded_args);
            }
            if let Some(workdir) = &item.workdir {
                c.current_dir(crate::utils::expand_path(workdir));
            }
            c
        } else {
            // 実行bit なし かつ args/workdir なし → OS 関連付けで開く
            use std::os::unix::fs::PermissionsExt;
            let is_executable = std::fs::metadata(&path)
                .map(|m| m.permissions().mode() & 0o111 != 0)
                .unwrap_or(true);
            if !is_executable && expanded_args.is_empty() && item.workdir.is_none() {
                return LaunchPlan::OpenAssociated(path);
            }
            cmd
        }
    };

    // macOS: GUI プロセスの最小限の PATH では Homebrew/mise/asdf 等でインストールされた
    // コマンド名（`path`/`args` にバインで書いたもの）を解決できないため、ユーザーの
    // ログインシェルが実際に持つ PATH を明示的に上書きする（utils::macos_login_shell_path
    // のドキュメント参照）。解決できなければ継承済みの PATH のまま（フェイルソフト）。
    #[cfg(target_os = "macos")]
    if let Some(resolved) = crate::utils::macos_login_shell_path() {
        cmd.env("PATH", resolved);
    }

    LaunchPlan::Spawn(cmd)
}

#[cfg(target_os = "windows")]
pub(crate) enum ResolvedCmd {
    Cmd(String),
    Bat(String),
    Ps1(String),
    /// PATH 上で見つかった .exe / .com など（スクリプト以外）
    Exe(String),
    Other,
}

/// `App Paths` レジストリ値の正規化（前後空白と囲みの二重引用符を除去、空なら None）
#[cfg(target_os = "windows")]
fn normalize_app_path_value(raw: &str) -> Option<String> {
    let t = raw.trim().trim_matches('"').trim();
    if t.is_empty() {
        None
    } else {
        Some(t.to_string())
    }
}

/// `App Paths\<stem>.exe` の (Default) を HKCU → HKLM の順で引き、実在する exe のパスを返す
#[cfg(target_os = "windows")]
fn lookup_app_paths(stem: &str) -> Option<String> {
    use windows::core::PCWSTR;
    use windows::Win32::System::Registry::{
        RegGetValueW, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, RRF_RT_REG_EXPAND_SZ, RRF_RT_REG_SZ,
    };

    let subkey: Vec<u16> =
        format!("Software\\Microsoft\\Windows\\CurrentVersion\\App Paths\\{stem}.exe\0")
            .encode_utf16()
            .collect();
    for root in [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE] {
        let mut size: u32 = 0;
        let flags = RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ;
        // (Default) 値: valuename に NULL を渡す
        let first = unsafe {
            RegGetValueW(
                root,
                PCWSTR(subkey.as_ptr()),
                PCWSTR::null(),
                flags,
                None,
                None,
                Some(&mut size),
            )
        };
        if first.is_err() || size < 2 {
            continue;
        }
        let mut buf: Vec<u16> = vec![0; (size as usize).div_ceil(2) + 1];
        let mut size2 = (buf.len() * 2) as u32;
        let second = unsafe {
            RegGetValueW(
                root,
                PCWSTR(subkey.as_ptr()),
                PCWSTR::null(),
                flags,
                None,
                Some(buf.as_mut_ptr() as *mut _),
                Some(&mut size2),
            )
        };
        if second.is_err() {
            continue;
        }
        let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        let raw = String::from_utf16_lossy(&buf[..len]);
        if let Some(p) = normalize_app_path_value(&raw).filter(|p| Path::new(p).is_file()) {
            return Some(p);
        }
    }
    None
}

/// 拡張子なしのコマンド名を PATHEXT で解決する。PATH で見つからなければ
/// `App Paths` レジストリ（Brave / Chrome / VS Code など）を引く。
#[cfg(target_os = "windows")]
pub(crate) fn resolve_windows_cmd(name: &str) -> ResolvedCmd {
    if name.contains('/') || name.contains('\\') {
        return ResolvedCmd::Other;
    }
    let p = Path::new(name);
    let path_var = std::env::var("PATH").unwrap_or_default();
    // `brave.exe` のように .exe 付きの場合は PATH 上の同名ファイルを優先し、無ければ stem で引く
    let stem = match p.extension() {
        None => name,
        Some(ext) if ext.eq_ignore_ascii_case("exe") => {
            if std::env::split_paths(&path_var).any(|dir| dir.join(name).is_file()) {
                return ResolvedCmd::Other;
            }
            p.file_stem().and_then(|s| s.to_str()).unwrap_or(name)
        }
        Some(_) => return ResolvedCmd::Other,
    };
    if p.extension().is_none() {
        let pathext =
            std::env::var("PATHEXT").unwrap_or_else(|_| ".EXE;.CMD;.BAT;.PS1".to_string());
        for dir in std::env::split_paths(&path_var) {
            for ext in pathext.split(';') {
                let full = dir.join(format!("{}{}", name, ext));
                if full.exists() {
                    let resolved = full.to_string_lossy().to_string();
                    let ext_lower = ext.to_lowercase();
                    return if ext_lower == ".cmd" {
                        ResolvedCmd::Cmd(resolved)
                    } else if ext_lower == ".bat" {
                        ResolvedCmd::Bat(resolved)
                    } else if ext_lower == ".ps1" {
                        ResolvedCmd::Ps1(resolved)
                    } else {
                        ResolvedCmd::Exe(resolved)
                    };
                }
            }
        }
    }
    match lookup_app_paths(stem) {
        Some(p) => ResolvedCmd::Exe(p),
        None => ResolvedCmd::Other,
    }
}

/// [[overrides]] を name (stem, 大文字小文字無視) AND/OR ext (拡張子) でマッチして上書きする。
/// 両方指定時は AND（name かつ ext が一致）、片方のみ指定時はその条件のみ評価。
/// 複数マッチした場合は後ろのものが勝つ（`config.local.toml` の定義が `config.toml` を上書きする）。
pub fn apply_overrides(item: &mut LaunchItem, overrides: &[AppOverride]) {
    let item_name_lower = item.name.to_lowercase();
    let item_ext = std::path::Path::new(&item.path)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();
    let Some(ov) = overrides.iter().rfind(|o| {
        let name_ok = o.name.is_empty() || o.name.to_lowercase() == item_name_lower;
        let ext_ok = o
            .ext
            .as_deref()
            .is_none_or(|e| e.to_lowercase() == item_ext);
        (name_ok && ext_ok) && (!o.name.is_empty() || o.ext.is_some())
    }) else {
        return;
    };
    // マッチした元ファイルパスを常に source_file に保存（{{ file_* }} テンプレートで参照可能）
    item.source_file = Some(item.path.clone());
    // path が指定されていれば実行ファイルを差し替え
    if let Some(ref v) = ov.path {
        item.path = v.clone();
        if let Some(input) = &mut item.history_input {
            input.literal_path = false;
        }
    }
    if let Some(ref v) = ov.completion {
        item.completion = v.clone();
    }
    if !ov.completion_list.is_empty() {
        item.completion_list = ov.completion_list.clone();
    }
    if ov.completion_command.is_some() {
        item.completion_command = ov.completion_command.clone();
    }
    if let Some(ref v) = ov.args {
        item.args = v.clone();
        if let Some(input) = &mut item.history_input {
            input.render_args = true;
        }
    }
    if ov.workdir.is_some() {
        item.workdir = ov.workdir.clone();
        if let Some(input) = &mut item.history_input {
            input.render_workdir = true;
        }
    }
}

pub fn collect_items(config: &Config) -> Vec<LaunchItem> {
    let mut items = vec![];

    // config [[apps]] から追加
    for app in &config.apps {
        items.push(launch_item_from_entry(app));
    }

    // [[scan_dirs]] をスキャン
    for scan_dir in &config.scan_dirs {
        items.extend(scan_directory(scan_dir));
    }

    // OS 標準アプリ
    items.extend(collect_system_apps());

    // 履歴にある URL / Path アイテムを復元
    items.extend(history_items(config));

    for item in &mut items {
        apply_overrides(item, &config.overrides);
    }

    items
}

/// Recognize protocol handlers while preserving drive paths and Windows shell folders.
pub fn is_url(s: &str) -> bool {
    let Some((scheme, _)) = s.split_once(':') else {
        return false;
    };
    scheme.len() >= 2
        && scheme.as_bytes()[0].is_ascii_alphabetic()
        && scheme
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'+' | b'.' | b'-'))
        && !scheme.eq_ignore_ascii_case("shell")
        && !s.chars().any(char::is_whitespace)
}

fn is_path(s: &str) -> bool {
    s == "~"
        || s.starts_with("~/")
        || s.starts_with("~\\")
        || s.starts_with('/')
        || s.starts_with("\\\\")  // UNC path: \\server\share
        || (s.len() >= 3 && s.chars().next().is_some_and(|c| c.is_ascii_alphabetic()) && s[1..].starts_with(":/"))
        || (s.len() >= 3 && s.chars().next().is_some_and(|c| c.is_ascii_alphabetic()) && s[1..].starts_with(":\\"))
        || (s.starts_with('%') && s[1..].find('%').is_some_and(|end| end > 0))
        || (s.starts_with("${")
            && s.len() > 3
            && (s.as_bytes()[2].is_ascii_alphabetic() || s.as_bytes()[2] == b'_')
            && s[2..].find('}').is_some_and(|end| end > 0))
        || (s.starts_with('$')
            && s.len() > 1
            && (s.as_bytes()[1].is_ascii_alphabetic() || s.as_bytes()[1] == b'_'))
        || is_shell_prefix(s)
}

/// Windows の `shell:` 特殊フォルダ指定かどうか。
///
/// バイト単位で比較する。`s[..6]` だと 6 バイト目がマルチバイト文字の途中
/// (例: "ab日本語") のときに panic するため。
pub fn is_shell_prefix(s: &str) -> bool {
    s.len() > 6 && s.as_bytes()[..6].eq_ignore_ascii_case(b"shell:")
}

fn history_items(config: &Config) -> Vec<LaunchItem> {
    history_items_from(config, &crate::history::load())
}

fn history_items_from(config: &Config, history: &crate::history::History) -> Vec<LaunchItem> {
    history
        .entries
        .iter()
        .filter_map(|entry| {
            if let Some(args_vec) = &entry.args {
                // args エントリ → History アイテムとして復元
                // Vec<String> をそのまま使うことで引数のスペースを lossless に保持
                let args_display = args_vec.join(" ");
                // まず name で逆引き（Config アイテムは name をキーに記録）、
                // 次に path で検索（旧形式との互換性）
                let app_entry = config
                    .apps
                    .iter()
                    .find(|a| a.name == entry.key)
                    .or_else(|| config.apps.iter().find(|a| a.path == entry.key));
                let (app_name, launch_path) = if let Some(app) = app_entry {
                    (app.name.clone(), app.path.clone())
                } else {
                    let name = std::path::Path::new(&entry.key)
                        .file_stem()
                        .and_then(|n| n.to_str())
                        .unwrap_or(&entry.key)
                        .to_string();
                    (name, entry.key.clone())
                };
                let history_key = format!("{}\t{}", entry.key, args_display);
                Some(LaunchItem {
                    name: format!("{} › {}", app_name, args_display),
                    path: launch_path,
                    args: entry
                        .launch
                        .as_ref()
                        .map_or_else(|| args_vec.clone(), |l| l.args.clone()),
                    workdir: entry.launch.as_ref().and_then(|l| l.workdir.clone()),
                    source: ItemSource::History,
                    completion: CompletionType::None,
                    completion_list: vec![],
                    completion_command: None,
                    completion_search_mode: None,
                    history_key: Some(history_key),
                    history_input: Some(HistoryInput {
                        args: args_vec.clone(),
                        literal_path: app_entry.is_none(),
                        render_args: false,
                        render_workdir: false,
                    }),
                    source_file: None,
                })
            } else if is_url(&entry.key) && !crate::utils::has_template_syntax(&entry.key) {
                // テンプレート URL（{{ }} / {% %} を含む）は直接開けないのでスキップ
                Some(LaunchItem {
                    name: entry.key.clone(),
                    path: entry.key.clone(),
                    args: vec![],
                    workdir: None,
                    source: ItemSource::Url,
                    completion: CompletionType::None,
                    completion_list: vec![],
                    completion_command: None,
                    completion_search_mode: None,
                    history_key: None,
                    history_input: None,
                    source_file: None,
                })
            } else if is_path(&entry.key) {
                Some(LaunchItem {
                    name: entry.key.clone(),
                    path: entry.key.clone(),
                    args: vec![],
                    workdir: None,
                    source: ItemSource::Path,
                    completion: CompletionType::None,
                    completion_list: vec![],
                    completion_command: None,
                    completion_search_mode: None,
                    history_key: None,
                    history_input: None,
                    source_file: None,
                })
            } else {
                None
            }
        })
        .collect()
}

pub(crate) fn launch_item_from_entry(app: &AppEntry) -> LaunchItem {
    LaunchItem {
        name: app.name.clone(),
        path: app.path.clone(),
        args: app.args.clone(),
        workdir: app.workdir.clone(),
        source: ItemSource::Config,
        completion: app.completion.clone(),
        completion_list: app.completion_list.clone(),
        completion_command: app.completion_command.clone(),
        completion_search_mode: app.completion_search_mode.clone(),
        history_key: None,
        history_input: None,
        source_file: None,
    }
}

fn scan_directory(scan_dir: &ScanDir) -> Vec<LaunchItem> {
    let path = crate::utils::expand_path(&scan_dir.path);
    let path = Path::new(&path);
    if !path.exists() {
        return vec![];
    }

    let mut items = vec![];
    collect_files(path, scan_dir.recursive, &scan_dir.extensions, &mut items);
    items
}

fn collect_files(
    dir: &Path,
    recursive: bool,
    extensions: &Option<Vec<String>>,
    items: &mut Vec<LaunchItem>,
) {
    let entries = match std::fs::read_dir(dir) {
        Ok(e) => e,
        Err(_) => return,
    };

    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() && recursive {
            collect_files(&path, recursive, extensions, items);
        } else if path.is_file() {
            if let Some(exts) = extensions {
                let ext = path
                    .extension()
                    .and_then(|e| e.to_str())
                    .unwrap_or("")
                    .to_lowercase();
                if !exts.iter().any(|e| e.to_lowercase() == ext) {
                    continue;
                }
            }
            let name = path
                .file_stem()
                .and_then(|n| n.to_str())
                .unwrap_or("")
                .to_string();
            if name.is_empty() {
                continue;
            }
            items.push(LaunchItem {
                name,
                path: path.to_string_lossy().to_string(),
                args: vec![],
                workdir: None,
                source: ItemSource::ScanDir,
                completion: CompletionType::Path,
                completion_list: vec![],
                completion_command: None,
                completion_search_mode: None,
                history_key: None,
                history_input: None,
                source_file: None,
            });
        }
    }
}

#[cfg(target_os = "windows")]
fn collect_system_apps() -> Vec<LaunchItem> {
    let mut items = vec![];
    let dirs = [
        std::env::var("APPDATA")
            .ok()
            .map(|p| PathBuf::from(p).join("Microsoft/Windows/Start Menu/Programs")),
        Some(PathBuf::from(
            r"C:\ProgramData\Microsoft\Windows\Start Menu\Programs",
        )),
    ];
    for dir in dirs.into_iter().flatten() {
        collect_lnk_files(&dir, &mut items);
    }
    items
}

#[cfg(target_os = "windows")]
fn collect_lnk_files(dir: &Path, items: &mut Vec<LaunchItem>) {
    let entries = match std::fs::read_dir(dir) {
        Ok(e) => e,
        Err(_) => return,
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_lnk_files(&path, items);
        } else if path.extension().and_then(|e| e.to_str()) == Some("lnk") {
            let name = path
                .file_stem()
                .and_then(|n| n.to_str())
                .unwrap_or("")
                .to_string();
            if name.is_empty() {
                continue;
            }
            items.push(LaunchItem {
                name,
                path: path.to_string_lossy().to_string(),
                args: vec![],
                workdir: None,
                source: ItemSource::System,
                completion: CompletionType::Path,
                completion_list: vec![],
                completion_command: None,
                completion_search_mode: None,
                history_key: None,
                history_input: None,
                source_file: None,
            });
        }
    }
}

#[cfg(target_os = "macos")]
fn collect_system_apps() -> Vec<LaunchItem> {
    let mut items = vec![];
    // macOS 10.15+ ではシステムアプリが /System/Applications に移動した
    let dirs: Vec<PathBuf> = {
        let mut v = vec![
            PathBuf::from("/Applications"),
            PathBuf::from("/Applications/Utilities"),
            PathBuf::from("/System/Applications"),
            PathBuf::from("/System/Applications/Utilities"),
        ];
        // ~/Applications (ユーザーインストール)
        if let Some(home) = dirs_next::home_dir() {
            v.push(home.join("Applications"));
        }
        v
    };
    for dir in &dirs {
        collect_app_bundles(dir, &mut items);
    }
    items
}

#[cfg(target_os = "macos")]
fn collect_app_bundles(dir: &Path, items: &mut Vec<LaunchItem>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) == Some("app") {
            let name = path
                .file_stem()
                .and_then(|n| n.to_str())
                .unwrap_or("")
                .to_string();
            if !name.is_empty() {
                items.push(LaunchItem {
                    name,
                    path: path.to_string_lossy().to_string(),
                    args: vec![],
                    workdir: None,
                    source: ItemSource::System,
                    completion: CompletionType::None,
                    completion_list: vec![],
                    completion_command: None,
                    completion_search_mode: None,
                    history_key: None,
                    history_input: None,
                    source_file: None,
                });
            }
        }
    }
}

#[cfg(target_os = "linux")]
fn collect_system_apps() -> Vec<LaunchItem> {
    let xdg_dirs = vec![
        PathBuf::from("/usr/share/applications"),
        PathBuf::from("/usr/local/share/applications"),
        dirs_next::data_local_dir()
            .unwrap_or_default()
            .join("applications"),
    ];

    let mut items = vec![];
    for dir in xdg_dirs {
        if !dir.exists() {
            continue;
        }
        if let Ok(entries) = std::fs::read_dir(&dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.extension().and_then(|e| e.to_str()) != Some("desktop") {
                    continue;
                }
                if let Some(item) = parse_desktop_file(&path) {
                    items.push(item);
                }
            }
        }
    }
    items
}

#[cfg(target_os = "linux")]
fn parse_desktop_file(path: &Path) -> Option<LaunchItem> {
    use std::io::BufRead;

    let file = std::fs::File::open(path).ok()?;
    let reader = std::io::BufReader::new(file);
    let mut name = None;
    let mut exec = None;
    let mut no_display = false;

    for line in reader.lines().map_while(|l| l.ok()) {
        if line.starts_with("Name=") && name.is_none() {
            name = Some(line[5..].to_string());
        } else if line.starts_with("Exec=") && exec.is_none() {
            // %u %f %U %F などの field codes を除去
            let cmd = line[5..].to_string();
            let cmd = cmd
                .split_whitespace()
                .filter(|s| !s.starts_with('%'))
                .collect::<Vec<_>>()
                .join(" ");
            exec = Some(cmd);
        } else if line == "NoDisplay=true" {
            no_display = true;
        }
    }

    if no_display {
        return None;
    }

    Some(LaunchItem {
        name: name?,
        path: exec?,
        args: vec![],
        workdir: None,
        source: ItemSource::System,
        completion: CompletionType::Path,
        completion_list: vec![],
        completion_command: None,
        completion_search_mode: None,
        history_key: None,
        history_input: None,
        source_file: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    // --- is_url ---

    #[test]
    fn url_accepts_protocol_handlers() {
        for input in [
            "http://example.com",
            "https://example.com/path?q=1",
            "ms-excel:ofe|u|https://x",
            "ms-teams:",
            "mailto:a@b",
            "slack://open",
            "ftp://x",
            "MS-TEAMS:",
            "HTTPS://example.com",
            "a+b.c-d:x",
        ] {
            assert!(is_url(input), "expected URL: {input:?}");
        }
    }

    #[test]
    fn url_rejects_paths_and_search_terms() {
        for input in [
            r"C:\foo",
            "C:/foo",
            "C:relative",
            "shell:Downloads",
            "SHELL:x",
            "shell:",
            "example.com",
            "foo bar:baz",
            "todo: buy milk",
            "slack://open\n",
            "mailto:a\tb",
            "mailto:a\u{3000}b",
            "localhost",
            "~/Documents",
            "",
            "1abc:x",
            ":x",
            "a:x",
            "ab_cd:x",
            "éx:x",
        ] {
            assert!(!is_url(input), "unexpected URL: {input:?}");
        }
    }

    // --- is_path ---

    #[test]
    fn path_tilde_alone() {
        assert!(is_path("~"));
    }

    #[test]
    fn path_tilde_slash() {
        assert!(is_path("~/documents"));
    }

    #[test]
    fn path_tilde_backslash() {
        assert!(is_path("~\\AppData"));
    }

    #[test]
    fn path_unix_absolute() {
        assert!(is_path("/usr/bin/bash"));
    }

    #[test]
    fn path_windows_drive_forward_slash() {
        assert!(is_path("C:/Users"));
        assert!(is_path("D:/"));
    }

    #[test]
    fn path_windows_drive_backslash() {
        assert!(is_path("C:\\Users"));
    }

    #[test]
    fn path_rejects_plain_command() {
        assert!(!is_path("notepad"));
    }

    #[test]
    fn path_rejects_drive_without_separator() {
        assert!(!is_path("C:"));
    }

    #[test]
    fn path_rejects_relative() {
        assert!(!is_path("usr/bin/bash"));
    }

    #[test]
    fn path_unc() {
        assert!(is_path("\\\\server\\share"));
        assert!(is_path("\\\\server\\share\\folder"));
        // 正規化済み UNC（to_slash 後）は starts_with('/') で検出される
        assert!(is_path("//server/share"));
        assert!(is_path("//server/share/folder"));
    }

    #[test]
    fn path_env_var_percent_style() {
        assert!(is_path("%USERPROFILE%\\foo"));
        assert!(is_path("%APPDATA%/bar"));
        assert!(is_path("%USERPROFILE%"));
        assert!(!is_path("%NOTAVAR")); // 閉じる % なし
    }

    #[test]
    fn path_env_var_dollar_style() {
        assert!(is_path("$HOME/app"));
        assert!(is_path("$XDG_CONFIG_HOME/foo"));
        assert!(is_path("$_VAR/bar"));
        assert!(is_path("${HOME}/app"));
        assert!(is_path("${XDG_DATA_HOME}/foo"));
        assert!(!is_path("$")); // $ のみ
        assert!(!is_path("$1nvalid")); // 数字始まり
        assert!(!is_path("${")); // 閉じ括弧なし
        assert!(!is_path("${HOME")); // 閉じ括弧なし
    }

    #[test]
    fn path_shell_special_folder() {
        assert!(is_path("shell:startup"));
        assert!(is_path("shell:desktop"));
        assert!(is_path("shell:RecycleBinFolder"));
        assert!(is_path("SHELL:startup"));
        assert!(!is_path("shell")); // コロンなし
    }

    #[test]
    fn path_multibyte_name_does_not_panic() {
        // 6 バイト目がマルチバイト文字の途中で終わる名前 (config の [[apps]] name が
        // history キーとして渡ってくる) でも panic しないこと
        assert!(!is_path("ab日本語"));
        assert!(!is_path("AB検索 (2026)"));
        assert!(!is_path("shellあいうえお"));
        assert!(!is_path("あいうえお"));
        // 境界ちょうどのケース
        assert!(!is_path("日本"));
        assert!(!is_path("日本語"));
    }

    #[test]
    fn shell_prefix_helper() {
        assert!(is_shell_prefix("shell:startup"));
        assert!(is_shell_prefix("SHELL:startup"));
        assert!(!is_shell_prefix("shell:")); // プレフィックスのみ
        assert!(!is_shell_prefix("shell"));
        // マルチバイト文字で panic しないこと
        assert!(!is_shell_prefix("ab日本語"));
        assert!(!is_shell_prefix("shellあいうえお"));
    }

    // --- render_template ---

    #[test]
    fn template_args_substitution() {
        let ctx = build_template_context(&["hello world".to_string()], &Default::default(), None);
        assert_eq!(render_template("{{ args }}", &ctx).unwrap(), "hello world");
    }

    #[test]
    fn template_args_urlencode() {
        let ctx = build_template_context(&["hello world".to_string()], &Default::default(), None);
        let result = render_template(r#"{{ args | replace(from=" ", to="%20") }}"#, &ctx).unwrap();
        assert_eq!(result, "hello%20world");
    }

    #[test]
    fn template_args_list() {
        let ctx = build_template_context(
            &["foo".to_string(), "bar".to_string()],
            &Default::default(),
            None,
        );
        assert_eq!(
            render_template("{{ args_list | join(sep=',') }}", &ctx).unwrap(),
            "foo,bar"
        );
    }

    #[test]
    fn template_no_placeholder_unchanged() {
        let ctx = build_template_context(&["something".to_string()], &Default::default(), None);
        assert_eq!(
            render_template("https://example.com", &ctx).unwrap(),
            "https://example.com"
        );
    }

    #[test]
    fn template_url_search() {
        let ctx = build_template_context(
            &["rust borrow checker".to_string()],
            &Default::default(),
            None,
        );
        let result = render_template(
            r#"https://www.google.com/search?q={{ args | replace(from=" ", to="%20") }}"#,
            &ctx,
        )
        .unwrap();
        assert_eq!(
            result,
            "https://www.google.com/search?q=rust%20borrow%20checker"
        );
    }

    #[test]
    fn template_env_var() {
        std::env::set_var("SHUN_TEST_VAR", "hello");
        let ctx = build_template_context(&[], &Default::default(), None);
        let result = render_template("{{ env.SHUN_TEST_VAR }}/world", &ctx).unwrap();
        assert_eq!(result, "hello/world");
    }

    #[test]
    fn template_vars_substitution() {
        let mut vars = std::collections::HashMap::new();
        vars.insert("src_dir".to_string(), "/home/user/src".to_string());
        let ctx = build_template_context(&["myproject".to_string()], &vars, None);
        let result = render_template("{{ vars.src_dir }}/{{ args }}", &ctx).unwrap();
        assert_eq!(result, "/home/user/src/myproject");
    }

    #[test]
    fn template_vars_empty_by_default() {
        let ctx = build_template_context(&[], &Default::default(), None);
        let result =
            render_template("{{ vars.missing | default(value=\"fallback\") }}", &ctx).unwrap();
        assert_eq!(result, "fallback");
    }

    // --- args tilde expansion ---

    #[test]
    fn tilde_in_args_expands_to_home() {
        // regression: args = ["~/.memolist/todo.md"] must be tilde-expanded before spawning
        let home = dirs_next::home_dir().expect("home dir must exist");
        let expanded = crate::utils::expand_path("~/.memolist/todo.md");
        let expected = home
            .join(".memolist/todo.md")
            .to_string_lossy()
            .replace('\\', "/");
        assert_eq!(expanded.replace('\\', "/"), expected);
    }

    #[test]
    fn plain_args_unchanged() {
        // non-tilde args must pass through expand_path unmodified
        let expanded = crate::utils::expand_path("/absolute/path.md");
        assert_eq!(expanded, "/absolute/path.md");
    }

    #[test]
    fn vars_tilde_via_template_expands() {
        // [vars] memo_path = "~/.memolist/todo.md"
        // args = ["{{ vars.memo_path }}"]
        // → Tera renders to "~/.memolist/todo.md", then launch() expand_path expands ~
        let mut vars = std::collections::HashMap::new();
        vars.insert("memo_path".to_string(), "~/.memolist/todo.md".to_string());
        let ctx = build_template_context(&[], &vars, None);
        let rendered = render_template("{{ vars.memo_path }}", &ctx).unwrap();
        // rendered is still "~/.memolist/todo.md" — expand_path in launch() finishes the job
        assert_eq!(rendered, "~/.memolist/todo.md");
        let expanded = crate::utils::expand_path(&rendered);
        assert!(!expanded.starts_with('~'), "tilde not expanded: {expanded}");
    }

    #[test]
    fn vars_nested_template_not_rendered() {
        // [vars] memo_path = "{{ env.USERPROFILE }}/.memolist/todo.md"
        // Tera does NOT recursively render substituted values,
        // so {{ vars.memo_path }} outputs the literal "{{ env.USERPROFILE }}/..."
        // Users should use ~ or direct {{ env.USERPROFILE }} in args instead.
        let mut vars = std::collections::HashMap::new();
        vars.insert(
            "memo_path".to_string(),
            "{{ env.USERPROFILE }}/.memolist/todo.md".to_string(),
        );
        let ctx = build_template_context(&[], &vars, None);
        let rendered = render_template("{{ vars.memo_path }}", &ctx).unwrap();
        // the inner {{ }} is NOT re-rendered
        assert!(
            rendered.contains("{{ env.USERPROFILE }}"),
            "unexpected double-render: {rendered}"
        );
    }

    // --- file template variables ---

    #[test]
    fn template_file_variables() {
        let ctx = build_template_context(
            &[],
            &Default::default(),
            Some("/home/user/docs/report.xlsx"),
        );
        assert_eq!(
            render_template("{{ file_path }}", &ctx).unwrap(),
            "/home/user/docs/report.xlsx"
        );
        assert_eq!(
            render_template("{{ file_name }}", &ctx).unwrap(),
            "report.xlsx"
        );
        assert_eq!(render_template("{{ file_stem }}", &ctx).unwrap(), "report");
        assert_eq!(render_template("{{ file_ext }}", &ctx).unwrap(), "xlsx");
        assert_eq!(
            render_template("{{ file_dir }}", &ctx).unwrap(),
            "/home/user/docs"
        );
    }

    #[test]
    fn template_file_variables_absent_when_no_source_file() {
        let ctx = build_template_context(&[], &Default::default(), None);
        let result = render_template("{{ file_path | default(value=\"none\") }}", &ctx).unwrap();
        assert_eq!(result, "none");
    }

    // --- override matching & source_file ---

    fn base_config() -> Config {
        Config {
            apps: vec![],
            scan_dirs: vec![],
            overrides: vec![],
            ..Default::default()
        }
    }

    fn app_entry(name: &str, path: &str) -> crate::config::AppEntry {
        crate::config::AppEntry {
            name: name.to_string(),
            path: path.to_string(),
            args: vec![],
            workdir: None,
            completion: Default::default(),
            completion_list: vec![],
            completion_command: None,
            completion_search_mode: None,
            hotkey: None,
            hotkey_mode: Default::default(),
            window_app: None,
            window_title: None,
            window_title_exclude: None,
        }
    }

    fn make_override(
        name: &str,
        ext: Option<&str>,
        path: Option<&str>,
        args: Option<Vec<&str>>,
        workdir: Option<&str>,
    ) -> crate::config::AppOverride {
        crate::config::AppOverride {
            name: name.to_string(),
            ext: ext.map(|s| s.to_string()),
            path: path.map(|s| s.to_string()),
            args: args.map(|v| v.iter().map(|s| s.to_string()).collect()),
            workdir: workdir.map(|s| s.to_string()),
            completion: None,
            completion_list: vec![],
            completion_command: None,
        }
    }

    fn item_from(name: &str, path: &str) -> LaunchItem {
        launch_item_from_entry(&app_entry(name, path))
    }

    #[test]
    fn apply_overrides_replaces_fields_and_keeps_source_file() {
        let mut item = item_from("Brave", "brave");
        let mut ov = make_override(
            "brave",
            None,
            Some("C:/b/brave.exe"),
            Some(vec!["--x"]),
            Some("C:/w"),
        );
        ov.completion_list = vec!["a".into()];
        apply_overrides(&mut item, &[ov]);
        assert_eq!(item.path, "C:/b/brave.exe");
        assert_eq!(item.args, vec!["--x"]);
        assert_eq!(item.workdir.as_deref(), Some("C:/w"));
        assert_eq!(item.completion_list, vec!["a"]);
        assert_eq!(item.source_file.as_deref(), Some("brave"));
    }

    #[test]
    fn apply_overrides_later_entry_wins() {
        let mut item = item_from("brave", "brave");
        let ovs = [
            make_override("brave", None, Some("first.exe"), Some(vec!["1"]), None),
            make_override("brave", None, Some("second.exe"), None, None),
        ];
        apply_overrides(&mut item, &ovs);
        assert_eq!(item.path, "second.exe");
        // マッチした 1 件のみ適用（項目ごとの合成はしない）
        assert!(item.args.is_empty());
    }

    #[test]
    fn apply_overrides_no_match_leaves_item_untouched() {
        let mut item = item_from("brave", "brave");
        apply_overrides(
            &mut item,
            &[make_override("other", None, Some("x"), None, None)],
        );
        assert_eq!(item.path, "brave");
        assert!(item.source_file.is_none());
        // name も ext も空の override はマッチしない
        apply_overrides(&mut item, &[make_override("", None, Some("x"), None, None)]);
        assert_eq!(item.path, "brave");
    }

    #[test]
    fn apply_overrides_name_is_case_insensitive_and_unset_fields_kept() {
        let mut item = item_from("Brave", "brave");
        item.args = vec!["keep".into()];
        apply_overrides(
            &mut item,
            &[make_override("BRAVE", None, Some("b.exe"), None, None)],
        );
        assert_eq!(item.path, "b.exe");
        assert_eq!(item.args, vec!["keep"]);
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn normalize_app_path_value_strips_quotes_and_empty() {
        assert_eq!(
            normalize_app_path_value("  \"C:\\a b\\x.exe\" ").as_deref(),
            Some("C:\\a b\\x.exe")
        );
        assert_eq!(normalize_app_path_value("  \"\" "), None);
        assert_eq!(normalize_app_path_value(""), None);
    }

    #[test]
    fn override_name_only_matches_by_name() {
        let mut cfg = base_config();
        cfg.apps
            .push(app_entry("scoop", "C:/scoop/shims/scoop.cmd"));
        cfg.overrides
            .push(make_override("scoop", None, Some("pwsh.exe"), None, None));
        let items = collect_items(&cfg);
        let item = items.iter().find(|i| i.name == "scoop").unwrap();
        assert_eq!(item.path, "pwsh.exe");
        assert!(item.source_file.is_some());
    }

    #[test]
    fn override_ext_only_matches_by_extension() {
        let mut cfg = base_config();
        cfg.apps.push(app_entry("report", "C:/docs/report.xlsx"));
        cfg.overrides.push(make_override(
            "",
            Some("xlsx"),
            Some("scalc.exe"),
            None,
            None,
        ));
        let items = collect_items(&cfg);
        let item = items.iter().find(|i| i.name == "report").unwrap();
        assert_eq!(item.path, "scalc.exe");
        assert_eq!(item.source_file.as_deref(), Some("C:/docs/report.xlsx"));
    }

    #[test]
    fn override_name_and_ext_requires_both() {
        let mut cfg = base_config();
        // name は一致するが ext は違う → マッチしないはず
        cfg.apps.push(app_entry("report", "C:/docs/report.pdf"));
        cfg.overrides.push(make_override(
            "report",
            Some("xlsx"),
            Some("scalc.exe"),
            None,
            None,
        ));
        let items = collect_items(&cfg);
        let item = items.iter().find(|i| i.name == "report").unwrap();
        // override が適用されていないこと
        assert_eq!(item.path, "C:/docs/report.pdf");
        assert!(item.source_file.is_none());
    }

    #[test]
    fn override_name_and_ext_matches_when_both_satisfy() {
        let mut cfg = base_config();
        cfg.apps.push(app_entry("report", "C:/docs/report.xlsx"));
        cfg.overrides.push(make_override(
            "report",
            Some("xlsx"),
            Some("scalc.exe"),
            None,
            None,
        ));
        let items = collect_items(&cfg);
        let item = items.iter().find(|i| i.name == "report").unwrap();
        assert_eq!(item.path, "scalc.exe");
        assert_eq!(item.source_file.as_deref(), Some("C:/docs/report.xlsx"));
    }

    #[test]
    fn override_without_path_sets_source_file_for_args_workdir() {
        // path なし override でも source_file が保存されること
        let mut cfg = base_config();
        cfg.apps.push(app_entry("note", "C:/docs/note.md"));
        cfg.overrides.push(make_override(
            "",
            Some("md"),
            None, // path なし
            Some(vec!["--readonly", "{{ file_path }}"]),
            Some("{{ file_dir }}"),
        ));
        let items = collect_items(&cfg);
        let item = items.iter().find(|i| i.name == "note").unwrap();
        // 実行ファイルは変わらない
        assert_eq!(item.path, "C:/docs/note.md");
        // source_file は保存されている
        assert_eq!(item.source_file.as_deref(), Some("C:/docs/note.md"));
        // args / workdir にテンプレートが設定されている
        assert_eq!(item.args, vec!["--readonly", "{{ file_path }}"]);
        assert_eq!(item.workdir.as_deref(), Some("{{ file_dir }}"));
        // テンプレートが正しく展開されること
        let ctx = build_template_context(&[], &Default::default(), item.source_file.as_deref());
        assert_eq!(
            render_template("{{ file_path }}", &ctx).unwrap(),
            "C:/docs/note.md"
        );
        assert_eq!(render_template("{{ file_dir }}", &ctx).unwrap(), "C:/docs");
    }

    // --- launch resolution and actual process arguments ---

    const TOOL_DIR: &str = if cfg!(windows) {
        "C:/shun-test"
    } else {
        "/shun-test"
    };

    fn launch_fixture(path: &str, args: &[&str], workdir: Option<&str>) -> LaunchItem {
        LaunchItem {
            name: "test".to_string(),
            path: path.to_string(),
            args: args.iter().map(|a| a.to_string()).collect(),
            workdir: workdir.map(String::from),
            source: ItemSource::Config,
            completion: CompletionType::None,
            completion_list: vec![],
            completion_command: None,
            completion_search_mode: None,
            history_key: None,
            history_input: None,
            source_file: None,
        }
    }

    fn strings(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| s.to_string()).collect()
    }

    /// The program, arguments and working directory handed to process execution.
    fn spawned(
        item: &LaunchItem,
        extra: &[&str],
        vars: &std::collections::HashMap<String, String>,
    ) -> (String, Vec<String>, Option<String>) {
        let plan = launch_plan(&resolved_item(item, &strings(extra), vars).unwrap().0);
        #[cfg(any(target_os = "windows", target_os = "macos"))]
        let LaunchPlan::Spawn(cmd) = plan
        else {
            panic!("expected a spawned command");
        };
        #[cfg(not(any(target_os = "windows", target_os = "macos")))]
        let LaunchPlan::Spawn(cmd) = plan;
        let norm = |s: &std::ffi::OsStr| s.to_string_lossy().replace('\\', "/");
        (
            norm(cmd.get_program()),
            cmd.get_args().map(norm).collect(),
            cmd.get_current_dir().map(|d| norm(d.as_os_str())),
        )
    }

    fn tool() -> String {
        format!("{TOOL_DIR}/tool.exe")
    }

    #[test]
    fn extra_args_are_appended_as_separate_arguments_without_templates() {
        let item = launch_fixture(&tool(), &["--flag"], None);
        let (program, args, _) = spawned(&item, &["a b", "c"], &Default::default());
        assert_eq!(program, tool());
        assert_eq!(args, ["--flag", "a b", "c"]);
    }

    #[test]
    fn args_template_consumes_extra_args() {
        let item = launch_fixture(&tool(), &["--q={{ args }}"], None);
        let (_, args, _) = spawned(&item, &["x", "y"], &Default::default());
        assert_eq!(args, ["--q=x y"]);
    }

    #[test]
    fn control_block_and_indexing_consume_extra_args() {
        let item = launch_fixture(
            &tool(),
            &["{% if args %}--fixed{% endif %}", "{{ args_list[0] }}"],
            None,
        );
        let (_, args, _) = spawned(&item, &["x", "y"], &Default::default());
        assert_eq!(args, ["--fixed", "x"]);
        assert!(resolve_launch(&item, &[], &Default::default()).is_err());
    }

    #[test]
    fn path_template_consumes_extra_args_and_keeps_item_args() {
        let item = launch_fixture(&format!("{TOOL_DIR}/{{{{ args }}}}.exe"), &["--flag"], None);
        let (program, args, _) = spawned(&item, &["other"], &Default::default());
        assert_eq!(program, format!("{TOOL_DIR}/other.exe"));
        assert_eq!(args, ["--flag"]);
    }

    #[test]
    fn workdir_template_does_not_consume_extra_args() {
        let mut vars = std::collections::HashMap::new();
        vars.insert("dir".to_string(), "C:/base".to_string());
        let item = launch_fixture(&tool(), &["--flag"], Some("{{ vars.dir }}/w"));
        let (_, args, workdir) = spawned(&item, &["x"], &vars);
        assert_eq!(args, ["--flag", "x"]);
        assert_eq!(workdir.as_deref(), Some("C:/base/w"));
    }

    #[test]
    fn literal_args_words_do_not_consume_extra_args() {
        let mut vars = std::collections::HashMap::new();
        vars.insert("args".to_string(), "A".to_string());
        let item = launch_fixture(
            &tool(),
            &["args", "--args={{ vars.args }}", "{{ \"args\" }}"],
            None,
        );
        let (_, args, _) = spawned(&item, &["x"], &vars);
        assert_eq!(args, ["args", "--args=A", "args", "x"]);
    }

    #[test]
    fn file_variables_resolve_without_consuming_extra_args() {
        let mut item = launch_fixture(&tool(), &["{{ file_path }}"], Some("{{ file_dir }}"));
        item.source_file = Some("C:/docs/report.xlsx".to_string());
        let (_, args, workdir) = spawned(&item, &["x"], &Default::default());
        assert_eq!(args, ["C:/docs/report.xlsx", "x"]);
        assert_eq!(workdir.as_deref(), Some("C:/docs"));
    }

    #[test]
    fn invalid_launch_template_is_an_error() {
        let item = launch_fixture(&tool(), &["{{ args | unknown_filter }}"], None);
        let error = resolve_launch(&item, &strings(&["x"]), &Default::default()).unwrap_err();
        assert!(error.contains("test: args template"), "{error}");
    }

    #[test]
    fn foreign_template_stays_literal() {
        let literal = [
            "{{.Names}}",
            "--format={{.Names}}",
            "{{.Names}}\t{{.Image}}",
            "{{json .}}",
            r#"--format={{printf "%s" .Names}}"#,
            r#"{{printf "%s %s" .Names .Image}}"#,
            r#"{{printf "%q" .Names "quoted\"text"}}"#,
            r#"{{.Names | printf "%s"}}"#,
            "{{range .NetworkSettings.Networks}}{{.IPAddress}}{{end}}",
        ];
        let item = launch_fixture(&tool(), &literal, None);
        let args = resolve_launch(&item, &strings(&["x"]), &Default::default())
            .unwrap()
            .args;
        assert_eq!(
            args,
            [
                "{{.Names}}",
                "--format={{.Names}}",
                "{{.Names}}\t{{.Image}}",
                "{{json .}}",
                r#"--format={{printf "%s" .Names}}"#,
                r#"{{printf "%s %s" .Names .Image}}"#,
                r#"{{printf "%q" .Names "quoted\"text"}}"#,
                r#"{{.Names | printf "%s"}}"#,
                "{{range .NetworkSettings.Networks}}{{.IPAddress}}{{end}}",
                "x"
            ]
        );
    }

    #[test]
    fn discovered_paths_are_literal_unless_overridden() {
        let path = format!("{TOOL_DIR}/{{{{draft}}}}.exe");
        for source in [
            ItemSource::ScanDir,
            ItemSource::System,
            ItemSource::Path,
            ItemSource::Url,
        ] {
            let mut item = launch_fixture(&path, &[], None);
            item.source = source;
            assert_eq!(
                resolve_launch(&item, &[], &Default::default())
                    .unwrap()
                    .path,
                path
            );
            apply_overrides(
                &mut item,
                &[make_override(
                    "test",
                    None,
                    None,
                    Some(vec!["{{ file_name }}"]),
                    None,
                )],
            );
            let resolved = resolve_launch(&item, &[], &Default::default()).unwrap();
            assert_eq!(resolved.path, path);
            assert_eq!(resolved.args, ["{{draft}}.exe"]);
            apply_overrides(
                &mut item,
                &[make_override("test", None, Some("{{ args }}"), None, None)],
            );
            assert_eq!(
                resolve_launch(&item, &strings(&["replacement"]), &Default::default())
                    .unwrap()
                    .path,
                "replacement"
            );
        }
        let history = crate::history::History {
            entries: vec![crate::history::HistoryEntry {
                key: path.clone(),
                args: Some(strings(&["x"])),
                launch: None,
                count: 1,
                last_used: 1,
            }],
            ..Default::default()
        };
        let replay = history_items_from(&Config::default(), &history);
        assert_eq!(
            resolve_launch(&replay[0], &[], &Default::default())
                .unwrap()
                .path,
            path
        );
    }

    #[test]
    fn dated_launches_use_official_filters_and_replay_saved_arguments() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("config.toml"), r#"
[vars]
memo_path = "~/.memolist"
junk_path = "~/junk"
[[apps]]
name = "MemoNew"
path = "todoke"
completion = "none"
args = ['{{ vars.memo_path }}/{{ now() | date(format="%Y-%m-%d") }}-{{ args }}.md']
[[apps]]
name = "JunkNew"
path = "todoke"
args = ['{{ vars.junk_path }}/{{ now() | date(format="%Y") }}/{{ now() | date(format="%m") }}/{{ now() | date(format="%Y-%m-%d") }}-{{ now() | date(format="%H%M%S") }}.{{ args }}']
[[apps]]
name = "Clock"
path = "todoke"
args = ['{{ now() | date(format="%Y-%m-%d") }}']
completion_command = "docker ps --format '{{.Names}}'"
[[apps]]
name = "Google"
path = "https://www.google.com/search?q={{ args | urlencode }}"
[[apps]]
name = "Docker"
path = "docker"
args = ['--format={{.Names | printf "%s"}}']
"#).unwrap();
        let (config, warnings) = crate::config::load_config_from_dir(dir.path());
        assert!(warnings.is_empty(), "{warnings:?}");
        // The production engine always uses the official now() function. Only
        // this test substitutes its return value to exercise midnight reliably.
        let fixed_engine = |instant: &'static str| {
            let mut engine = Engine::new();
            engine.register_function("now", move |_: teravars::Kwargs, _: &teravars::State| {
                instant.to_string()
            });
            engine
        };
        let before = || fixed_engine("2026-12-09T23:59:59+00:00");
        let after = || fixed_engine("2026-12-10T00:00:00+00:00");
        let memo = launch_item_from_entry(&config.apps[0]);
        let junk = launch_item_from_entry(&config.apps[1]);
        let clock = launch_item_from_entry(&config.apps[2]);
        let extra = strings(&["hogehoge"]);
        let first = PreparedLaunch::from_resolved(
            &memo,
            resolve_launch_with_engine(&memo, &extra, &config.vars, before()).unwrap(),
        );
        assert_eq!(first.item.args, ["~/.memolist/2026-12-09-hogehoge.md"]);
        let mut executable_fixture = first.item.clone();
        executable_fixture.path = tool();
        let plan = launch_plan(&executable_fixture);
        #[cfg(any(target_os = "macos", windows))]
        let LaunchPlan::Spawn(cmd) = plan
        else {
            panic!("expected a process")
        };
        #[cfg(not(any(target_os = "macos", windows)))]
        let LaunchPlan::Spawn(cmd) = plan;
        assert_eq!(
            cmd.get_args().collect::<Vec<_>>(),
            [std::ffi::OsStr::new(&crate::utils::expand_path(
                &first.item.args[0]
            ))]
        );
        assert_eq!(
            resolve_launch_with_engine(&memo, &extra, &config.vars, after())
                .unwrap()
                .args,
            ["~/.memolist/2026-12-10-hogehoge.md"]
        );
        assert_eq!(
            resolve_launch_with_engine(&junk, &strings(&["txt"]), &config.vars, before())
                .unwrap()
                .args,
            ["~/junk/2026/12/2026-12-09-235959.txt"]
        );
        assert_eq!(
            resolve_launch_with_engine(&junk, &strings(&["txt"]), &config.vars, after())
                .unwrap()
                .args,
            ["~/junk/2026/12/2026-12-10-000000.txt"]
        );
        assert_eq!(clock.args, [r#"{{ now() | date(format="%Y-%m-%d") }}"#]);
        assert_eq!(
            resolve_launch_with_engine(&clock, &[], &config.vars, before())
                .unwrap()
                .args,
            ["2026-12-09"]
        );
        assert_eq!(
            resolve_launch_with_engine(&clock, &[], &config.vars, after())
                .unwrap()
                .args,
            ["2026-12-10"]
        );
        let live = resolve_launch(&clock, &[], &config.vars).unwrap();
        let date = &live.args[0];
        assert_eq!(date.len(), 10);
        assert!(date.bytes().enumerate().all(|(i, b)| if i == 4 || i == 7 {
            b == b'-'
        } else {
            b.is_ascii_digit()
        }));
        let google = launch_item_from_entry(&config.apps[3]);
        let query = strings(&["a b&c+#?=%/日本語"]);
        let resolved = resolve_launch(&google, &query, &config.vars).unwrap();
        assert_eq!(
            resolved.path,
            "https://www.google.com/search?q=a%20b%26c%2B%23%3F%3D%25/%E6%97%A5%E6%9C%AC%E8%AA%9E"
        );
        assert!(resolved.args.is_empty());
        assert!(resolved.path_consumes_args);
        let mut url_history = crate::history::History::default();
        PreparedLaunch::dispatch_and_record(
            &google,
            &query,
            &config.vars,
            |item| {
                assert_eq!(item.path, resolved.path);
                assert!(item.args.is_empty());
                Ok(())
            },
            |record| {
                let HistoryRecord::Args { key, args, launch } = record else {
                    panic!("expected URL history")
                };
                assert_eq!(args, query);
                url_history.entries.push(crate::history::HistoryEntry {
                    key: key.to_string(),
                    args: Some(args.to_vec()),
                    launch,
                    count: 1,
                    last_used: 1,
                });
            },
        )
        .unwrap();
        let replay = history_items_from(&config, &url_history);
        assert_eq!(
            resolve_launch(&replay[0], &[], &config.vars).unwrap().path,
            resolved.path
        );
        let docker = launch_item_from_entry(&config.apps[4]);
        assert_eq!(
            resolve_launch(&docker, &[], &config.vars).unwrap().args,
            [r#"--format={{.Names | printf "%s"}}"#]
        );
        assert_eq!(
            clock.completion_command.as_deref(),
            Some("docker ps --format '{{.Names}}'")
        );
        let HistoryRecord::Args { key, args, launch } = first.history(&memo, &extra) else {
            panic!("expected combined history entry");
        };
        assert_eq!(key, "MemoNew");
        assert_eq!(args, ["~/.memolist/2026-12-09-hogehoge.md"]);
        assert!(launch.is_none());
        let history = crate::history::History {
            entries: vec![crate::history::HistoryEntry {
                key: key.to_string(),
                args: Some(args.to_vec()),
                launch,
                count: 1,
                last_used: 1,
            }],
            ..Default::default()
        };
        let replay = history_items_from(&config, &history);
        assert_eq!(
            resolve_launch_with_engine(&replay[0], &[], &config.vars, after())
                .unwrap()
                .args,
            first.item.args
        );
        for invalid in [
            r#"{{ now() | date(format="%Y", locale="en") }}"#,
            r#"{{ now(timezone="Invalid/Zone") }}"#,
            "{{ vars.missing }}",
            r#"{{ now() | date(format="%Y-%m-%d") }}-{{ args"#,
            "{{ args | }}",
            "{{.Names}} {{ args | }}",
        ] {
            let item = launch_fixture(&tool(), &[invalid], None);
            let error = PreparedLaunch::dispatch_and_record(
                &item,
                &extra,
                &config.vars,
                |_| panic!("invalid template must not dispatch"),
                |_| panic!("invalid template must not write history"),
            )
            .unwrap_err();
            assert!(error.contains("test: args template"), "{error}");
        }
        let missing = launch_fixture(
            &dir.path().join("not-installed.exe").to_string_lossy(),
            &["{{ args }}"],
            None,
        );
        assert!(PreparedLaunch::dispatch_and_record(
            &missing,
            &extra,
            &config.vars,
            super::launch,
            |_| panic!("failed dispatch must not write history")
        )
        .is_err());
    }

    #[test]
    fn history_path_template_reuses_original_input() {
        for path in [
            "https://example.com/{{ args_list[0] }}".to_string(),
            format!("{TOOL_DIR}/{{% if args %}}tool{{% else %}}tool{{% endif %}}.exe"),
        ] {
            let mut app = app_entry("test", &path);
            app.args = strings(&["--flag", "{{ args }}"]);
            app.workdir = Some("{{ args }}".into());
            let item = launch_item_from_entry(&app);
            let mut config = Config {
                apps: vec![app],
                ..Default::default()
            };
            let extra = strings(&["{{os}}"]);
            let (prepared, path_consumes_args) =
                resolved_item(&item, &extra, &config.vars).unwrap();
            assert!(path_consumes_args);
            assert_eq!(prepared.args, ["--flag", "{{os}}"]);
            let history = crate::history::History {
                entries: vec![crate::history::HistoryEntry {
                    key: item.name.clone(),
                    args: Some(extra),
                    launch: Some(crate::history::HistoryLaunch {
                        args: prepared.args.clone(),
                        workdir: prepared.workdir.clone(),
                    }),
                    count: 1,
                    last_used: 1,
                }],
                ..Default::default()
            };
            let history = serde_json::from_str(&serde_json::to_string(&history).unwrap()).unwrap();
            let items = history_items_from(&config, &history);
            let (replayed, _) = resolved_item(&items[0], &[], &config.vars).unwrap();
            assert_eq!(replayed.path, prepared.path);
            assert_eq!(replayed.args, prepared.args);
            assert_eq!(replayed.workdir, prepared.workdir);
            if path.starts_with("https:") {
                assert_eq!(replayed.path, "https://example.com/{{os}}");
                config.apps[0].path = "https://example.org/{{ args_list[0] }}".into();
                let items = history_items_from(&config, &history);
                let (replayed, _) = resolved_item(&items[0], &[], &config.vars).unwrap();
                assert_eq!(replayed.path, "https://example.org/{{os}}");
                assert_eq!(replayed.args, prepared.args);
            } else {
                for (override_args, override_workdir) in
                    [(true, true), (true, false), (false, true)]
                {
                    let mut item = items[0].clone();
                    let ov = make_override(
                        "",
                        Some("exe"),
                        None,
                        override_args.then(|| vec!["{{ file_ext }}", "{{ args }}"]),
                        override_workdir.then_some("{{ file_dir }}"),
                    );
                    apply_overrides(&mut item, &[ov]);
                    // The item crosses the frontend boundary before launch.
                    let item =
                        serde_json::from_str(&serde_json::to_string(&item).unwrap()).unwrap();
                    let (replayed, _) = resolved_item(&item, &[], &config.vars).unwrap();
                    assert_eq!(replayed.path, prepared.path);
                    if override_args {
                        assert_eq!(replayed.args, ["exe", "{{os}}"]);
                    } else {
                        assert_eq!(replayed.args, prepared.args);
                    }
                    if override_workdir {
                        assert_eq!(replayed.workdir.as_deref(), Some(TOOL_DIR));
                    } else {
                        assert_eq!(replayed.workdir, prepared.workdir);
                    }
                }
            }
        }
    }

    #[test]
    fn url_path_template_uses_configured_args_without_extra_input() {
        let item = launch_fixture("https://example.com/{{ args }}", &["default"], None);
        let vars = Default::default();
        assert_eq!(
            resolve_launch(&item, &[], &vars).unwrap().path,
            "https://example.com/default"
        );
        assert_eq!(
            resolve_launch(&item, &strings(&["query"]), &vars)
                .unwrap()
                .path,
            "https://example.com/query"
        );
    }

    #[test]
    fn launch_forwards_extra_args_to_a_real_child_process() {
        let dir = tempfile::tempdir().unwrap();
        #[cfg(windows)]
        let script = {
            let script = dir.path().join("capture.ps1");
            std::fs::write(
                &script,
                r#"$dest = $args[0]
[IO.File]::WriteAllLines("$dest.tmp", [string[]](@((Get-Location).Path) + $args[1..($args.Length-1)]))
[IO.File]::Move("$dest.tmp", $dest)"#,
            )
            .unwrap();
            script
        };
        #[cfg(unix)]
        let script = {
            let script = dir.path().join("capture.sh");
            std::fs::write(
                &script,
                "dest=$1; shift; { pwd; printf '%s\\n' \"$@\"; } > \"$dest.tmp\"; mv \"$dest.tmp\" \"$dest\"",
            )
            .unwrap();
            script
        };

        for (i, (template, expected)) in [
            ("{{ vars.args }}", vec!["fixed", "two words", "tail"]),
            (
                "{{ 'args' }}{# args_list #}",
                vec!["args", "two words", "tail"],
            ),
            ("{{ args_list[0] }}", vec!["two words"]),
            ("{% if args %}present{% endif %}", vec!["present"]),
            ("{{ vars.runtime }}", vec!["two words tail"]),
            ("{{ file_name }}", vec!["source.txt", "two words", "tail"]),
            ("{{ args }} {{ vars.args }}", vec!["two words tail fixed"]),
        ]
        .into_iter()
        .enumerate()
        {
            let output = dir.path().join(format!("out-{i}"));
            #[cfg(windows)]
            let mut entry = app_entry("capture", &script.to_string_lossy());
            #[cfg(unix)]
            let mut entry = app_entry("capture", "/bin/sh");
            #[cfg(unix)]
            entry.args.push(script.to_string_lossy().into_owned());
            entry.args.push(output.to_string_lossy().into_owned());
            entry.args.push(template.to_string());
            entry.workdir = Some("{{ file_dir }}".into());
            let config = Config {
                vars: std::collections::HashMap::from([
                    ("args".to_string(), "fixed".to_string()),
                    ("runtime".to_string(), "{{ args }}".to_string()),
                ]),
                apps: vec![entry],
                ..base_config()
            };
            std::fs::write(
                dir.path().join("config.toml"),
                toml::to_string(&config).unwrap(),
            )
            .unwrap();
            let (config, warnings) = crate::config::load_config_from_dir(dir.path());
            assert!(warnings.is_empty(), "{warnings:?}");
            let mut item = launch_item_from_entry(&config.apps[0]);
            item.source_file = Some(dir.path().join("source.txt").to_string_lossy().into_owned());
            launch_with_extra(&item, strings(&["two words", "tail"]), &config.vars).unwrap();

            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
            while !output.exists() && std::time::Instant::now() < deadline {
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            let captured = std::fs::read_to_string(output).unwrap();
            let mut lines = captured.lines();
            assert_eq!(
                std::fs::canonicalize(lines.next().unwrap()).unwrap(),
                std::fs::canonicalize(dir.path()).unwrap()
            );
            assert_eq!(lines.collect::<Vec<_>>(), expected, "{template}");
        }
    }

    // --- history_lookup_key ---

    fn lookup_item(
        name: &str,
        path: &str,
        source: ItemSource,
        history_key: Option<&str>,
    ) -> LaunchItem {
        LaunchItem {
            name: name.to_string(),
            path: path.to_string(),
            args: vec![],
            workdir: None,
            source,
            completion: CompletionType::None,
            completion_list: vec![],
            completion_command: None,
            completion_search_mode: None,
            history_key: history_key.map(String::from),
            history_input: None,
            source_file: None,
        }
    }

    #[test]
    fn history_lookup_key_config_uses_name() {
        // 同じ exe (powershell) を共有する Config アイテムでも name で区別される
        let a = lookup_item("Install kanade", "powershell", ItemSource::Config, None);
        let b = lookup_item("Get-DriveInfoView", "powershell", ItemSource::Config, None);
        assert_eq!(a.history_lookup_key(), "Install kanade");
        assert_eq!(b.history_lookup_key(), "Get-DriveInfoView");
        assert_ne!(a.history_lookup_key(), b.history_lookup_key());
    }

    #[test]
    fn history_lookup_key_non_config_uses_path() {
        let item = lookup_item("script", "C:/scripts/foo.ps1", ItemSource::ScanDir, None);
        assert_eq!(item.history_lookup_key(), "C:/scripts/foo.ps1");
    }

    #[test]
    fn history_lookup_key_history_uses_history_key() {
        let item = lookup_item("app › arg", "exe", ItemSource::History, Some("MyApp\targ"));
        assert_eq!(item.history_lookup_key(), "MyApp\targ");
    }
}
