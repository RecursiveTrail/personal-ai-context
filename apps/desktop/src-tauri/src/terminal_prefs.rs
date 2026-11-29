//! Persisted terminal preferences (workspace cwd + theme) at
//! `~/.personal-os/chit-terminal.json`.

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

pub const DEFAULT_FONT_FAMILY: &str =
    "ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace";
pub const MIN_FONT_SIZE: u32 = 10;
pub const MAX_FONT_SIZE: u32 = 32;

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
    #[serde(default)]
    pub view: ViewPrefs,
}

/// Which chrome is visible; all shown by default (also for older prefs files without `view`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ViewPrefs {
    pub show_app_header: bool,
    pub show_terminal_header: bool,
    pub show_explorer_panel: bool,
}

impl Default for ViewPrefs {
    fn default() -> Self {
        Self {
            show_app_header: true,
            show_terminal_header: true,
            show_explorer_panel: true,
        }
    }
}

fn theme(preset: &str, fg: &str, bg: &str, cursor: &str) -> TerminalTheme {
    TerminalTheme {
        preset: preset.into(),
        font_family: DEFAULT_FONT_FAMILY.into(),
        font_size: 14,
        foreground: fg.into(),
        background: bg.into(),
        cursor: cursor.into(),
    }
}

pub fn preset_theme(id: &str) -> Option<TerminalTheme> {
    match id {
        "default" => Some(theme("default", "#f5f0eb", "#1e1b19", "#f5f0eb")),
        "solarized-dark" => Some(theme("solarized-dark", "#839496", "#002b36", "#93a1a1")),
        "monokai" => Some(theme("monokai", "#f8f8f2", "#272822", "#f8f8f0")),
        _ => None,
    }
}

pub fn default_prefs() -> TerminalPrefs {
    TerminalPrefs {
        workspace_cwd: None,
        theme: preset_theme("default").expect("default preset"),
        view: ViewPrefs::default(),
    }
}

/// `~/.personal-os/chit-terminal.json`
pub fn prefs_path() -> Result<PathBuf, String> {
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
        Ok(p) => load_prefs_from(&p),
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
        assert_eq!(prefs.theme.preset, "default");
        assert_eq!(prefs.theme.font_size, 14);
        assert_eq!(prefs.theme.background, "#1e1b19");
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
    fn terminal_prefs_default_view_flags_true() {
        let view = default_prefs().view;
        assert!(view.show_app_header);
        assert!(view.show_terminal_header);
        assert!(view.show_explorer_panel);
        // Older prefs files without `view` (or with a partial one) keep flags on.
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("chit-terminal.json");
        let mut json = serde_json::to_value(default_prefs()).unwrap();
        json.as_object_mut().unwrap().remove("view");
        fs::write(&path, json.to_string()).unwrap();
        assert_eq!(load_prefs_from(&path).view, ViewPrefs::default());
        json["view"] = serde_json::json!({ "showExplorerPanel": false });
        fs::write(&path, json.to_string()).unwrap();
        let view = load_prefs_from(&path).view;
        assert!(view.show_app_header && view.show_terminal_header);
        assert!(!view.show_explorer_panel);
        let wire = serde_json::to_value(default_prefs()).unwrap();
        assert_eq!(wire["view"]["showAppHeader"], true);
    }

    #[test]
    fn corrupt_json_yields_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("chit-terminal.json");
        fs::write(&path, "{not json").unwrap();
        let prefs = load_prefs_from(&path);
        assert_eq!(prefs.theme.preset, "default");
    }

    #[test]
    fn validate_clamps_font_size_and_rejects_bad_hex() {
        let mut t = preset_theme("default").unwrap();
        t.font_size = 99;
        let ok = validate_theme(&t).unwrap();
        assert_eq!(ok.font_size, 32);
        t.font_size = 14;
        t.foreground = "red".into();
        assert!(validate_theme(&t).is_err());
    }

    #[test]
    fn all_presets_exist() {
        for id in ["default", "solarized-dark", "monokai"] {
            assert!(preset_theme(id).is_some(), "{id}");
        }
    }
}
