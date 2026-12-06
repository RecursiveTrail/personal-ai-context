//! Post-update restart state at `~/.personal-os/chit-restart.json`.

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

const RESTART_STATE_VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RestartTerminal {
    pub title: String,
    pub cwd: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RestartState {
    pub version: u32,
    pub route: String,
    pub terminals: Vec<RestartTerminal>,
    pub active_index: usize,
    pub saved_at: String,
}

/// `~/.personal-os/chit-restart.json` (same config dir as terminal prefs).
pub fn restart_state_path() -> Result<PathBuf, String> {
    let home = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .ok_or("cannot resolve home directory (HOME/USERPROFILE unset)")?;
    Ok(PathBuf::from(home)
        .join(".personal-os")
        .join("chit-restart.json"))
}

pub fn load_restart_state(path: &Path) -> Result<Option<RestartState>, String> {
    if !path.exists() {
        return Ok(None);
    }
    let raw = fs::read_to_string(path).map_err(|e| format!("read {}: {e}", path.display()))?;
    let state: RestartState = match serde_json::from_str(&raw) {
        Ok(state) => state,
        Err(_) => {
            // Corrupt once-file must not stick across launches.
            clear_restart_state(path)?;
            return Ok(None);
        }
    };
    if state.version != RESTART_STATE_VERSION {
        clear_restart_state(path)?;
        return Ok(None);
    }
    Ok(Some(state))
}

pub fn save_restart_state(path: &Path, state: &RestartState) -> Result<(), String> {
    if state.version != RESTART_STATE_VERSION {
        return Err(format!(
            "unsupported restart state version: {} (only {RESTART_STATE_VERSION})",
            state.version
        ));
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("create {}: {e}", parent.display()))?;
    }
    let json = serde_json::to_string_pretty(state).map_err(|e| e.to_string())?;
    fs::write(path, json).map_err(|e| format!("write {}: {e}", path.display()))
}

pub fn clear_restart_state(path: &Path) -> Result<(), String> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(format!("remove {}: {e}", path.display())),
    }
}

/// Load restart state once, then delete the file (even when missing → `None`).
pub fn take_restart_state_at(path: &Path) -> Result<Option<RestartState>, String> {
    let state = load_restart_state(path)?;
    clear_restart_state(path)?;
    Ok(state)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn sample_state() -> RestartState {
        RestartState {
            version: RESTART_STATE_VERSION,
            route: "/terminal".into(),
            terminals: vec![
                RestartTerminal {
                    title: "Terminal 1".into(),
                    cwd: Some("/tmp/a".into()),
                },
                RestartTerminal {
                    title: "Terminal 2".into(),
                    cwd: None,
                },
            ],
            active_index: 1,
            saved_at: "2026-12-06T06:00:00.000Z".into(),
        }
    }

    #[test]
    fn missing_file_returns_none() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("chit-restart.json");
        assert_eq!(load_restart_state(&path).unwrap(), None);
    }

    #[test]
    fn save_and_load_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("chit-restart.json");
        let state = sample_state();
        save_restart_state(&path, &state).unwrap();
        let loaded = load_restart_state(&path).unwrap().expect("state present");
        assert_eq!(loaded, state);
        let raw = fs::read_to_string(&path).unwrap();
        assert!(raw.contains("\"activeIndex\""));
        assert!(raw.contains("\"savedAt\""));
    }

    #[test]
    fn unsupported_version_clears_file_and_returns_none() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("chit-restart.json");
        fs::write(
            &path,
            r#"{"version":2,"route":"/","terminals":[],"activeIndex":0,"savedAt":"x"}"#,
        )
        .unwrap();
        assert_eq!(load_restart_state(&path).unwrap(), None);
        assert!(!path.exists(), "corrupt/unsupported version file must be consumed");
    }

    #[test]
    fn corrupt_json_clears_file_and_returns_none() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("chit-restart.json");
        fs::write(&path, "{not-json").unwrap();
        assert_eq!(load_restart_state(&path).unwrap(), None);
        assert!(!path.exists(), "corrupt restart file must be consumed");
    }

    #[test]
    fn take_corrupt_file_clears_and_returns_none() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("chit-restart.json");
        fs::write(&path, r#"{"version":99}"#).unwrap();
        assert_eq!(take_restart_state_at(&path).unwrap(), None);
        assert!(!path.exists());
    }

    #[test]
    fn clear_removes_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("chit-restart.json");
        save_restart_state(&path, &sample_state()).unwrap();
        assert!(path.exists());
        clear_restart_state(&path).unwrap();
        assert!(!path.exists());
        assert_eq!(load_restart_state(&path).unwrap(), None);
    }

    #[test]
    fn clear_missing_file_is_ok() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("chit-restart.json");
        clear_restart_state(&path).unwrap();
    }

    #[test]
    fn take_loads_then_clears() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("chit-restart.json");
        let state = sample_state();
        save_restart_state(&path, &state).unwrap();
        let taken = take_restart_state_at(&path).unwrap().expect("state");
        assert_eq!(taken, state);
        assert!(!path.exists());
        assert_eq!(take_restart_state_at(&path).unwrap(), None);
    }
}
