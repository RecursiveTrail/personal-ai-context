//! Persisted terminal preferences (workspace cwd + theme) at
//! `~/.paiku/paiku-terminal.json`.

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

pub const DEFAULT_FONT_FAMILY: &str =
    "ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace";
pub const MIN_FONT_SIZE: u32 = 10;
pub const MAX_FONT_SIZE: u32 = 32;
pub const DEFAULT_WORKBENCH_FONT_SIZE: u32 = 13;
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

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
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
    /// Chrome type size. Round-trips the native prefs file.
    #[serde(default = "default_workbench_font_size")]
    pub workbench_font_size: u32,
    /// File preview type size. Round-trips the native prefs file.
    #[serde(default = "default_editor_font_size")]
    pub editor_font_size: u32,
    /// `ask`, `allow`, or `deny`. Ask prompts on paste and on program clipboard requests.
    #[serde(default = "default_clipboard_access")]
    pub clipboard_access: String,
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

fn clamp_workbench_font_size(size: u32) -> u32 {
    size.clamp(11, 18)
}

fn clamp_editor_font_size(size: u32) -> u32 {
    size.clamp(11, 24)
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
        .map(|mut prefs| {
            prefs.workbench_font_size = clamp_workbench_font_size(prefs.workbench_font_size);
            prefs.editor_font_size = clamp_editor_font_size(prefs.editor_font_size);
            prefs.theme.font_size = prefs.theme.font_size.clamp(MIN_FONT_SIZE, MAX_FONT_SIZE);
            prefs
        })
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
