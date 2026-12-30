mod platform;
mod tv_apk;
mod version;

pub use platform::is_installed_mode;
pub use tv_apk::{cached_tv_apk_path, download_tv_apk_to_cache};
pub use version::is_newer_version;

use crate::models::{UiEvent, UpdateInfo};
use crate::state::AppState;
use anyhow::{anyhow, Result};
use futures_util::StreamExt;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::path::PathBuf;
use tokio::io::AsyncWriteExt;

pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
pub(super) const GITHUB_RELEASES_API: &str =
    "https://api.github.com/repos/tammam2/LanGuard/releases?per_page=15";

#[derive(Deserialize)]
pub(super) struct GhRelease {
    #[allow(dead_code)]
    tag_name: String,
    html_url: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    assets: Vec<GhAsset>,
}

#[derive(Deserialize)]
pub(super) struct GhAsset {
    pub(super) name: String,
    pub(super) browser_download_url: String,
}

pub(super) fn build_http_client(timeout_secs: Option<u64>) -> Result<reqwest::Client> {
    let mut builder = reqwest::Client::builder().user_agent(format!("LanGuard/{}", APP_VERSION));
    if let Some(secs) = timeout_secs {
        builder = builder.timeout(std::time::Duration::from_secs(secs));
    }
    Ok(builder.build()?)
}

pub(super) fn select_release_asset<'a>(
    releases: &'a [GhRelease],
    mut choose: impl FnMut(&'a [GhAsset]) -> Option<&'a GhAsset>,
) -> Option<(&'a GhRelease, &'a GhAsset, String, (u64, u64, u64))> {
    let mut best: Option<(&'a GhRelease, &'a GhAsset, String, (u64, u64, u64))> = None;

    for rel in releases.iter().filter(|r| !r.draft && !r.prerelease) {
        let Some(asset) = choose(&rel.assets) else {
            continue;
        };
        let Some(asset_ver) = version::extract_version_from_filename(&asset.name) else {
            continue;
        };
        let sem = version::parse_semver(&asset_ver);
        let replace = match &best {
            None => true,
            Some((_, _, _, prev_sem)) => sem > *prev_sem,
        };
        if replace {
            best = Some((rel, asset, asset_ver, sem));
        }
    }

    best
}

fn select_windows_asset(assets: &[GhAsset], want_setup: bool) -> Option<&GhAsset> {
    let setup_asset = assets.iter().find(|a| {
        let l = a.name.to_lowercase();
        l.contains("languard-windows-v") && l.ends_with("-setup.exe")
    });
    let portable_asset = assets.iter().find(|a| {
        let l = a.name.to_lowercase();
        l.contains("languard-windows-v") && l.ends_with(".exe") && !l.ends_with("-setup.exe")
    });
    if want_setup {
        setup_asset.or(portable_asset)
    } else {
        portable_asset.or(setup_asset)
    }
}

async fn fail_check(state: &AppState, msg: String, silent: bool) -> anyhow::Error {
    let mut s = state.inner.write().await;
    s.update.checking = false;
    if !silent {
        s.update.error = Some(msg.clone());
        s.update.status_msg = None;
    }
    drop(s);
    state.emit_ui(UiEvent::StateChanged);
    anyhow!(msg)
}

async fn fail_download(state: &AppState, msg: String) -> anyhow::Error {
    let mut s = state.inner.write().await;
    s.update.downloading = false;
    s.update.error = Some(msg.clone());
    s.update.status_msg = None;
    drop(s);
    state.emit_ui(UiEvent::StateChanged);
    anyhow!(msg)
}

async fn fetch_expected_sha256(asset_name: &str) -> Result<String> {
    let client = build_http_client(Some(15))?;
    let resp = client.get(GITHUB_RELEASES_API).send().await?;
    if !resp.status().is_success() {
        return Err(anyhow!("Could not fetch release checksums (HTTP {})", resp.status()));
    }
    let releases: Vec<GhRelease> = resp.json().await?;
    let sums_url = releases
        .iter()
        .filter(|r| !r.draft && !r.prerelease)
        .find(|r| r.assets.iter().any(|a| a.name.eq_ignore_ascii_case(asset_name)))
        .and_then(|r| r.assets.iter().find(|a| a.name.eq_ignore_ascii_case("SHA256SUMS.txt")))
        .map(|a| a.browser_download_url.clone())
        .ok_or_else(|| anyhow!("Release is missing SHA256SUMS.txt; update aborted."))?;

    let sums_resp = client.get(&sums_url).send().await?;
    if !sums_resp.status().is_success() {
        return Err(anyhow!("Failed to download SHA256SUMS.txt (HTTP {})", sums_resp.status()));
    }
    let sums_text = sums_resp.text().await?;
    version::parse_sha256_for_asset(&sums_text, asset_name)
        .ok_or_else(|| anyhow!("SHA256SUMS.txt has no checksum entry for '{}'.", asset_name))
}

fn sha256_hex_from_hasher(hasher: Sha256) -> String {
    let digest = hasher.finalize();
    let mut out = String::with_capacity(64);
    for b in digest {
        out.push_str(&format!("{:02x}", b));
    }
    out
}

pub async fn check_for_updates(state: &AppState, silent: bool) -> Result<Option<UpdateInfo>> {
    {
        let mut s = state.inner.write().await;
        s.update.checking = true;
        s.update.error = None;
        if !silent {
            s.update.status_msg = Some("Checking for updates...".to_string());
        }
    }
    state.emit_ui(UiEvent::StateChanged);

    let client = match build_http_client(Some(12)) {
        Ok(c) => c,
        Err(e) => return Err(fail_check(state, format!("Update check failed: {}", e), silent).await),
    };

    let resp = match client.get(GITHUB_RELEASES_API).send().await {
        Ok(r) => r,
        Err(e) => return Err(fail_check(state, format!("Update check failed: {}", e), silent).await),
    };

    if !resp.status().is_success() {
        let code = resp.status();
        let msg = if code.as_u16() == 404 {
            "HTTP 404: Repo is private or no release published yet.".to_string()
        } else {
            format!("GitHub API returned HTTP {}", code)
        };
        return Err(fail_check(state, msg, silent).await);
    }

    let releases: Vec<GhRelease> = match resp.json().await {
        Ok(r) => r,
        Err(e) => return Err(fail_check(state, format!("Invalid update response: {}", e), silent).await),
    };
    let want_setup = is_installed_mode();

    let info = select_release_asset(&releases, |assets| select_windows_asset(assets, want_setup))
        .and_then(|(rel, asset, asset_ver, _)| {
            if !is_newer_version(&asset_ver, APP_VERSION) {
                return None;
            }
            Some(UpdateInfo {
                version: asset_ver,
                download_url: asset.browser_download_url.clone(),
                asset_name: asset.name.clone(),
                release_notes: rel.body.clone().unwrap_or_default().chars().take(240).collect(),
                html_url: rel.html_url.clone(),
            })
        });

    let Some(info) = info else {
        let mut s = state.inner.write().await;
        s.update.checking = false;
        s.update.available = None;
        if !silent {
            s.update.status_msg = Some(format!("You are up to date (v{}).", APP_VERSION));
        }
        drop(s);
        state.emit_ui(UiEvent::StateChanged);
        return Ok(None);
    };

    {
        let mut s = state.inner.write().await;
        s.update.checking = false;
        s.update.available = Some(info.clone());
        s.update.status_msg = Some(format!("Update v{} available!", info.version));
    }
    state.emit_ui(UiEvent::StateChanged);
    Ok(Some(info))
}

pub async fn download_and_install_update(state: &AppState) -> Result<()> {
    let info = {
        let s = state.inner.read().await;
        s.update.available.clone()
    }
    .ok_or_else(|| anyhow!("No update available to download"))?;

    {
        let mut s = state.inner.write().await;
        s.update.downloading = true;
        s.update.progress_pct = 0;
        s.update.error = None;
        s.update.status_msg = Some(format!("Verifying release checksum for {}...", info.asset_name));
    }
    state.emit_ui(UiEvent::StateChanged);

    let expected_sha256 = match fetch_expected_sha256(&info.asset_name).await {
        Ok(h) => h,
        Err(e) => return Err(fail_download(state, e.to_string()).await),
    };

    {
        let mut s = state.inner.write().await;
        s.update.status_msg = Some(format!("Downloading {}...", info.asset_name));
    }
    state.emit_ui(UiEvent::StateChanged);

    let client = match build_http_client(None) {
        Ok(c) => c,
        Err(e) => return Err(fail_download(state, format!("Download failed: {}", e)).await),
    };
    let resp = match client.get(&info.download_url).send().await {
        Ok(r) => r,
        Err(e) => return Err(fail_download(state, format!("Download failed: {}", e)).await),
    };
    if !resp.status().is_success() {
        return Err(fail_download(state, format!("Download failed (HTTP {})", resp.status())).await);
    }

    let total = resp.content_length().unwrap_or(0);
    let update_dir = dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("LanGuard")
        .join("update");
    if let Err(e) = std::fs::create_dir_all(&update_dir) {
        return Err(fail_download(state, format!("Failed to prepare update dir: {}", e)).await);
    }

    let is_setup = info.asset_name.to_lowercase().ends_with("-setup.exe");
    let target_file = if is_setup {
        update_dir.join(&info.asset_name)
    } else {
        update_dir.join("LanGuard_new.exe")
    };

    let stream_res: Result<String> = async {
        let mut file = tokio::fs::File::create(&target_file).await?;
        let mut stream = resp.bytes_stream();
        let mut hasher = Sha256::new();
        let mut downloaded: u64 = 0;
        let mut last_pct: u8 = 0;

        while let Some(chunk) = stream.next().await {
            let bytes = chunk?;
            hasher.update(&bytes);
            file.write_all(&bytes).await?;
            downloaded += bytes.len() as u64;
            if total > 0 {
                let pct = ((downloaded * 100) / total).min(100) as u8;
                if pct != last_pct {
                    last_pct = pct;
                    let mut s = state.inner.write().await;
                    s.update.progress_pct = pct;
                    s.update.status_msg =
                        Some(format!("Downloading {} ({}%)...", info.asset_name, pct));
                    drop(s);
                    state.emit_ui(UiEvent::StateChanged);
                }
            }
        }
        file.flush().await?;
        drop(file);
        Ok(sha256_hex_from_hasher(hasher))
    }
    .await;

    let actual_sha256 = match stream_res {
        Ok(h) => h,
        Err(e) => {
            let _ = std::fs::remove_file(&target_file);
            return Err(fail_download(state, format!("Download failed: {}", e)).await);
        }
    };

    if !actual_sha256.eq_ignore_ascii_case(&expected_sha256) {
        let _ = std::fs::remove_file(&target_file);
        return Err(
            fail_download(
                state,
                "Update verification failed: SHA-256 checksum mismatch.".to_string(),
            )
            .await,
        );
    }

    {
        let mut s = state.inner.write().await;
        s.update.downloading = false;
        s.update.progress_pct = 100;
        s.update.status_msg = Some(if is_setup {
            "Launching Setup Installer...".to_string()
        } else {
            "Applying portable update & restarting...".to_string()
        });
    }
    state.emit_ui(UiEvent::StateChanged);

    #[cfg(windows)]
    {
        if is_setup {
            if !platform::launch_setup_elevated(&target_file) {
                return Err(
                    fail_download(
                        state,
                        "Update cancelled (Administrator permission required).".to_string(),
                    )
                    .await,
                );
            }
        } else if let Err(e) = platform::spawn_portable_updater(&target_file, &update_dir) {
            return Err(fail_download(state, format!("Failed to launch updater: {}", e)).await);
        }
        std::thread::sleep(std::time::Duration::from_millis(400));
        std::process::exit(0);
    }

    #[cfg(not(windows))]
    Ok(())
}
