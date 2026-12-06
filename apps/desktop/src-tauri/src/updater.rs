//! GitHub Releases update check: semver compare, DMG asset pick, download, digest verify,
//! and macOS DMG install + relaunch.

use crate::restart_state::{self, RestartState};
use futures::StreamExt;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;
use tauri::{AppHandle, Emitter};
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
    let dmgs: Vec<_> = asset_names
        .iter()
        .filter(|(name, _)| name.to_ascii_lowercase().ends_with(".dmg"))
        .collect();
    let by_arch = dmgs.iter().find(|(name, _)| name.contains(arch));
    if let Some((name, url)) = by_arch {
        return Some((name.clone(), url.clone()));
    }
    dmgs.iter()
        .find(|(name, _)| name.to_ascii_lowercase().contains("universal"))
        .map(|(name, url)| (name.clone(), url.clone()))
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(tag = "status", rename_all = "camelCase")]
pub enum UpdateCheckResult {
    UpToDate {
        current: String,
        latest: String,
    },
    Available {
        current: String,
        latest: String,
        notes: Option<String>,
        asset_name: String,
        asset_url: String,
        asset_digest: Option<String>,
    },
    Unsupported {
        current: String,
        latest: String,
        release_url: String,
    },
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

async fn fetch_github_latest(current_version: &str) -> Result<String, String> {
    let client = api_http_client()?;
    let response = client
        .get(RELEASES_LATEST_URL)
        .header("Accept", "application/vnd.github+json")
        .header("User-Agent", format!("Chit/{current_version}"))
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
    asset_url: String,
    asset_digest: Option<String>,
) -> Result<DownloadUpdateResult, String> {
    let path = std::env::temp_dir().join(format!("chit-update-{}.dmg", uuid::Uuid::new_v4()));
    download_update_to_path(&app, &asset_url, asset_digest.as_deref(), &path).await?;
    Ok(DownloadUpdateResult {
        path: path.to_string_lossy().into_owned(),
    })
}

async fn download_update_to_path(
    app: &AppHandle,
    asset_url: &str,
    asset_digest: Option<&str>,
    path: &Path,
) -> Result<(), String> {
    let client = download_http_client()?;
    let response = client
        .get(asset_url)
        .header(
            "User-Agent",
            format!("Chit/{}", env!("CARGO_PKG_VERSION")),
        )
        .send()
        .await
        .map_err(|e| format!("download request failed: {e}"))?;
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

    let cleanup = |path: &Path| {
        let _ = std::fs::remove_file(path);
    };

    while let Some(chunk) = stream.next().await {
        let chunk = match chunk {
            Ok(c) => c,
            Err(e) => {
                cleanup(path);
                return Err(format!("download stream error: {e}"));
            }
        };
        if let Err(e) = file.write_all(&chunk).await {
            cleanup(path);
            return Err(format!("write {}: {e}", path.display()));
        }
        received = received.saturating_add(chunk.len() as u64);
        let _ = app.emit(
            DOWNLOAD_PROGRESS_EVENT,
            DownloadProgress { received, total },
        );
    }

    if let Err(e) = file.flush().await {
        cleanup(path);
        return Err(format!("flush {}: {e}", path.display()));
    }
    drop(file);

    if let Some(digest) = asset_digest.filter(|d| !d.trim().is_empty()) {
        if let Err(e) = verify_sha256(path, digest) {
            cleanup(path);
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

const NOT_INSTALLED_APP_MSG: &str = "Chit is not running from an installed .app bundle. Open the release page to install the update manually.";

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

/// Shallow search for `Chit.app` under a DMG mount point.
fn find_chit_app_in_mount(mount: &Path) -> Result<PathBuf, String> {
    let direct = mount.join("Chit.app");
    if direct.is_dir() {
        return Ok(direct);
    }
    let entries = std::fs::read_dir(mount)
        .map_err(|e| format!("read mount {}: {e}", mount.display()))?;
    for entry in entries {
        let entry = entry.map_err(|e| format!("read mount entry: {e}"))?;
        let path = entry.path();
        if path
            .file_name()
            .and_then(|n| n.to_str())
            == Some("Chit.app")
            && path.is_dir()
        {
            return Ok(path);
        }
        if path.is_dir() {
            let nested = path.join("Chit.app");
            if nested.is_dir() {
                return Ok(nested);
            }
        }
    }
    Err(format!(
        "Chit.app not found under DMG mount {}",
        mount.display()
    ))
}

fn hdiutil_detach(mount: &Path) {
    let _ = Command::new("hdiutil")
        .args(["detach", "-quiet"])
        .arg(mount)
        .status();
}

/// Mount `dmg`, copy `Chit.app` over `app_bundle` with `ditto`, then detach.
#[cfg(target_os = "macos")]
pub fn install_dmg_over_app(dmg: &Path, app_bundle: &Path) -> Result<(), String> {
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

    // Known empty mountpoint so we can always detach without parsing stdout.
    let mount = std::env::temp_dir().join(format!("chit-dmg-mount-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir(&mount).map_err(|e| format!("create {}: {e}", mount.display()))?;

    let output = Command::new("hdiutil")
        .args(["attach", "-nobrowse", "-readonly", "-mountpoint"])
        .arg(&mount)
        .arg(dmg)
        .output()
        .map_err(|e| {
            let _ = std::fs::remove_dir(&mount);
            format!("hdiutil attach failed to start: {e}")
        })?;
    if !output.status.success() {
        let _ = std::fs::remove_dir(&mount);
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!("hdiutil attach failed: {stderr}"));
    }

    let result = (|| {
        let source = find_chit_app_in_mount(&mount)?;
        let status = Command::new("ditto")
            .arg(&source)
            .arg(app_bundle)
            .status()
            .map_err(|e| format!("ditto failed to start: {e}"))?;
        if !status.success() {
            return Err(format!(
                "ditto failed copying {} → {}",
                source.display(),
                app_bundle.display()
            ));
        }
        Ok(())
    })();

    hdiutil_detach(&mount);
    let _ = std::fs::remove_dir(&mount);
    result
}

#[cfg(not(target_os = "macos"))]
pub fn install_dmg_over_app(_dmg: &Path, _app_bundle: &Path) -> Result<(), String> {
    Err("in-app install is only supported on macOS; open the release page instead".into())
}

/// Persist restart state, replace the running `.app` from `dmg_path`, relaunch, exit.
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
        restart_state::save_restart_state(&restart_path, &restart)?;

        let bundle = running_app_bundle()?;
        install_dmg_over_app(Path::new(&dmg_path), &bundle)?;

        Command::new("open")
            .arg(&bundle)
            .spawn()
            .map_err(|e| format!("failed to relaunch {}: {e}", bundle.display()))?;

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
            ("Chit_0.1.7_x86_64.dmg".into(), "http://x".into()),
            ("Chit_0.1.7_aarch64.dmg".into(), "http://a".into()),
        ];
        let (name, url) = pick_dmg_asset(&assets, "aarch64").unwrap();
        assert_eq!(name, "Chit_0.1.7_aarch64.dmg");
        assert_eq!(url, "http://a");
    }

    #[test]
    fn pick_dmg_falls_back_to_universal() {
        let assets = vec![
            ("Chit_0.1.7_x86_64.dmg".into(), "http://x".into()),
            ("Chit_0.1.7_universal.dmg".into(), "http://u".into()),
        ];
        let (name, url) = pick_dmg_asset(&assets, "aarch64").unwrap();
        assert_eq!(name, "Chit_0.1.7_universal.dmg");
        assert_eq!(url, "http://u");
    }

    #[test]
    fn normalize_strips_capital_v() {
        assert_eq!(normalize_tag("V0.2.0"), "0.2.0");
    }

    #[tokio::test]
    async fn check_maps_newer_macos_asset_to_available() {
        let json = r#"{
            "tag_name": "v0.1.7",
            "body": "notes here",
            "html_url": "https://github.com/RecursiveTrail/personal-ai-context/releases/tag/v0.1.7",
            "assets": [
                {
                    "name": "Chit_0.1.7_aarch64.dmg",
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
                asset_name: "Chit_0.1.7_aarch64.dmg".into(),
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
        let stdout = "/dev/disk4s1\tApple_HFS\t/Volumes/Chit 0.1.7\n";
        let mount = parse_hdiutil_mount_point(stdout).unwrap();
        assert_eq!(mount, PathBuf::from("/Volumes/Chit 0.1.7"));
    }
}
