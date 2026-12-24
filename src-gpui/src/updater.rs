//! Self-update from this project's GitHub Releases.
//!
//! The app asks GitHub for the latest release, downloads its `Setup.exe`, checks the file against
//! the SHA-256 GitHub publishes for it, and runs it. Nothing is downloaded or installed until the
//! user presses the button. All functions here block; call them off the UI thread.

use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use serde::Deserialize;
use sha2::{Digest as _, Sha256};

const REPO_URL: &str = "https://github.com/windowsedd/moondrop-hub-desktop";
const LATEST_RELEASE_API: &str =
    "https://api.github.com/repos/windowsedd/moondrop-hub-desktop/releases/latest";
pub const DOWNLOAD_PAGE: &str =
    "https://github.com/windowsedd/moondrop-hub-desktop/releases/latest";
pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Refuses absurd downloads; the installer is around 15 MB.
const MAX_INSTALLER_BYTES: u64 = 200 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Installer {
    file_name: String,
    url: String,
    sha256: String,
    pub size: u64,
}

/// A release newer than the running app.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    pub version: String,
    /// `None` when the release has no installer this app can verify.
    pub installer: Option<Installer>,
}

#[derive(Deserialize)]
struct ApiRelease {
    tag_name: String,
    #[serde(default)]
    assets: Vec<ApiAsset>,
}

#[derive(Deserialize)]
struct ApiAsset {
    name: String,
    size: u64,
    browser_download_url: String,
    digest: Option<String>,
}

fn parse_version(text: &str) -> Option<(u64, u64, u64)> {
    let mut parts = text.trim().trim_start_matches('v').split('.');
    let mut next = || parts.next()?.parse().ok();
    let version = (next()?, next()?, next()?);
    parts.next().is_none().then_some(version)
}

/// Returns the release described by GitHub's JSON when it is newer than `current`.
fn parse_newer_release(json: &str, current: &str) -> Result<Option<Release>, String> {
    let release: ApiRelease = serde_json::from_str(json).map_err(|e| e.to_string())?;
    let latest = parse_version(&release.tag_name)
        .ok_or_else(|| format!("unexpected version {:?}", release.tag_name))?;
    let running = parse_version(current).ok_or_else(|| format!("bad version {current:?}"))?;
    if latest <= running {
        return Ok(None);
    }
    let version = format!("{}.{}.{}", latest.0, latest.1, latest.2);
    // Must match OutputBaseFilename in installer\moondrop-hub.iss.
    let file_name = format!("MOONDROP-Hub-Desktop-{version}-Setup.exe");
    let installer = release
        .assets
        .into_iter()
        .find(|asset| asset.name == file_name)
        .and_then(|asset| {
            let sha256 = asset.digest?.strip_prefix("sha256:")?.to_ascii_lowercase();
            let trusted = sha256.len() == 64
                && sha256.bytes().all(|b| b.is_ascii_hexdigit())
                && asset.size > 0
                && asset.size <= MAX_INSTALLER_BYTES
                && asset
                    .browser_download_url
                    .starts_with(&format!("{REPO_URL}/releases/download/"));
            trusted.then_some(Installer {
                file_name,
                url: asset.browser_download_url,
                sha256,
                size: asset.size,
            })
        });
    Ok(Some(Release { version, installer }))
}

fn http_agent(timeout: Duration) -> ureq::Agent {
    let tls = ureq::tls::TlsConfig::builder()
        .provider(ureq::tls::TlsProvider::NativeTls)
        .root_certs(ureq::tls::RootCerts::PlatformVerifier)
        .build();
    ureq::Agent::config_builder()
        .tls_config(tls)
        .https_only(true)
        .user_agent(concat!("moondrop-hub-desktop/", env!("CARGO_PKG_VERSION")))
        .timeout_global(Some(timeout))
        .build()
        .into()
}

/// Asks GitHub whether a newer version exists.
pub fn check() -> Result<Option<Release>, String> {
    let response = http_agent(Duration::from_secs(15))
        .get(LATEST_RELEASE_API)
        .header("Accept", "application/vnd.github+json")
        .call();
    let mut response = match response {
        // No release published yet.
        Err(ureq::Error::StatusCode(404)) => return Ok(None),
        other => other.map_err(|e| e.to_string())?,
    };
    let body = response
        .body_mut()
        .read_to_string()
        .map_err(|e| e.to_string())?;
    parse_newer_release(&body, CURRENT_VERSION)
}

/// Copies exactly `size` bytes into `target` and fails unless their SHA-256 matches.
fn write_verified(
    mut source: impl Read,
    target: &Path,
    size: u64,
    sha256: &str,
    progress: &AtomicU64,
) -> Result<(), String> {
    let mut file = File::create(target).map_err(|e| e.to_string())?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; 64 * 1024];
    let mut written = 0u64;
    loop {
        let count = source.read(&mut buffer).map_err(|e| e.to_string())?;
        if count == 0 {
            break;
        }
        written += count as u64;
        if written > size {
            return Err("the download is larger than expected".into());
        }
        hasher.update(&buffer[..count]);
        file.write_all(&buffer[..count])
            .map_err(|e| e.to_string())?;
        progress.store(written, Ordering::Relaxed);
    }
    file.sync_all().map_err(|e| e.to_string())?;
    let actual: String = hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    if written != size || actual != sha256 {
        return Err("the download is damaged (checksum mismatch)".into());
    }
    Ok(())
}

/// Downloads the installer and returns its path once it has been verified. `progress` counts
/// the bytes received so far.
pub fn download(installer: &Installer, progress: &AtomicU64) -> Result<PathBuf, String> {
    let dir = std::env::temp_dir().join("moondrop-hub-update");
    // Leftovers of an earlier update.
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let target = dir.join(&installer.file_name);

    let mut response = http_agent(Duration::from_secs(15 * 60))
        .get(&installer.url)
        .call()
        .map_err(|e| e.to_string())?;
    let result = write_verified(
        response.body_mut().as_reader(),
        &target,
        installer.size,
        &installer.sha256,
        progress,
    );
    if result.is_err() {
        // Never leave an unverified installer behind.
        let _ = std::fs::remove_dir_all(&dir);
    }
    result.map(|()| target)
}

/// Starts the installer, which waits for this app to close, replaces it, and opens it again.
pub fn launch_installer(path: &Path) -> Result<(), String> {
    std::process::Command::new(path)
        .args(["/SILENT", "/SUPPRESSMSGBOXES", "/NORESTART", "/RELAUNCH=1"])
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// `true` when this copy was put here by the installer. A portable exe is not replaced; the
/// user is sent to the download page instead.
pub fn is_installed_copy() -> bool {
    std::env::current_exe()
        .ok()
        .and_then(|exe| Some(exe.parent()?.join("unins000.exe").is_file()))
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    const HASH: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"; // "abc"

    fn release_json(tag: &str, name: &str, digest: &str, url: &str) -> String {
        format!(
            r#"{{"tag_name":"{tag}","assets":[{{"name":"{name}","size":3,"digest":{digest},"browser_download_url":"{url}"}}]}}"#
        )
    }

    fn good_url() -> String {
        format!("{REPO_URL}/releases/download/v2.1.0/setup")
    }

    #[test]
    fn only_newer_versions_are_offered() {
        for (tag, newer) in [
            ("v1.0.0", false),
            ("v2.0.0", false),
            ("2.0.1", true),
            ("v2.10.0", true),
            ("v10.0.0", true),
        ] {
            let json = format!(r#"{{"tag_name":"{tag}"}}"#);
            let found = parse_newer_release(&json, "2.0.0").unwrap();
            assert_eq!(found.is_some(), newer, "{tag}");
        }
        assert!(parse_newer_release(r#"{"tag_name":"nightly"}"#, "2.0.0").is_err());
        assert!(parse_newer_release("<html>", "2.0.0").is_err());
    }

    #[test]
    fn installer_needs_the_right_name_checksum_and_origin() {
        let name = "MOONDROP-Hub-Desktop-2.1.0-Setup.exe";
        let digest = format!("\"sha256:{HASH}\"");
        let installer = |name: &str, digest: &str, url: &str| {
            parse_newer_release(&release_json("v2.1.0", name, digest, url), "2.0.0")
                .unwrap()
                .unwrap()
                .installer
        };
        assert_eq!(installer(name, &digest, &good_url()).unwrap().sha256, HASH);
        assert!(installer("Other.exe", &digest, &good_url()).is_none());
        assert!(installer(name, "null", &good_url()).is_none());
        assert!(installer(name, "\"sha256:abc\"", &good_url()).is_none());
        assert!(installer(name, &digest, "https://example.com/setup.exe").is_none());
    }

    #[test]
    fn damaged_or_oversized_downloads_are_rejected() {
        let dir = std::env::temp_dir().join(format!("moondrop_updater_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let target = dir.join("setup.exe");
        let progress = AtomicU64::new(0);
        assert!(write_verified(&b"abc"[..], &target, 3, HASH, &progress).is_ok());
        assert_eq!(progress.load(Ordering::Relaxed), 3);
        assert!(write_verified(&b"abd"[..], &target, 3, HASH, &progress).is_err());
        assert!(write_verified(&b"ab"[..], &target, 3, HASH, &progress).is_err());
        assert!(write_verified(&b"abcd"[..], &target, 3, HASH, &progress).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Talks to GitHub: `cargo test -- --ignored live_check`.
    #[test]
    #[ignore = "needs network access"]
    fn live_check_reads_the_latest_release() {
        check().expect("GitHub answers");
    }
}
