/** A launchable item: `LaunchItem` in src-tauri/src/apps.rs, plus the frontend-only sources. */
export interface LaunchItem {
  name: string;
  path: string;
  args: string[];
  workdir: string | null;
  /** "Warning" and "SlashCmd" items are made by the frontend and never reach Rust. */
  source: "Config" | "ScanDir" | "System" | "Url" | "Path" | "History" | "Warning" | "SlashCmd";
  completion: "path" | "none" | "list" | "command";
  completion_list: string[];
  completion_command: string | null;
  completion_search_mode?: string | null;
  history_key?: string | null;
  /** Parse error shown on a "Warning" item. */
  _warning_error?: string;
}

export interface SlashCommand {
  name: string;
  description: string;
  completions?: string[];
}

/** `CompleteResult` in src-tauri/src/lib.rs. */
export interface CompleteResult {
  prefix: string;
  completions: string[];
}

/** A config file name and what is wrong with it. */
export type ConfigWarning = [file: string, message: string];

/** `preset` plus one optional CSS color per name in `COLOR_MAP` (themes.js). */
export type ThemeConfig = Record<string, string | null | undefined>;
