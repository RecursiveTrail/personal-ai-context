//! GitHub Releases update check: semver compare, DMG asset pick, download, digest verify,
//! and macOS DMG install + relaunch.

use crate::restart_state::{self, RestartState};
use futures::StreamExt;
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tauri::{AppHandle, Emitter, State};
use tokio::io::AsyncWriteExt;

const RELEASES_LATEST_URL: &str =
    "https://api.github.com/repos/RecursiveTrail/personal-ai-context/releases/latest";
const HTTP_CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
const HTTP_REQUEST_TIMEOUT: Duration = Duration::from_secs(30);
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(600);
const DOWNLOAD_PROGRESS_EVENT: &str = "updater://download-progress";

/// Strip a leading `v` / `V` from a release tag.
pub fn normalize_tag(tag: &str) -> &str {
    tag.strip_prefix(['v', 'V']).unwrap_or(tag)
}

/// True when `latest` is a newer major.minor.patch than `current`.
pub fn is_newer(latest: &str, current: &str) -> Result<bool, String> {
    let latest_v = parse_semver(latest)?;
    let current_v = parse_semver(current)?;
    Ok(latest_v > current_v)
}

fn parse_semver(raw: &str) -> Result<(u64, u64, u64), String> {
    let normalized = normalize_tag(raw.trim());
    let mut parts = normalized.split('.');
    let major = parse_semver_part(parts.next(), "major", raw)?;
    let minor = parse_semver_part(parts.next(), "minor", raw)?;
    let patch = parse_semver_part(parts.next(), "patch", raw)?;
    if parts.next().is_some() {
        return Err(format!("invalid semver (too many parts): {raw}"));
    }
    Ok((major, minor, patch))
}

fn parse_semver_part(part: Option<&str>, label: &str, raw: &str) -> Result<u64, String> {
    let Some(part) = part.filter(|p| !p.is_empty()) else {
        return Err(format!("invalid semver (missing {label}): {raw}"));
    };
    part.parse::<u64>()
        .map_err(|_| format!("invalid semver ({label}): {raw}"))
}

/// Prefer a `.dmg` whose name contains `arch`, else one containing `universal`.
pub fn pick_dmg_asset(asset_names: &[(String, String)], arch: &str) -> Option<(String, String)> {
    let arch_lower = arch.to_ascii_lowercase();
    let dmgs: Vec<_> = asset_names
        .iter()
        .filter(|(name, _)| name.to_ascii_lowercase().ends_with(".dmg"))
        .collect();
    let by_arch = dmgs
        .iter()
        .find(|(name, _)| name.to_ascii_lowercase().contains(&arch_lower));
    if let Some((name, url)) = by_arch {
        return Some((name.clone(), url.clone()));
    }
    dmgs.iter()
        .find(|(name, _)| name.to_ascii_lowercase().contains("universal"))
        .map(|(name, url)| (name.clone(), url.clone()))
}

/// Only GitHub release asset hosts may be used for `download_update`.
pub fn is_allowed_download_url(url: &str) -> Result<(), String> {
    let trimmed = url.trim();
    let Some(rest) = trimmed
        .strip_prefix("https://")
        .or_else(|| trimmed.strip_prefix("HTTPS://"))
    else {
        return Err(
            "download URL must be https://github.com/… or a GitHub release asset CDN host".into(),
        );
    };
    let host = rest
        .split(['/', '?', '#'])
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    let allowed = host == "github.com"
        || host == "www.github.com"
        || host == "objects.githubusercontent.com"
        || host == "release-assets.githubusercontent.com"
        || host == "github-releases.githubusercontent.com"
        || (host.ends_with(".githubusercontent.com")
            && host != "githubusercontent.com"
            && !host.starts_with('.'));
    if allowed {
        Ok(())
    } else {
        Err(format!(
            "download URL host is not allowed: {host} (only github.com and GitHub release asset CDNs)"
        ))
    }
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(tag = "status", rename_all = "camelCase")]
pub enum UpdateCheckResult {
    #[serde(rename_all = "camelCase")]
    UpToDate {
        current: String,
        latest: String,
    },
    #[serde(rename_all = "camelCase")]
    Available {
        current: String,
        latest: String,
        notes: Option<String>,
        asset_name: String,
        asset_url: String,
        asset_digest: Option<String>,
    },
    #[serde(rename_all = "camelCase")]
    Unsupported {
        current: String,
        latest: String,
        release_url: String,
    },
    #[serde(rename_all = "camelCase")]
    Error {
        message: String,
    },
}

#[derive(Debug, Deserialize)]
struct GhRelease {
    tag_name: String,
    body: Option<String>,
    html_url: String,
    assets: Vec<GhAsset>,
}

#[derive(Debug, Deserialize)]
struct GhAsset {
    name: String,
    browser_download_url: String,
    digest: Option<String>,
}

/// Fetch GitHub latest release JSON via injectable HTTP (for tests).
pub async fn check_for_updates_with_fetch(
    current: &str,
    arch: &str,
    is_macos: bool,
    fetch_latest: impl std::future::Future<Output = Result<String, String>>,
) -> UpdateCheckResult {
    let body = match fetch_latest.await {
        Ok(body) => body,
        Err(message) => return UpdateCheckResult::Error { message },
    };
    let release: GhRelease = match serde_json::from_str(&body) {
        Ok(r) => r,
        Err(e) => {
            return UpdateCheckResult::Error {
                message: format!("failed to parse GitHub release JSON: {e}"),
            };
        }
    };

    let latest = normalize_tag(&release.tag_name).to_string();
    let current_norm = normalize_tag(current).to_string();
    let newer = match is_newer(&latest, &current_norm) {
        Ok(v) => v,
        Err(message) => return UpdateCheckResult::Error { message },
    };

    if !newer {
        return UpdateCheckResult::UpToDate {
            current: current_norm,
            latest,
        };
    }

    if !is_macos {
        return UpdateCheckResult::Unsupported {
            current: current_norm,
            latest,
            release_url: release.html_url,
        };
    }

    let pairs: Vec<(String, String)> = release
        .assets
        .iter()
        .map(|a| (a.name.clone(), a.browser_download_url.clone()))
        .collect();

    match pick_dmg_asset(&pairs, arch) {
        Some((asset_name, asset_url)) => {
            let asset_digest = release
                .assets
                .iter()
                .find(|a| a.name == asset_name)
                .and_then(|a| a.digest.clone());
            UpdateCheckResult::Available {
                current: current_norm,
                latest,
                notes: release.body.filter(|b| !b.trim().is_empty()),
                asset_name,
                asset_url,
                asset_digest,
            }
        }
        None => UpdateCheckResult::Error {
            message: format!(
                "No macOS build for this architecture ({arch}) in release {latest}"
            ),
        },
    }
}

fn api_http_client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .connect_timeout(HTTP_CONNECT_TIMEOUT)
        .timeout(HTTP_REQUEST_TIMEOUT)
        .build()
        .map_err(|e| format!("failed to build HTTP client: {e}"))
}

fn download_http_client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .connect_timeout(HTTP_CONNECT_TIMEOUT)
        .timeout(DOWNLOAD_TIMEOUT)
        .build()
        .map_err(|e| format!("failed to build HTTP client: {e}"))
}

fn to_hex_lower(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Verify file contents against a GitHub-style `sha256:<hex>` digest field.
pub fn verify_sha256(path: &Path, digest_field: &str) -> Result<(), String> {
    let Some(expected_hex) = digest_field.strip_prefix("sha256:") else {
        return Err(format!(
            "unsupported digest format (expected sha256:hex): {digest_field}"
        ));
    };
    if expected_hex.is_empty() {
        return Err("empty sha256 digest".into());
    }
    let bytes = std::fs::read(path).map_err(|e| format!("read {}: {e}", path.display()))?;
    let actual = to_hex_lower(&Sha256::digest(&bytes));
    if actual.eq_ignore_ascii_case(expected_hex) {
        Ok(())
    } else {
        Err(format!(
            "sha256 mismatch: expected {expected_hex}, got {actual}"
        ))
    }
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct DownloadUpdateResult {
    pub path: String,
}

#[derive(Debug, Clone, Serialize)]
struct DownloadProgress {
    received: u64,
    total: Option<u64>,
}

const DOWNLOAD_CANCELLED_MSG: &str = "download cancelled";

/// Shared cancel flag + current partial path for an in-flight update download.
pub struct DownloadCancelState {
    cancelled: AtomicBool,
    path: Mutex<Option<PathBuf>>,
}

impl DownloadCancelState {
    pub fn new() -> Self {
        Self {
            cancelled: AtomicBool::new(false),
            path: Mutex::new(None),
        }
    }

    fn begin(&self, path: PathBuf) {
        self.cancelled.store(false, Ordering::SeqCst);
        *self.path.lock() = Some(path);
    }

    fn clear(&self) {
        *self.path.lock() = None;
        self.cancelled.store(false, Ordering::SeqCst);
    }

    fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::SeqCst)
    }

    /// Mark cancelled and return the partial path (if any) for cleanup.
    pub fn request_cancel(&self) -> Option<PathBuf> {
        self.cancelled.store(true, Ordering::SeqCst);
        self.path.lock().clone()
    }
}

impl Default for DownloadCancelState {
    fn default() -> Self {
        Self::new()
    }
}

async fn fetch_github_latest(current_version: &str) -> Result<String, String> {
    let client = api_http_client()?;
    let response = client
        .get(RELEASES_LATEST_URL)
        .header("Accept", "application/vnd.github+json")
        .header("User-Agent", format!("Paiku/{current_version}"))
        .send()
        .await
        .map_err(|e| format!("GitHub Releases request failed: {e}"))?;
    if !response.status().is_success() {
        return Err(format!(
            "GitHub Releases returned HTTP {}",
            response.status()
        ));
    }
    response
        .text()
        .await
        .map_err(|e| format!("failed to read GitHub Releases body: {e}"))
}

/// Stream `asset_url` to a temp DMG, emit progress, optionally verify `asset_digest`.
#[tauri::command]
pub async fn download_update(
    app: AppHandle,
    cancel_state: State<'_, Arc<DownloadCancelState>>,
    asset_url: String,
    asset_digest: Option<String>,
) -> Result<DownloadUpdateResult, String> {
    is_allowed_download_url(&asset_url)?;
    let path = std::env::temp_dir().join(format!("paiku-update-{}.dmg", uuid::Uuid::new_v4()));
    cancel_state.begin(path.clone());
    let result = download_update_to_path(
        &asset_url,
        asset_digest.as_deref(),
        &path,
        cancel_state.inner().as_ref(),
        |received, total| {
            let _ = app.emit(
                DOWNLOAD_PROGRESS_EVENT,
                DownloadProgress { received, total },
            );
        },
    )
    .await;
    cancel_state.clear();
    result?;
    Ok(DownloadUpdateResult {
        path: path.to_string_lossy().into_owned(),
    })
}

/// Abort the in-flight download (if any) and delete the partial file.
#[tauri::command]
pub async fn cancel_download(
    cancel_state: State<'_, Arc<DownloadCancelState>>,
) -> Result<(), String> {
    if let Some(path) = cancel_state.request_cancel() {
        let _ = tokio::fs::remove_file(&path).await;
    }
    Ok(())
}

fn cleanup_partial(path: &Path) {
    let _ = std::fs::remove_file(path);
}

async fn wait_until_cancelled(cancel: &DownloadCancelState) {
    while !cancel.is_cancelled() {
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

async fn download_update_to_path(
    asset_url: &str,
    asset_digest: Option<&str>,
    path: &Path,
    cancel: &DownloadCancelState,
    mut on_progress: impl FnMut(u64, Option<u64>),
) -> Result<(), String> {
    if cancel.is_cancelled() {
        cleanup_partial(path);
        return Err(DOWNLOAD_CANCELLED_MSG.into());
    }

    let client = download_http_client()?;
    let response = tokio::select! {
        result = client
            .get(asset_url)
            .header(
                "User-Agent",
                format!("Paiku/{}", env!("CARGO_PKG_VERSION")),
            )
            .send() => {
            result.map_err(|e| format!("download request failed: {e}"))?
        }
        _ = wait_until_cancelled(cancel) => {
            cleanup_partial(path);
            return Err(DOWNLOAD_CANCELLED_MSG.into());
        }
    };
    if cancel.is_cancelled() {
        cleanup_partial(path);
        return Err(DOWNLOAD_CANCELLED_MSG.into());
    }
    if !response.status().is_success() {
        return Err(format!(
            "download returned HTTP {}",
            response.status()
        ));
    }

    let total = response.content_length();
    let mut file = tokio::fs::File::create(path)
        .await
        .map_err(|e| format!("create {}: {e}", path.display()))?;
    let mut received: u64 = 0;
    let mut stream = response.bytes_stream();

    loop {
        if cancel.is_cancelled() {
            drop(file);
            cleanup_partial(path);
            return Err(DOWNLOAD_CANCELLED_MSG.into());
        }
        let next = tokio::select! {
            chunk = stream.next() => chunk,
            _ = wait_until_cancelled(cancel) => {
                drop(file);
                cleanup_partial(path);
                return Err(DOWNLOAD_CANCELLED_MSG.into());
            }
        };
        let Some(chunk) = next else {
            break;
        };
        let chunk = match chunk {
            Ok(c) => c,
            Err(e) => {
                drop(file);
                cleanup_partial(path);
                return Err(format!("download stream error: {e}"));
            }
        };
        if let Err(e) = file.write_all(&chunk).await {
            drop(file);
            cleanup_partial(path);
            return Err(format!("write {}: {e}", path.display()));
        }
        received = received.saturating_add(chunk.len() as u64);
        on_progress(received, total);
    }

    if cancel.is_cancelled() {
        drop(file);
        cleanup_partial(path);
        return Err(DOWNLOAD_CANCELLED_MSG.into());
    }

    if let Err(e) = file.flush().await {
        drop(file);
        cleanup_partial(path);
        return Err(format!("flush {}: {e}", path.display()));
    }
    drop(file);

    if let Some(digest) = asset_digest.filter(|d| !d.trim().is_empty()) {
        if let Err(e) = verify_sha256(path, digest) {
            cleanup_partial(path);
            return Err(e);
        }
    }

    Ok(())
}

#[tauri::command]
pub async fn check_for_updates() -> UpdateCheckResult {
    let current = env!("CARGO_PKG_VERSION");
    check_for_updates_with_fetch(
        current,
        std::env::consts::ARCH,
        cfg!(target_os = "macos"),
        fetch_github_latest(current),
    )
    .await
}

const NOT_INSTALLED_APP_MSG: &str = "Paiku is not running from an installed .app bundle. Open the release page to install the update manually.";

/// Walk ancestors of `path` looking for a directory whose name ends in `.app`.
pub fn app_bundle_containing(path: &Path) -> Result<PathBuf, String> {
    for ancestor in path.ancestors() {
        if ancestor
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.ends_with(".app"))
        {
            return Ok(ancestor.to_path_buf());
        }
    }
    Err(NOT_INSTALLED_APP_MSG.into())
}

/// Resolve the running `.app` by walking up from `current_exe()`.
pub fn running_app_bundle() -> Result<PathBuf, String> {
    let exe = std::env::current_exe().map_err(|e| format!("cannot resolve current exe: {e}"))?;
    app_bundle_containing(&exe)
}

/// Parse mount point from `hdiutil attach` stdout (last `/…` field on a `/dev/…` line).
/// Kept for unit coverage; production install uses `-mountpoint` instead.
#[cfg(test)]
fn parse_hdiutil_mount_point(stdout: &str) -> Result<PathBuf, String> {
    for line in stdout.lines().rev() {
        let line = line.trim();
        if line.is_empty() || !line.starts_with("/dev/") {
            continue;
        }
        if let Some(mount) = line
            .split('\t')
            .map(str::trim)
            .filter(|s| s.starts_with('/') && !s.starts_with("/dev/"))
            .last()
        {
            return Ok(PathBuf::from(mount));
        }
        if let Some(mount) = line
            .split_whitespace()
            .filter(|s| s.starts_with('/') && !s.starts_with("/dev/"))
            .last()
        {
            return Ok(PathBuf::from(mount));
        }
    }
    Err(format!(
        "could not parse hdiutil mount point from output: {stdout}"
    ))
}

/// Shell script body for deferred macOS install after the current process exits.
/// Positional args: `$1` = pid to wait for, `$2` = DMG path, `$3` = destination `.app`.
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

# Wait until the running Paiku process is fully gone (avoids Launch Services
# reactivating the old instance, and avoids copying into a live bundle).
while kill -0 "$PID" 2>/dev/null; do
  sleep 0.2
done
sleep 0.5

MOUNT="$(mktemp -d "${TMPDIR:-/tmp}/paiku-dmg-mount.XXXXXX")"

hdiutil attach -nobrowse -readonly -mountpoint "$MOUNT" "$DMG"

# Do not glob `$MOUNT/*/…` — Tauri DMGs ship `Applications -> /Applications`,
# which would resolve to the already-installed app and make ditto a no-op.
SOURCE="$(find -P "$MOUNT" -maxdepth 2 -name 'Paiku.app' -type d -print -quit 2>/dev/null || true)"
if [ -z "$SOURCE" ]; then
  echo "Paiku.app not found under DMG mount $MOUNT" >&2
  ls -la "$MOUNT" >&2 || true
  exit 1
fi

# Rename-aware destination: Chit.app installs become Paiku.app beside it.
DEST="$APP"
case "$(basename "$APP")" in
  Chit.app)
    DEST="$(dirname "$APP")/Paiku.app"
    ;;
esac

rm -rf "$DEST"
ditto "$SOURCE" "$DEST"
xattr -dr com.apple.quarantine "$DEST" 2>/dev/null || true
if [ "$DEST" != "$APP" ] && [ -d "$APP" ]; then
  rm -rf "$APP"
fi
open -n "$DEST"
FINISHED_OK=1
"#
}

/// Argv passed to the deferred install script after the interpreter/script path:
/// `[pid, dmg_path, app_bundle]`.
pub fn deferred_install_argv(pid: u32, dmg: &Path, app_bundle: &Path) -> Vec<OsString> {
    vec![
        OsString::from(pid.to_string()),
        dmg.as_os_str().to_owned(),
        app_bundle.as_os_str().to_owned(),
    ]
}

/// Validate DMG + destination `.app` before spawning the post-exit helper.
pub fn validate_install_paths(dmg: &Path, app_bundle: &Path) -> Result<(), String> {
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

/// Spawn helper first, then persist restart state (so a failed spawn never leaves sticky state).
pub fn stage_deferred_install_restart(
    dmg: &Path,
    app_bundle: &Path,
    pid: u32,
    restart_path: &Path,
    restart: &RestartState,
    spawn_helper: impl FnOnce(u32, &Path, &Path) -> Result<(), String>,
) -> Result<(), String> {
    validate_install_paths(dmg, app_bundle)?;
    spawn_helper(pid, dmg, app_bundle)?;
    restart_state::save_restart_state(restart_path, restart)?;
    Ok(())
}

/// Write the helper script and spawn it detached (does not wait). Install runs after exit.
#[cfg(target_os = "macos")]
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
    // Helper redirects its own stdout/stderr to ~/.paiku/paiku-update-helper.log.
    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("failed to spawn deferred install helper: {e}"))?;
    Ok(())
}

/// Open a release URL in the system browser (unsupported platforms / manual download).
#[tauri::command]
pub async fn open_release_page(url: String) -> Result<(), String> {
    let trimmed = url.trim();
    if !(trimmed.starts_with("https://") || trimmed.starts_with("http://")) {
        return Err("release URL must be http(s)".into());
    }
    open_url_in_browser(trimmed)
}

fn open_url_in_browser(url: &str) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        Command::new("open")
            .arg(url)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("failed to open release page: {e}"))?;
        return Ok(());
    }
    #[cfg(target_os = "windows")]
    {
        Command::new("cmd")
            .args(["/C", "start", "", url])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("failed to open release page: {e}"))?;
        return Ok(());
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        Command::new("xdg-open")
            .arg(url)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("failed to open release page: {e}"))?;
        Ok(())
    }
}

/// Persist restart state, spawn a detached post-exit install helper, then exit.
/// The helper waits for this PID to die before mounting/ditto/`open -n`.
#[tauri::command]
pub async fn install_and_restart(
    app: AppHandle,
    dmg_path: String,
    restart: RestartState,
) -> Result<(), String> {
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (app, dmg_path, restart);
        return Err(
            "in-app install is only supported on macOS; open the release page instead".into(),
        );
    }

    #[cfg(target_os = "macos")]
    {
        let restart_path = restart_state::restart_state_path()?;
        let bundle = running_app_bundle()?;
        let dmg = PathBuf::from(&dmg_path);
        // Validate + spawn helper before saving restart state; save immediately before exit.
        stage_deferred_install_restart(
            &dmg,
            &bundle,
            std::process::id(),
            &restart_path,
            &restart,
            spawn_deferred_install_helper,
        )?;

        // Exit immediately so the helper can replace the bundle safely.
        // Do not ditto / open while this process is still alive.
        app.exit(0);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_strips_v_prefix() {
        assert_eq!(normalize_tag("v0.1.7"), "0.1.7");
        assert_eq!(normalize_tag("0.1.7"), "0.1.7");
    }

    #[test]
    fn is_newer_compares_semver() {
        assert_eq!(is_newer("0.1.7", "0.1.6").unwrap(), true);
        assert_eq!(is_newer("0.1.6", "0.1.6").unwrap(), false);
        assert_eq!(is_newer("0.1.5", "0.1.6").unwrap(), false);
    }

    #[test]
    fn pick_dmg_prefers_host_arch() {
        let assets = vec![
            ("Paiku_0.1.7_x86_64.dmg".into(), "http://x".into()),
            ("Paiku_0.1.7_aarch64.dmg".into(), "http://a".into()),
        ];
        let (name, url) = pick_dmg_asset(&assets, "aarch64").unwrap();
        assert_eq!(name, "Paiku_0.1.7_aarch64.dmg");
        assert_eq!(url, "http://a");
    }

    #[test]
    fn pick_dmg_matches_arch_case_insensitively() {
        let assets = vec![("Paiku_0.1.7_AARCH64.dmg".into(), "http://a".into())];
        let (name, _) = pick_dmg_asset(&assets, "aarch64").unwrap();
        assert_eq!(name, "Paiku_0.1.7_AARCH64.dmg");
    }

    #[test]
    fn allowed_download_urls_github_and_cdn_only() {
        assert!(is_allowed_download_url(
            "https://github.com/RecursiveTrail/personal-ai-context/releases/download/v1/a.dmg"
        )
        .is_ok());
        assert!(is_allowed_download_url(
            "https://objects.githubusercontent.com/github-production-release-asset-2e65be/123/a"
        )
        .is_ok());
        assert!(is_allowed_download_url(
            "https://release-assets.githubusercontent.com/github-production-release-asset/1"
        )
        .is_ok());
        let err = is_allowed_download_url("https://evil.example/a.dmg").unwrap_err();
        assert!(err.to_ascii_lowercase().contains("allowed"), "{err}");
        assert!(is_allowed_download_url("http://github.com/a.dmg").is_err());
        assert!(is_allowed_download_url("https://evil.com/https://github.com/x").is_err());
    }

    #[test]
    fn stage_deferred_install_saves_restart_only_after_spawn_ok() {
        let dir = tempfile::tempdir().unwrap();
        let dmg = dir.path().join("update.dmg");
        std::fs::write(&dmg, b"dmg").unwrap();
        let app = dir.path().join("Paiku.app");
        std::fs::create_dir_all(&app).unwrap();
        let restart_path = dir.path().join("paiku-restart.json");
        let restart = RestartState {
            version: 1,
            route: "/terminal".into(),
            terminals: vec![],
            active_index: 0,
            saved_at: "2026-12-06T00:00:00.000Z".into(),
        };

        let err = stage_deferred_install_restart(
            &dmg,
            &app,
            1,
            &restart_path,
            &restart,
            |_pid, _dmg, _app| Err("spawn failed".into()),
        )
        .unwrap_err();
        assert!(err.contains("spawn failed"), "{err}");
        assert!(
            !restart_path.exists(),
            "restart state must not be saved when spawn fails"
        );

        stage_deferred_install_restart(
            &dmg,
            &app,
            1,
            &restart_path,
            &restart,
            |_pid, _dmg, _app| Ok(()),
        )
        .unwrap();
        assert!(restart_path.exists(), "restart state saved after successful spawn");
    }

    #[test]
    fn pick_dmg_falls_back_to_universal() {
        let assets = vec![
            ("Paiku_0.1.7_x86_64.dmg".into(), "http://x".into()),
            ("Paiku_0.1.7_universal.dmg".into(), "http://u".into()),
        ];
        let (name, url) = pick_dmg_asset(&assets, "aarch64").unwrap();
        assert_eq!(name, "Paiku_0.1.7_universal.dmg");
        assert_eq!(url, "http://u");
    }

    #[test]
    fn normalize_strips_capital_v() {
        assert_eq!(normalize_tag("V0.2.0"), "0.2.0");
    }

    #[test]
    fn available_result_serializes_camel_case_fields() {
        let json = serde_json::to_value(UpdateCheckResult::Available {
            current: "0.1.7".into(),
            latest: "0.1.8".into(),
            notes: Some("hi".into()),
            asset_name: "Paiku_0.1.8_aarch64.dmg".into(),
            asset_url: "https://example.com/a.dmg".into(),
            asset_digest: Some("sha256:abc".into()),
        })
        .unwrap();
        assert_eq!(json["status"], "available");
        assert_eq!(json["assetUrl"], "https://example.com/a.dmg");
        assert_eq!(json["assetName"], "Paiku_0.1.8_aarch64.dmg");
        assert_eq!(json["assetDigest"], "sha256:abc");
        assert!(json.get("asset_url").is_none());
    }

    #[tokio::test]
    async fn check_maps_newer_macos_asset_to_available() {
        let json = r#"{
            "tag_name": "v0.1.7",
            "body": "notes here",
            "html_url": "https://github.com/RecursiveTrail/personal-ai-context/releases/tag/v0.1.7",
            "assets": [
                {
                    "name": "Paiku_0.1.7_aarch64.dmg",
                    "browser_download_url": "https://example.com/a.dmg",
                    "digest": "sha256:abc"
                }
            ]
        }"#;
        let result = check_for_updates_with_fetch(
            "0.1.6",
            "aarch64",
            true,
            async { Ok(json.to_string()) },
        )
        .await;
        assert_eq!(
            result,
            UpdateCheckResult::Available {
                current: "0.1.6".into(),
                latest: "0.1.7".into(),
                notes: Some("notes here".into()),
                asset_name: "Paiku_0.1.7_aarch64.dmg".into(),
                asset_url: "https://example.com/a.dmg".into(),
                asset_digest: Some("sha256:abc".into()),
            }
        );
    }

    #[tokio::test]
    async fn check_maps_same_version_to_up_to_date() {
        let json = r#"{
            "tag_name": "0.1.6",
            "body": null,
            "html_url": "https://example.com/r",
            "assets": []
        }"#;
        let result = check_for_updates_with_fetch(
            "0.1.6",
            "aarch64",
            true,
            async { Ok(json.to_string()) },
        )
        .await;
        assert_eq!(
            result,
            UpdateCheckResult::UpToDate {
                current: "0.1.6".into(),
                latest: "0.1.6".into(),
            }
        );
    }

    #[tokio::test]
    async fn check_maps_non_macos_newer_to_unsupported() {
        let json = r#"{
            "tag_name": "v0.2.0",
            "body": "",
            "html_url": "https://example.com/release",
            "assets": []
        }"#;
        let result = check_for_updates_with_fetch(
            "0.1.6",
            "x86_64",
            false,
            async { Ok(json.to_string()) },
        )
        .await;
        assert_eq!(
            result,
            UpdateCheckResult::Unsupported {
                current: "0.1.6".into(),
                latest: "0.2.0".into(),
                release_url: "https://example.com/release".into(),
            }
        );
    }

    #[tokio::test]
    async fn check_maps_fetch_error() {
        let result = check_for_updates_with_fetch(
            "0.1.6",
            "aarch64",
            true,
            async { Err("network down".into()) },
        )
        .await;
        assert_eq!(
            result,
            UpdateCheckResult::Error {
                message: "network down".into(),
            }
        );
    }

    #[test]
    fn verify_sha256_accepts_matching_digest() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("tiny.bin");
        std::fs::write(&path, b"hello").unwrap();
        // echo -n hello | shasum -a 256
        let digest = "sha256:2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824";
        assert!(verify_sha256(&path, digest).is_ok());
    }

    #[test]
    fn verify_sha256_rejects_mismatch() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("tiny.bin");
        std::fs::write(&path, b"hello").unwrap();
        let err = verify_sha256(
            &path,
            "sha256:0000000000000000000000000000000000000000000000000000000000000000",
        )
        .unwrap_err();
        assert!(err.contains("sha256 mismatch"), "{err}");
    }

    #[test]
    fn verify_sha256_rejects_bad_prefix() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("tiny.bin");
        std::fs::write(&path, b"hello").unwrap();
        let err = verify_sha256(&path, "md5:abc").unwrap_err();
        assert!(err.contains("unsupported digest"), "{err}");
    }

    #[test]
    fn app_bundle_containing_walks_up_to_dot_app() {
        let dir = tempfile::tempdir().unwrap();
        let bin = dir
            .path()
            .join("Foo.app")
            .join("Contents")
            .join("MacOS")
            .join("bin");
        std::fs::create_dir_all(bin.parent().unwrap()).unwrap();
        std::fs::write(&bin, b"x").unwrap();
        let bundle = app_bundle_containing(&bin).unwrap();
        assert_eq!(bundle, dir.path().join("Foo.app"));
    }

    #[test]
    fn app_bundle_containing_refuses_when_not_inside_app() {
        let dir = tempfile::tempdir().unwrap();
        let bin = dir.path().join("Contents").join("MacOS").join("bin");
        std::fs::create_dir_all(bin.parent().unwrap()).unwrap();
        std::fs::write(&bin, b"x").unwrap();
        let err = app_bundle_containing(&bin).unwrap_err();
        assert!(
            err.contains("release page") || err.to_ascii_lowercase().contains(".app"),
            "unexpected error: {err}"
        );
    }

    #[test]
    fn parse_hdiutil_mount_point_from_tab_line() {
        let stdout = "/dev/disk4s1\tApple_HFS\t/Volumes/Paiku 0.1.7\n";
        let mount = parse_hdiutil_mount_point(stdout).unwrap();
        assert_eq!(mount, PathBuf::from("/Volumes/Paiku 0.1.7"));
    }

    #[test]
    fn deferred_install_script_waits_then_installs_and_relaunches() {
        let script = deferred_install_script();
        assert!(script.contains("kill -0"), "must wait for PID exit: {script}");
        assert!(script.contains("hdiutil"), "must mount DMG: {script}");
        assert!(script.contains("ditto"), "must copy app: {script}");
        assert!(
            script.contains("com.apple.quarantine"),
            "must strip quarantine: {script}"
        );
        assert!(
            script.contains("open -n") || script.contains("open\" -n"),
            "must relaunch with open -n: {script}"
        );
        assert!(
            script.contains("paiku-update-helper.log"),
            "must log helper output: {script}"
        );
        assert!(
            script.contains("rm -f \"$DMG\""),
            "must remove downloaded DMG: {script}"
        );
        assert!(
            script.contains("osascript") || script.contains("display alert"),
            "must alert user on failure: {script}"
        );
        // Must not assume live-process in-place install ordering in the helper.
        let wait_at = script.find("while kill -0").expect("wait loop");
        let ditto_at = script.find("\nditto ").expect("ditto command");
        let open_at = script.find("\nopen -n ").expect("open -n command");
        assert!(wait_at < ditto_at, "wait must precede ditto");
        assert!(ditto_at < open_at, "ditto must precede open");
    }

    #[test]
    fn deferred_install_script_does_not_follow_dmg_applications_symlink() {
        // Tauri DMGs include `Applications -> /Applications`. A glob like
        // `$MOUNT/*/Paiku.app` resolves to the *installed* app and ditto fails
        // with "identical (not copied)" — the Chit→Paiku 0.2.0 upgrade bug.
        let script = deferred_install_script();
        assert!(
            !script.contains("\"$MOUNT\"/*/"),
            "must not glob through DMG Applications symlink: {script}"
        );
        assert!(
            script.contains("find -P"),
            "must locate .app without following symlinks: {script}"
        );
    }

    #[test]
    fn deferred_install_argv_passes_pid_dmg_and_bundle() {
        let dmg = PathBuf::from("/tmp/Paiku_0.1.8_aarch64.dmg");
        let app = PathBuf::from("/Applications/Paiku.app");
        let argv = deferred_install_argv(4242, &dmg, &app);
        assert_eq!(argv.len(), 3);
        assert_eq!(argv[0], "4242");
        assert_eq!(argv[1], dmg.as_os_str());
        assert_eq!(argv[2], app.as_os_str());
    }

    #[test]
    fn cancel_state_request_cancel_exposes_partial_path() {
        let state = DownloadCancelState::new();
        let path = PathBuf::from("/tmp/paiku-update-test.dmg");
        state.begin(path.clone());
        assert!(!state.is_cancelled());
        let cancelled_path = state.request_cancel();
        assert!(state.is_cancelled());
        assert_eq!(cancelled_path, Some(path));
        state.clear();
        assert!(!state.is_cancelled());
        assert!(state.request_cancel().is_none());
    }

    #[tokio::test]
    async fn download_cancel_aborts_and_removes_partial() {
        use axum::{routing::get, Router};
        use tokio::net::TcpListener;
        use tokio::sync::oneshot;

        let (release_tx, release_rx) = oneshot::channel::<()>();
        let release_rx = Arc::new(tokio::sync::Mutex::new(Some(release_rx)));
        let (accepted_tx, accepted_rx) = oneshot::channel::<()>();
        let accepted_tx = Arc::new(tokio::sync::Mutex::new(Some(accepted_tx)));

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let app = Router::new().route(
            "/slow.dmg",
            get({
                let release_rx = Arc::clone(&release_rx);
                let accepted_tx = Arc::clone(&accepted_tx);
                move || {
                    let release_rx = Arc::clone(&release_rx);
                    let accepted_tx = Arc::clone(&accepted_tx);
                    async move {
                        if let Some(tx) = accepted_tx.lock().await.take() {
                            let _ = tx.send(());
                        }
                        if let Some(rx) = release_rx.lock().await.take() {
                            let _ = rx.await;
                        }
                        "never-sent-body"
                    }
                }
            }),
        );
        tokio::spawn(async move {
            axum::serve(listener, app).await.unwrap();
        });

        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("partial.dmg");
        std::fs::write(&path, b"partial").unwrap();
        let cancel = Arc::new(DownloadCancelState::new());
        cancel.begin(path.clone());

        let url = format!("http://{addr}/slow.dmg");
        let download = tokio::spawn({
            let path = path.clone();
            let cancel = Arc::clone(&cancel);
            async move { download_update_to_path(&url, None, &path, &cancel, |_, _| {}).await }
        });

        accepted_rx.await.unwrap();
        let cancelled_path = cancel.request_cancel();
        assert_eq!(cancelled_path.as_deref(), Some(path.as_path()));
        // Mirror cancel_download command cleanup.
        let _ = tokio::fs::remove_file(&path).await;

        let err = download.await.unwrap().unwrap_err();
        assert!(err.contains("cancel"), "{err}");
        assert!(!path.exists(), "partial file should be removed");
        drop(release_tx);
    }
}
