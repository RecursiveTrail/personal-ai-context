//! GitHub Releases update check + deferred Install & Restart for native Paiku.

use paiku_host::restart_state::{self, RestartState, RestartTerminal};
use serde::Deserialize;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use tokio::io::AsyncWriteExt;

const RELEASES_URL: &str =
    "https://api.github.com/repos/RecursiveTrail/personal-ai-context/releases/latest";

#[derive(Debug, Clone)]
pub struct UpdateCheckResult {
    pub tag: String,
    pub html_url: String,
    pub notes: String,
    pub newer: bool,
    pub dmg_name: Option<String>,
    pub dmg_url: Option<String>,
}

#[derive(Debug, Deserialize)]
struct Release {
    tag_name: String,
    html_url: String,
    body: Option<String>,
    #[serde(default)]
    assets: Vec<Asset>,
}

#[derive(Debug, Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
}

pub fn current_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

pub fn host_arch() -> &'static str {
    if cfg!(target_arch = "aarch64") {
        "aarch64"
    } else {
        "x86_64"
    }
}

pub fn pick_dmg_asset(assets: &[(String, String)], arch: &str) -> Option<(String, String)> {
    let arch_lower = arch.to_ascii_lowercase();
    let dmgs: Vec<_> = assets
        .iter()
        .filter(|(name, _)| name.to_ascii_lowercase().ends_with(".dmg"))
        .collect();
    // Prefer native rewrite artifacts when present.
    dmgs.iter()
        .find(|(name, _)| {
            let n = name.to_ascii_lowercase();
            n.contains("native") && n.contains(&arch_lower)
        })
        .or_else(|| {
            dmgs.iter().find(|(name, _)| {
                let n = name.to_ascii_lowercase();
                n.contains("native") && n.contains("universal")
            })
        })
        .or_else(|| {
            dmgs.iter()
                .find(|(name, _)| name.to_ascii_lowercase().contains(&arch_lower))
        })
        .or_else(|| {
            dmgs.iter()
                .find(|(name, _)| name.to_ascii_lowercase().contains("universal"))
        })
        .map(|(n, u)| ((*n).clone(), (*u).clone()))
}

pub async fn check_for_updates() -> Result<UpdateCheckResult, String> {
    let client = reqwest::Client::builder()
        .user_agent("paiku-native")
        .build()
        .map_err(|e| e.to_string())?;
    let release: Release = client
        .get(RELEASES_URL)
        .send()
        .await
        .map_err(|e| e.to_string())?
        .error_for_status()
        .map_err(|e| e.to_string())?
        .json()
        .await
        .map_err(|e| e.to_string())?;
    let pairs: Vec<_> = release
        .assets
        .iter()
        .map(|a| (a.name.clone(), a.browser_download_url.clone()))
        .collect();
    let dmg = pick_dmg_asset(&pairs, host_arch());
    let current = current_version().trim_start_matches('v');
    let remote = release.tag_name.trim_start_matches('v');
    let newer = is_remote_newer(remote, current);
    let _ = std::fs::create_dir_all(update_log_dir());
    let _ = std::fs::write(
        update_log_dir().join("paiku-update-check.log"),
        format!(
            "current={current} remote={remote} newer={newer} dmg={:?}\n",
            dmg.as_ref().map(|(n, _)| n.as_str())
        ),
    );
    Ok(UpdateCheckResult {
        newer,
        tag: release.tag_name,
        html_url: release.html_url,
        notes: release.body.unwrap_or_default(),
        dmg_name: dmg.as_ref().map(|(n, _)| n.clone()),
        dmg_url: dmg.map(|(_, u)| u),
    })
}

/// QA hooks (dev only): `PAIKU_DEV_FAKE_UPDATE_FAIL=1` → simulated network failure;
/// `PAIKU_DEV_FAKE_REMOTE_VERSION=X.Y.Z` → skip GitHub and pretend the latest release is
/// `vX.Y.Z` (with a fake native DMG unless `PAIKU_DEV_FAKE_NO_DMG=1`).
/// `PAIKU_DEV_FAKE_UPDATE_DELAY_MS` delays the result (double-click tests).
/// Without any of these set, this is exactly [`check_for_updates`].
pub async fn check_for_updates_dev_aware() -> Result<UpdateCheckResult, String> {
    let fail = std::env::var_os("PAIKU_DEV_FAKE_UPDATE_FAIL").is_some();
    let fake = std::env::var("PAIKU_DEV_FAKE_REMOTE_VERSION").ok();
    if !fail && fake.is_none() {
        return check_for_updates().await;
    }
    let delay = std::env::var("PAIKU_DEV_FAKE_UPDATE_DELAY_MS")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(400);
    tokio::time::sleep(std::time::Duration::from_millis(delay)).await;
    let current = current_version().trim_start_matches('v');
    if fail {
        let _ = std::fs::create_dir_all(update_log_dir());
        let _ = std::fs::write(
            update_log_dir().join("paiku-update-check.log"),
            format!("current={current} error=simulated network failure (PAIKU_DEV_FAKE_UPDATE_FAIL)\n"),
        );
        return Err("simulated network failure (PAIKU_DEV_FAKE_UPDATE_FAIL)".into());
    }
    let remote = fake.unwrap_or_default();
    let remote = remote.trim_start_matches('v').to_string();
    let newer = is_remote_newer(&remote, current);
    let dmg = if std::env::var_os("PAIKU_DEV_FAKE_NO_DMG").is_some() {
        None
    } else {
        Some((
            format!("Paiku_native_{}_{}.dmg", remote, host_arch()),
            format!("https://github.com/RecursiveTrail/personal-ai-context/releases/download/v{remote}/Paiku_native_{remote}_{}.dmg", host_arch()),
        ))
    };
    let _ = std::fs::create_dir_all(update_log_dir());
    let _ = std::fs::write(
        update_log_dir().join("paiku-update-check.log"),
        format!(
            "current={current} remote={remote} newer={newer} dmg={:?} (PAIKU_DEV_FAKE_REMOTE_VERSION)\n",
            dmg.as_ref().map(|(n, _)| n.as_str())
        ),
    );
    Ok(UpdateCheckResult {
        newer,
        tag: format!("v{remote}"),
        html_url: format!(
            "https://github.com/RecursiveTrail/personal-ai-context/releases/tag/v{remote}"
        ),
        notes: String::new(),
        dmg_name: dmg.as_ref().map(|(n, _)| n.clone()),
        dmg_url: dmg.map(|(_, u)| u),
    })
}

/// True when dev fake-update env vars are active (used to suppress opening browsers in QA).
pub fn dev_fake_active() -> bool {
    std::env::var_os("PAIKU_DEV_FAKE_UPDATE_FAIL").is_some()
        || std::env::var_os("PAIKU_DEV_FAKE_REMOTE_VERSION").is_some()
}

fn update_log_dir() -> PathBuf {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/tmp"))
        .join(".paiku")
}

/// True when `remote` is a higher semver-ish X.Y.Z than `current`.
pub fn is_remote_newer(remote: &str, current: &str) -> bool {
    match (parse_semver_triple(remote), parse_semver_triple(current)) {
        (Some(r), Some(c)) => r > c,
        (Some(_), None) => true,
        _ => {
            let r = remote.trim();
            let c = current.trim();
            !r.is_empty() && r != c
        }
    }
}

fn parse_semver_triple(s: &str) -> Option<(u64, u64, u64)> {
    let s = s.trim().trim_start_matches('v');
    let mut parts = s.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next()?.parse().ok()?;
    let patch = parts
        .next()
        .unwrap_or("0")
        .chars()
        .take_while(|c| c.is_ascii_digit())
        .collect::<String>()
        .parse()
        .ok()?;
    Some((major, minor, patch))
}

pub async fn download_dmg(url: &str) -> Result<PathBuf, String> {
    if !(url.starts_with("https://github.com/")
        || url.contains("githubusercontent.com")
        || url.contains("github.com/"))
    {
        return Err("refusing non-GitHub download URL".into());
    }
    let client = reqwest::Client::builder()
        .user_agent("paiku-native")
        .build()
        .map_err(|e| e.to_string())?;
    let bytes = client
        .get(url)
        .send()
        .await
        .map_err(|e| e.to_string())?
        .error_for_status()
        .map_err(|e| e.to_string())?
        .bytes()
        .await
        .map_err(|e| e.to_string())?;
    let path = std::env::temp_dir().join(format!(
        "paiku-native-update-{}.dmg",
        uuid::Uuid::new_v4()
    ));
    let mut file = tokio::fs::File::create(&path)
        .await
        .map_err(|e| e.to_string())?;
    file.write_all(&bytes).await.map_err(|e| e.to_string())?;
    file.flush().await.map_err(|e| e.to_string())?;
    Ok(path)
}

pub fn open_path(path: &Path) -> Result<(), String> {
    std::process::Command::new("open")
        .arg(path)
        .status()
        .map_err(|e| e.to_string())?;
    Ok(())
}

pub fn open_url(url: &str) -> Result<(), String> {
    std::process::Command::new("open")
        .arg(url)
        .status()
        .map_err(|e| e.to_string())?;
    Ok(())
}

pub fn deferred_install_script() -> &'static str {
    r#"#!/bin/sh
set -eu
PID="$1"
DMG="$2"
APP="$3"
SCRIPT="$0"

LOG_DIR="${HOME:-${TMPDIR:-/tmp}}/.paiku"
mkdir -p "$LOG_DIR" 2>/dev/null || true
LOG="$LOG_DIR/paiku-update-helper.log"
exec >>"$LOG" 2>&1
echo "=== paiku update helper start $(date -u +%Y-%m-%dT%H:%M:%SZ) pid=$PID dmg=$DMG app=$APP ==="

STATUS=0
FINISHED_OK=0
MOUNT=""
cleanup() {
  if [ -n "${MOUNT:-}" ]; then
    hdiutil detach -quiet "$MOUNT" 2>/dev/null || true
    rmdir "$MOUNT" 2>/dev/null || true
  fi
  rm -f "$DMG" 2>/dev/null || true
  rm -f "$SCRIPT" 2>/dev/null || true
  if [ "$FINISHED_OK" -ne 1 ]; then
    echo "helper failed with status $STATUS" >&2
    if [ -d "$APP" ]; then
      open -n "$APP" 2>/dev/null || true
    fi
    osascript -e 'display alert "Paiku update failed" message "The update could not be installed. Paiku was relaunched if possible. See ~/.paiku/paiku-update-helper.log for details." as critical' 2>/dev/null || true
  fi
  echo "=== paiku update helper end finished_ok=$FINISHED_OK status=$STATUS ==="
}
trap 'STATUS=$?; cleanup; exit $STATUS' EXIT

while kill -0 "$PID" 2>/dev/null; do
  sleep 0.2
done
sleep 0.5

MOUNT="$(mktemp -d "${TMPDIR:-/tmp}/paiku-dmg-mount.XXXXXX")"

hdiutil attach -nobrowse -readonly -mountpoint "$MOUNT" "$DMG"

SOURCE="$(find -P "$MOUNT" -maxdepth 2 -name 'Paiku.app' -type d -print -quit 2>/dev/null || true)"
if [ -z "$SOURCE" ]; then
  echo "Paiku.app not found under DMG mount $MOUNT" >&2
  ls -la "$MOUNT" >&2 || true
  exit 1
fi

DEST="$APP"
case "$(basename "$APP")" in
  Chit.app)
    DEST="$(dirname "$APP")/Paiku.app"
    ;;
esac

rm -rf "$DEST"
ditto "$SOURCE" "$DEST"
xattr -cr "$DEST" 2>/dev/null || true
xattr -dr com.apple.quarantine "$DEST" 2>/dev/null || true
if command -v codesign >/dev/null 2>&1; then
  codesign --force --deep --sign - "$DEST" 2>/dev/null || true
fi
if [ "$DEST" != "$APP" ] && [ -d "$APP" ]; then
  rm -rf "$APP"
fi
open -n "$DEST"
FINISHED_OK=1
"#
}

fn deferred_install_argv(pid: u32, dmg: &Path, app_bundle: &Path) -> Vec<OsString> {
    vec![
        OsString::from(pid.to_string()),
        dmg.as_os_str().to_owned(),
        app_bundle.as_os_str().to_owned(),
    ]
}

fn validate_install_paths(dmg: &Path, app_bundle: &Path) -> Result<(), String> {
    if !dmg.is_file() {
        return Err(format!("DMG not found: {}", dmg.display()));
    }
    if !app_bundle
        .file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n.ends_with(".app"))
    {
        return Err(format!(
            "destination is not an .app bundle: {}",
            app_bundle.display()
        ));
    }
    Ok(())
}

fn spawn_deferred_install_helper(pid: u32, dmg: &Path, app_bundle: &Path) -> Result<(), String> {
    validate_install_paths(dmg, app_bundle)?;
    let script_path =
        std::env::temp_dir().join(format!("paiku-deferred-install-{}.sh", uuid::Uuid::new_v4()));
    std::fs::write(&script_path, deferred_install_script())
        .map_err(|e| format!("write {}: {e}", script_path.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut perms = std::fs::metadata(&script_path)
            .map_err(|e| format!("stat {}: {e}", script_path.display()))?
            .permissions();
        perms.set_mode(0o700);
        std::fs::set_permissions(&script_path, perms)
            .map_err(|e| format!("chmod {}: {e}", script_path.display()))?;
    }
    let mut cmd = Command::new("/bin/sh");
    cmd.arg(&script_path);
    for arg in deferred_install_argv(pid, dmg, app_bundle) {
        cmd.arg(arg);
    }
    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("failed to spawn deferred install helper: {e}"))?;
    Ok(())
}

pub fn resolve_app_bundle() -> PathBuf {
    if let Ok(exe) = std::env::current_exe() {
        // .../Paiku.app/Contents/MacOS/Paiku
        if let Some(macos) = exe.parent() {
            if let Some(contents) = macos.parent() {
                if let Some(app) = contents.parent() {
                    if app.extension().and_then(|e| e.to_str()) == Some("app") {
                        return app.to_path_buf();
                    }
                }
            }
        }
    }
    PathBuf::from("/Applications/Paiku.app")
}

/// Persist restart snapshot, spawn deferred install helper, then exit so install can replace the bundle.
pub fn prepare_install_and_restart(
    dmg: &Path,
    tabs: Vec<(String, Option<String>)>,
    route: &str,
    active_index: usize,
) -> Result<(), String> {
    let app_bundle = resolve_app_bundle();
    validate_install_paths(dmg, &app_bundle)?;
    let state = RestartState {
        version: 1,
        route: route.to_string(),
        terminals: tabs
            .into_iter()
            .map(|(title, cwd)| RestartTerminal { title, cwd })
            .collect(),
        active_index,
        saved_at: chrono::Utc::now().to_rfc3339(),
    };
    let pid = std::process::id();
    spawn_deferred_install_helper(pid, dmg, &app_bundle)?;
    let path = restart_state::restart_state_path()?;
    restart_state::save_restart_state(&path, &state)?;
    // Exit so the helper can replace the live bundle.
    std::process::exit(0);
}

/// Legacy helper: open DMG for manual install.
pub fn prepare_install_and_open_dmg(
    dmg: &Path,
    tabs: Vec<(String, Option<String>)>,
    route: &str,
    active_index: usize,
) -> Result<(), String> {
    let state = RestartState {
        version: 1,
        route: route.to_string(),
        terminals: tabs
            .into_iter()
            .map(|(title, cwd)| RestartTerminal { title, cwd })
            .collect(),
        active_index,
        saved_at: chrono::Utc::now().to_rfc3339(),
    };
    let path = restart_state::restart_state_path()?;
    restart_state::save_restart_state(&path, &state)?;
    open_path(dmg)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pick_prefers_native_then_arch() {
        let assets = vec![
            ("Paiku_x86_64.dmg".into(), "http://x".into()),
            ("Paiku_aarch64.dmg".into(), "http://a".into()),
            ("Paiku_native_aarch64.dmg".into(), "http://n".into()),
        ];
        let (name, _) = pick_dmg_asset(&assets, "aarch64").unwrap();
        assert!(name.contains("native"));
    }

    #[test]
    fn semver_newer_detects_patch() {
        assert!(is_remote_newer("0.4.10", "0.4.9"));
        assert!(!is_remote_newer("0.4.9", "0.4.9"));
        assert!(!is_remote_newer("0.4.8", "0.4.9"));
        assert!(is_remote_newer("v0.5.0", "0.4.9"));
    }
}
