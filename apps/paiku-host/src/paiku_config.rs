//! App config at `~/.paiku/paiku.json` (pack path + skill link records).

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

/// Suggested shelf names for desk empty-state chips (not created on disk until used).
pub const SUGGESTED_SHELVES: [&str; 6] = [
    "preferences",
    "routines",
    "ai-collaboration",
    "goals",
    "work",
    "personal",
];

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PaikuConfig {
    #[serde(default)]
    pub pack_path: Option<String>,
    /// skill id → absolute symlink path(s) the user created via Link to…
    #[serde(default)]
    pub skill_links: HashMap<String, Vec<String>>,
}

fn home_dir() -> Result<PathBuf, String> {
    let home = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .ok_or("cannot resolve home directory (HOME/USERPROFILE unset)")?;
    Ok(PathBuf::from(home))
}

/// `~/.paiku`
pub fn config_dir() -> Result<PathBuf, String> {
    Ok(home_dir()?.join(".paiku"))
}

/// `~/.paiku/paiku.json`
pub fn config_path() -> Result<PathBuf, String> {
    Ok(config_dir()?.join("paiku.json"))
}

/// Legacy Paiku config: `~/.personal-os/chit.json`
fn legacy_chit_config_path() -> Result<PathBuf, String> {
    Ok(home_dir()?.join(".personal-os").join("chit.json"))
}

/// Default pack root: `~/Paiku`
pub fn default_pack_dir() -> Result<PathBuf, String> {
    Ok(home_dir()?.join("Paiku"))
}

/// Pre-rename default pack: `~/.personal-os/personal-os`
pub fn legacy_chit_pack_dir() -> Result<PathBuf, String> {
    Ok(home_dir()?.join(".personal-os").join("personal-os"))
}

pub fn load_from(path: &Path) -> PaikuConfig {
    fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str::<PaikuConfig>(&s).ok())
        .unwrap_or_default()
}

pub fn save_to(path: &Path, config: &PaikuConfig) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("create {}: {e}", parent.display()))?;
    }
    let json = serde_json::to_string_pretty(config).map_err(|e| e.to_string())?;
    fs::write(path, json).map_err(|e| format!("write {}: {e}", path.display()))
}

pub fn load() -> PaikuConfig {
    if let Ok(p) = config_path() {
        if p.is_file() {
            return load_from(&p);
        }
    }
    // Migrate settings from Paiku if present.
    if let Ok(legacy) = legacy_chit_config_path() {
        if legacy.is_file() {
            let cfg = load_from(&legacy);
            let _ = save(&cfg);
            return cfg;
        }
    }
    PaikuConfig::default()
}

pub fn save(config: &PaikuConfig) -> Result<(), String> {
    save_to(&config_path()?, config)
}

pub fn set_pack_path_persisted(pack: &Path) -> Result<(), String> {
    let mut cfg = load();
    cfg.pack_path = Some(pack.to_string_lossy().into_owned());
    save(&cfg)
}

/// Resolve which pack to use before Host starts.
/// 1. Saved `pack_path`
/// 2. Existing legacy Paiku pack `~/.personal-os/personal-os`
/// 3. Existing `~/Paiku`
/// 4. Else `None` (caller should create `default_pack_dir()`)
pub fn resolve_pack_path(
    config: &PaikuConfig,
    legacy_chit_pack: &Path,
    default_pack: &Path,
) -> Option<PathBuf> {
    if let Some(raw) = config.pack_path.as_ref() {
        let trimmed = raw.trim();
        if !trimmed.is_empty() {
            return Some(PathBuf::from(trimmed));
        }
    }
    if legacy_chit_pack.is_dir() {
        return Some(legacy_chit_pack.to_path_buf());
    }
    if default_pack.is_dir() {
        return Some(default_pack.to_path_buf());
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn round_trip_config() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("paiku.json");
        let mut cfg = PaikuConfig::default();
        cfg.pack_path = Some("/tmp/pack".into());
        cfg.skill_links
            .insert("skill1".into(), vec!["/tmp/agent/a.md".into()]);
        save_to(&path, &cfg).unwrap();
        assert_eq!(load_from(&path), cfg);
    }

    #[test]
    fn resolve_prefers_saved_path() {
        let dir = tempdir().unwrap();
        let legacy = dir.path().join("legacy");
        let default = dir.path().join("Paiku");
        std::fs::create_dir_all(&legacy).unwrap();
        std::fs::create_dir_all(&default).unwrap();
        let cfg = PaikuConfig {
            pack_path: Some(dir.path().join("chosen").to_string_lossy().into_owned()),
            skill_links: HashMap::new(),
        };
        let resolved = resolve_pack_path(&cfg, &legacy, &default).unwrap();
        assert_eq!(resolved, dir.path().join("chosen"));
    }

    #[test]
    fn resolve_falls_back_to_legacy_chit_pack() {
        let dir = tempdir().unwrap();
        let legacy = dir.path().join("personal-os");
        let default = dir.path().join("Paiku");
        std::fs::create_dir_all(&legacy).unwrap();
        let resolved = resolve_pack_path(&PaikuConfig::default(), &legacy, &default).unwrap();
        assert_eq!(resolved, legacy);
    }

    #[test]
    fn resolve_falls_back_to_existing_paiku_home() {
        let dir = tempdir().unwrap();
        let legacy = dir.path().join("missing");
        let default = dir.path().join("Paiku");
        std::fs::create_dir_all(&default).unwrap();
        let resolved = resolve_pack_path(&PaikuConfig::default(), &legacy, &default).unwrap();
        assert_eq!(resolved, default);
    }

    #[test]
    fn resolve_none_when_nothing_exists() {
        let dir = tempdir().unwrap();
        let legacy = dir.path().join("missing");
        let default = dir.path().join("Paiku");
        assert!(resolve_pack_path(&PaikuConfig::default(), &legacy, &default).is_none());
    }
}
