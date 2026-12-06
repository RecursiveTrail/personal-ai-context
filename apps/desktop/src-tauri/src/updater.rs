//! GitHub Releases update check: semver compare, DMG asset pick, and latest API.

use serde::{Deserialize, Serialize};

const RELEASES_LATEST_URL: &str =
    "https://api.github.com/repos/RecursiveTrail/personal-ai-context/releases/latest";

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

async fn fetch_github_latest(current_version: &str) -> Result<String, String> {
    let client = reqwest::Client::new();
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
}
