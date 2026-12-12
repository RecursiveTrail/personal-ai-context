//! Persisted terminal preferences (workspace cwd + theme) at
//! `~/.paiku/paiku-terminal.json`.

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

pub const DEFAULT_FONT_FAMILY: &str =
    "ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace";
pub const MIN_FONT_SIZE: u32 = 10;
pub const MAX_FONT_SIZE: u32 = 32;
pub const MIN_WORKBENCH_FONT_SIZE: u32 = 11;
pub const MAX_WORKBENCH_FONT_SIZE: u32 = 18;
pub const DEFAULT_WORKBENCH_FONT_SIZE: u32 = 13;
pub const MIN_EDITOR_FONT_SIZE: u32 = 11;
pub const MAX_EDITOR_FONT_SIZE: u32 = 24;
pub const DEFAULT_EDITOR_FONT_SIZE: u32 = 14;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TerminalTheme {
    pub preset: String,
    pub font_family: String,
    pub font_size: u32,
    pub foreground: String,
    pub background: String,
    pub cursor: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TerminalPrefs {
    #[serde(default)]
    pub workspace_cwd: Option<String>,
    pub theme: TerminalTheme,
    /// Whether the Terminal file tree sidebar is expanded.
    #[serde(default = "default_true")]
    pub file_tree_open: bool,
    /// Workbench (shell / explorer / pages) theme preset id.
    #[serde(default = "default_theme_id")]
    pub workbench_theme_id: String,
    /// File preview / editor theme preset id.
    #[serde(default = "default_theme_id")]
    pub editor_theme_id: String,
    /// Chrome type size (nav, trees, tabs, Shelves, Skills, MCP). Points.
    #[serde(default = "default_workbench_font_size")]
    pub workbench_font_size: u32,
    /// File preview type size. Points.
    #[serde(default = "default_editor_font_size")]
    pub editor_font_size: u32,
    /// `ask`, `allow`, or `deny`. Ask prompts on paste and on program clipboard requests.
    #[serde(default = "default_clipboard_access")]
    pub clipboard_access: String,
    /// Terminal explorer width as a fraction of the Terminal surface (persisted).
    #[serde(default = "default_terminal_tree_frac")]
    pub terminal_tree_frac: f64,
    /// Of remaining width after the tree, preview fraction when a file is open.
    #[serde(default = "default_terminal_preview_frac")]
    pub terminal_preview_frac: f64,
    /// Skills/Shelves explorer width as a fraction of the browse surface.
    #[serde(default = "default_browse_explorer_frac")]
    pub browse_explorer_frac: f64,
}

fn default_true() -> bool {
    true
}

fn default_theme_id() -> String {
    "paiku-soft".into()
}

fn default_workbench_font_size() -> u32 {
    DEFAULT_WORKBENCH_FONT_SIZE
}

fn default_editor_font_size() -> u32 {
    DEFAULT_EDITOR_FONT_SIZE
}

pub fn clamp_workbench_font_size(size: u32) -> u32 {
    size.clamp(MIN_WORKBENCH_FONT_SIZE, MAX_WORKBENCH_FONT_SIZE)
}

pub fn clamp_editor_font_size(size: u32) -> u32 {
    size.clamp(MIN_EDITOR_FONT_SIZE, MAX_EDITOR_FONT_SIZE)
}

/// Chrome sizes derived from the workbench point size. 13pt matches today's chrome.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ChromeTypeScale {
    pub ui: f64,
    pub tree: f64,
    pub small: f64,
    pub row_h: f64,
    pub tab_h: f64,
    pub nav_h: f64,
}

pub fn chrome_type_scale(size: u32) -> ChromeTypeScale {
    let ui = clamp_workbench_font_size(size) as f64;
    let factor = ui / 13.0;
    ChromeTypeScale {
        ui,
        tree: (ui - 1.0).max(10.0),
        small: (ui - 2.0).max(10.0),
        row_h: (22.0 * factor).round().max(22.0),
        tab_h: (30.0 * factor).round().max(30.0),
        nav_h: (36.0 * factor).round().max(36.0),
    }
}

/// Preview sizes. Heading and code sizes keep the current ratios against a 13.5pt body.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EditorTypeScale {
    pub body: f64,
    pub h1: f64,
    pub h2: f64,
    pub h3: f64,
    pub code: f64,
    pub small: f64,
}

pub fn editor_type_scale(size: u32) -> EditorTypeScale {
    let body = clamp_editor_font_size(size) as f64;
    let factor = body / 13.5;
    EditorTypeScale {
        body,
        h1: 18.0 * factor,
        h2: 15.5 * factor,
        h3: 14.0 * factor,
        code: 12.5 * factor,
        small: 11.5 * factor,
    }
}

/// Copy a preset's colors and id onto `current`, keeping font size and family.
pub fn apply_terminal_preset(current: &TerminalTheme, preset_id: &str) -> TerminalTheme {
    let Some(preset) = preset_theme(preset_id) else {
        return current.clone();
    };
    TerminalTheme {
        preset: preset.preset,
        font_family: current.font_family.clone(),
        font_size: current.font_size.clamp(MIN_FONT_SIZE, MAX_FONT_SIZE),
        foreground: preset.foreground,
        background: preset.background,
        cursor: preset.cursor,
    }
}

fn normalize_loaded(mut prefs: TerminalPrefs) -> TerminalPrefs {
    prefs.workbench_font_size = clamp_workbench_font_size(prefs.workbench_font_size);
    prefs.editor_font_size = clamp_editor_font_size(prefs.editor_font_size);
    prefs.theme.font_size = prefs.theme.font_size.clamp(MIN_FONT_SIZE, MAX_FONT_SIZE);
    prefs
}

pub fn default_terminal_tree_frac() -> f64 {
    0.25
}

pub fn default_terminal_preview_frac() -> f64 {
    0.5
}

pub fn default_browse_explorer_frac() -> f64 {
    0.28
}

/// Clamp persisted split fractions to safe layout ranges.
pub fn clamp_terminal_tree_frac(v: f64) -> f64 {
    if v.is_finite() {
        v.clamp(0.12, 0.55)
    } else {
        default_terminal_tree_frac()
    }
}

pub fn clamp_terminal_preview_frac(v: f64) -> f64 {
    if v.is_finite() {
        v.clamp(0.2, 0.75)
    } else {
        default_terminal_preview_frac()
    }
}

pub fn clamp_browse_explorer_frac(v: f64) -> f64 {
    if v.is_finite() {
        v.clamp(0.15, 0.55)
    } else {
        default_browse_explorer_frac()
    }
}

pub fn default_clipboard_access() -> String {
    "ask".into()
}

pub fn normalize_clipboard_access(value: &str) -> String {
    match value {
        "allow" | "deny" | "ask" => value.into(),
        _ => default_clipboard_access(),
    }
}

fn theme(preset: &str, fg: &str, bg: &str, cursor: &str, font_size: u32) -> TerminalTheme {
    TerminalTheme {
        preset: preset.into(),
        font_family: DEFAULT_FONT_FAMILY.into(),
        font_size,
        foreground: fg.into(),
        background: bg.into(),
        cursor: cursor.into(),
    }
}

pub fn preset_theme(id: &str) -> Option<TerminalTheme> {
    match id {
        // Catppuccin Latte — soft light for long agent / CLI transcripts.
        "default" | "paiku-soft" => Some(theme("paiku-soft", "#4c4f69", "#eff1f5", "#dc8a78", 15)),
        "light-plus" => Some(theme("light-plus", "#333333", "#ffffff", "#005fb8", 14)),
        "quiet-light" => Some(theme("quiet-light", "#333333", "#f5f2e9", "#4b69c6", 14)),
        "dark-plus" => Some(theme("dark-plus", "#cccccc", "#1e1e1e", "#ffffff", 14)),
        "solarized-dark" => Some(theme("solarized-dark", "#839496", "#002b36", "#93a1a1", 14)),
        "monokai" => Some(theme("monokai", "#f8f8f2", "#272822", "#f8f8f0", 14)),
        _ => None,
    }
}

pub fn default_prefs() -> TerminalPrefs {
    TerminalPrefs {
        workspace_cwd: None,
        theme: preset_theme("paiku-soft").expect("paiku-soft preset"),
        file_tree_open: true,
        workbench_theme_id: default_theme_id(),
        editor_theme_id: default_theme_id(),
        workbench_font_size: DEFAULT_WORKBENCH_FONT_SIZE,
        editor_font_size: DEFAULT_EDITOR_FONT_SIZE,
        clipboard_access: default_clipboard_access(),
        terminal_tree_frac: default_terminal_tree_frac(),
        terminal_preview_frac: default_terminal_preview_frac(),
        browse_explorer_frac: default_browse_explorer_frac(),
    }
}

/// `~/.paiku/paiku-terminal.json`
pub fn prefs_path() -> Result<PathBuf, String> {
    let home = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .ok_or("cannot resolve home directory (HOME/USERPROFILE unset)")?;
    Ok(PathBuf::from(home).join(".paiku").join("paiku-terminal.json"))
}

fn legacy_chit_prefs_path() -> Result<PathBuf, String> {
    let home = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .ok_or("cannot resolve home directory (HOME/USERPROFILE unset)")?;
    Ok(PathBuf::from(home)
        .join(".personal-os")
        .join("chit-terminal.json"))
}

/// Missing or corrupt file yields defaults.
pub fn load_prefs_from(path: &Path) -> TerminalPrefs {
    fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str::<TerminalPrefs>(&s).ok())
        .map(normalize_loaded)
        .unwrap_or_else(default_prefs)
}

pub fn save_prefs_to(path: &Path, prefs: &TerminalPrefs) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("create {}: {e}", parent.display()))?;
    }
    let json = serde_json::to_string_pretty(prefs).map_err(|e| e.to_string())?;
    fs::write(path, json).map_err(|e| format!("write {}: {e}", path.display()))
}

pub fn load_prefs() -> TerminalPrefs {
    match prefs_path() {
        Ok(p) if p.is_file() => load_prefs_from(&p),
        Ok(p) => {
            if let Ok(legacy) = legacy_chit_prefs_path() {
                if legacy.is_file() {
                    let prefs = load_prefs_from(&legacy);
                    let _ = save_prefs_to(&p, &prefs);
                    return prefs;
                }
            }
            default_prefs()
        }
        Err(_) => default_prefs(),
    }
}

pub fn save_prefs(prefs: &TerminalPrefs) -> Result<(), String> {
    save_prefs_to(&prefs_path()?, prefs)
}

fn is_hex_color(s: &str) -> bool {
    let Some(rest) = s.strip_prefix('#') else {
        return false;
    };
    matches!(rest.len(), 3 | 6) && rest.chars().all(|c| c.is_ascii_hexdigit())
}

fn check_color(name: &str, value: &str) -> Result<String, String> {
    let v = value.trim();
    if is_hex_color(v) {
        Ok(v.to_string())
    } else {
        Err(format!("invalid {name} color: expected #RGB or #RRGGBB"))
    }
}

/// Clamp font size to 10–32, validate hex colors, default empty font family.
pub fn validate_theme(theme: &TerminalTheme) -> Result<TerminalTheme, String> {
    let family = theme.font_family.trim();
    Ok(TerminalTheme {
        preset: theme.preset.clone(),
        font_family: if family.is_empty() {
            DEFAULT_FONT_FAMILY.into()
        } else {
            family.into()
        },
        font_size: theme.font_size.clamp(MIN_FONT_SIZE, MAX_FONT_SIZE),
        foreground: check_color("foreground", &theme.foreground)?,
        background: check_color("background", &theme.background)?,
        cursor: check_color("cursor", &theme.cursor)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn load_missing_file_returns_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("chit-terminal.json");
        let prefs = load_prefs_from(&path);
        assert!(prefs.workspace_cwd.is_none());
        assert_eq!(prefs.theme.preset, "paiku-soft");
        assert_eq!(prefs.theme.font_size, 15);
        assert_eq!(prefs.theme.background, "#eff1f5");
        assert_eq!(prefs.theme.foreground, "#4c4f69");
        assert_eq!(prefs.workbench_theme_id, "paiku-soft");
        assert_eq!(prefs.editor_theme_id, "paiku-soft");
        assert_eq!(prefs.clipboard_access, "ask");
        assert_eq!(prefs.terminal_tree_frac, 0.25);
        assert_eq!(prefs.terminal_preview_frac, 0.5);
        assert_eq!(prefs.browse_explorer_frac, 0.28);
    }

    #[test]
    fn missing_split_fracs_default() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("prefs.json");
        fs::write(
            &path,
            "{\"theme\":{\"preset\":\"paiku-soft\",\"fontFamily\":\"Menlo\",\"fontSize\":15,\"foreground\":\"#4c4f69\",\"background\":\"#eff1f5\",\"cursor\":\"#dc8a78\"}}",
        )
        .unwrap();
        let prefs = load_prefs_from(&path);
        assert_eq!(prefs.terminal_tree_frac, 0.25);
        assert_eq!(clamp_terminal_tree_frac(9.0), 0.55);
        assert_eq!(clamp_browse_explorer_frac(f64::NAN), 0.28);
    }

    #[test]
    fn missing_clipboard_access_defaults_to_ask() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("prefs.json");
        fs::write(
            &path,
            "{\"theme\":{\"preset\":\"paiku-soft\",\"fontFamily\":\"Menlo\",\"fontSize\":15,\"foreground\":\"#4c4f69\",\"background\":\"#eff1f5\",\"cursor\":\"#dc8a78\"}}",
        )
        .unwrap();
        let prefs = load_prefs_from(&path);
        assert_eq!(prefs.clipboard_access, "ask");
        assert_eq!(normalize_clipboard_access("allow"), "allow");
        assert_eq!(normalize_clipboard_access("nope"), "ask");
    }

    #[test]
    fn save_and_load_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("chit-terminal.json");
        let mut prefs = default_prefs();
        prefs.workspace_cwd = Some("/tmp/ws".into());
        prefs.theme = preset_theme("monokai").unwrap();
        save_prefs_to(&path, &prefs).unwrap();
        let loaded = load_prefs_from(&path);
        assert_eq!(loaded.workspace_cwd.as_deref(), Some("/tmp/ws"));
        assert_eq!(loaded.theme.preset, "monokai");
        assert_eq!(loaded.theme.background, "#272822");
    }

    #[test]
    fn corrupt_json_yields_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("chit-terminal.json");
        fs::write(&path, "{not json").unwrap();
        let prefs = load_prefs_from(&path);
        assert_eq!(prefs.theme.preset, "paiku-soft");
    }

    #[test]
    fn validate_clamps_font_size_and_rejects_bad_hex() {
        let mut t = preset_theme("paiku-soft").unwrap();
        t.font_size = 99;
        let ok = validate_theme(&t).unwrap();
        assert_eq!(ok.font_size, 32);
        t.font_size = 14;
        t.foreground = "red".into();
        assert!(validate_theme(&t).is_err());
    }

    #[test]
    fn all_presets_exist() {
        for id in [
            "default",
            "paiku-soft",
            "light-plus",
            "quiet-light",
            "dark-plus",
            "solarized-dark",
            "monokai",
        ] {
            assert!(preset_theme(id).is_some(), "{id}");
        }
    }

    #[test]
    fn missing_layer_font_sizes_default() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("prefs.json");
        fs::write(
            &path,
            "{\"theme\":{\"preset\":\"paiku-soft\",\"fontFamily\":\"Menlo\",\"fontSize\":15,\"foreground\":\"#4c4f69\",\"background\":\"#eff1f5\",\"cursor\":\"#dc8a78\"}}",
        )
        .unwrap();
        let prefs = load_prefs_from(&path);
        assert_eq!(prefs.workbench_font_size, 13);
        assert_eq!(prefs.editor_font_size, 14);
        assert_eq!(prefs.theme.font_size, 15);
    }

    #[test]
    fn layer_font_sizes_clamp() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("prefs.json");
        fs::write(
            &path,
            "{\"workbenchFontSize\":99,\"editorFontSize\":1,\"theme\":{\"preset\":\"paiku-soft\",\"fontFamily\":\"Menlo\",\"fontSize\":99,\"foreground\":\"#4c4f69\",\"background\":\"#eff1f5\",\"cursor\":\"#dc8a78\"}}",
        )
        .unwrap();
        let prefs = load_prefs_from(&path);
        assert_eq!(prefs.workbench_font_size, 18);
        assert_eq!(prefs.editor_font_size, 11);
        assert_eq!(prefs.theme.font_size, 32);
        let scale = chrome_type_scale(16);
        assert_eq!(scale.ui, 16.0);
        assert_eq!(scale.tree, 15.0);
        assert_eq!(scale.small, 14.0);
        assert!(scale.row_h > 22.0);
        assert_eq!(chrome_type_scale(11).small, 10.0);
        let editor = editor_type_scale(14);
        assert_eq!(editor.body, 14.0);
        assert!((editor.h1 - 18.0 * 14.0 / 13.5).abs() < 0.001);
    }

    #[test]
    fn apply_terminal_preset_keeps_font() {
        let mut theme = preset_theme("paiku-soft").unwrap();
        theme.font_size = 20;
        theme.font_family = "Menlo".into();
        let next = apply_terminal_preset(&theme, "monokai");
        assert_eq!(next.preset, "monokai");
        assert_eq!(next.font_size, 20);
        assert_eq!(next.font_family, "Menlo");
        assert_eq!(next.background, "#272822");
        assert_eq!(next.foreground, "#f8f8f2");
        let same = apply_terminal_preset(&theme, "not-a-preset");
        assert_eq!(same.font_size, 20);
        assert_eq!(same.preset, "paiku-soft");
    }

    #[test]
    fn legacy_prefs_json_gets_theme_id_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("paiku-terminal.json");
        fs::write(
            &path,
            "{\"theme\":{\"preset\":\"monokai\",\"fontFamily\":\"monospace\",\"fontSize\":14,\"foreground\":\"#f8f8f2\",\"background\":\"#272822\",\"cursor\":\"#f8f8f0\"}}",
        )
        .unwrap();
        let prefs = load_prefs_from(&path);
        assert_eq!(prefs.theme.preset, "monokai");
        assert_eq!(prefs.workbench_theme_id, "paiku-soft");
        assert_eq!(prefs.editor_theme_id, "paiku-soft");
    }
}
