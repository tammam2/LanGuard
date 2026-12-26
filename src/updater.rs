use crate::models::{UiEvent, UpdateInfo};
use crate::state::AppState;
use anyhow::{anyhow, Result};
use futures_util::StreamExt;
use serde::Deserialize;
use std::path::PathBuf;
use tokio::io::AsyncWriteExt;

pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
const GITHUB_LATEST_API: &str = "https://api.github.com/repos/tammam2/LanGuard/releases/latest";

#[derive(Deserialize)]
struct GhRelease {
    tag_name: String,
    html_url: String,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    assets: Vec<GhAsset>,
}

#[derive(Deserialize)]
struct GhAsset {
    name: String,
    browser_download_url: String,
}

fn parse_semver(v: &str) -> (u64, u64, u64) {
    let clean = v.trim().trim_start_matches(['v', 'V']);
    let clean = clean.split('-').next().unwrap_or(clean);
    let mut parts = clean.split('.').map(|p| p.parse::<u64>().unwrap_or(0));
    (
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
    )
}

pub fn is_newer_version(remote: &str, local: &str) -> bool {
    parse_semver(remote) > parse_semver(local)
}

pub async fn check_for_updates(state: &AppState, silent: bool) -> Result<Option<UpdateInfo>> {
    {
        let mut s = state.inner.write().await;
        s.update.checking = true;
        s.update.error = None;
        if !silent {
            s.update.status_msg = Some("Checking GitHub releases...".to_string());
        }
    }
    state.emit_ui(UiEvent::StateChanged);

    let client = reqwest::Client::builder()
        .user_agent(format!("LanGuard/{}", APP_VERSION))
        .timeout(std::time::Duration::from_secs(12))
        .build()?;

    let resp = match client.get(GITHUB_LATEST_API).send().await {
        Ok(r) => r,
        Err(e) => {
            let mut s = state.inner.write().await;
            s.update.checking = false;
            if !silent {
                s.update.error = Some(format!("Update check failed: {}", e));
                s.update.status_msg = None;
            }
            state.emit_ui(UiEvent::StateChanged);
            return Err(anyhow!("Update check failed: {}", e));
        }
    };

    if !resp.status().is_success() {
        let code = resp.status();
        let mut s = state.inner.write().await;
        s.update.checking = false;
        if !silent {
            s.update.error = Some(if code.as_u16() == 404 { "HTTP 404: Repo is private or no release published yet.".to_string() } else { format!("GitHub API returned HTTP {}", code) });
            s.update.status_msg = None;
        }
        state.emit_ui(UiEvent::StateChanged);
        return Err(anyhow!("GitHub API HTTP {}", code));
    }

    let rel: GhRelease = resp.json().await?;
    let remote_ver = rel.tag_name.trim_start_matches(['v', 'V']).to_string();

    if !is_newer_version(&remote_ver, APP_VERSION) {
        let mut s = state.inner.write().await;
        s.update.checking = false;
        s.update.available = None;
        if !silent {
            s.update.status_msg = Some(format!("You are up to date (v{}).", APP_VERSION));
        }
        state.emit_ui(UiEvent::StateChanged);
        return Ok(None);
    }

    // Prefer LanGuard-Windows-vX.Y.Z.exe or LanGuard.exe
    let asset = rel
        .assets
        .iter()
        .find(|a| {
            let l = a.name.to_lowercase();
            l.ends_with(".exe") && l.contains("languard")
        })
        .or_else(|| rel.assets.iter().find(|a| a.name.to_lowercase().ends_with(".exe")));

    let Some(asset) = asset else {
        let mut s = state.inner.write().await;
        s.update.checking = false;
        if !silent {
            s.update.status_msg = Some(format!("v{} found, waiting for Windows EXE asset.", remote_ver));
        }
        state.emit_ui(UiEvent::StateChanged);
        return Ok(None);
    };

    let info = UpdateInfo {
        version: remote_ver.clone(),
        download_url: asset.browser_download_url.clone(),
        asset_name: asset.name.clone(),
        release_notes: rel.body.unwrap_or_default().chars().take(240).collect(),
        html_url: rel.html_url,
    };

    {
        let mut s = state.inner.write().await;
        s.update.checking = false;
        s.update.available = Some(info.clone());
        s.update.status_msg = Some(format!("Update v{} available!", remote_ver));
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
        s.update.status_msg = Some(format!("Downloading {}...", info.asset_name));
    }
    state.emit_ui(UiEvent::StateChanged);

    let client = reqwest::Client::builder()
        .user_agent(format!("LanGuard/{}", APP_VERSION))
        .build()?;
    let resp = client.get(&info.download_url).send().await?;
    if !resp.status().is_success() {
        let err = format!("Download failed (HTTP {})", resp.status());
        let mut s = state.inner.write().await;
        s.update.downloading = false;
        s.update.error = Some(err.clone());
        state.emit_ui(UiEvent::StateChanged);
        return Err(anyhow!(err));
    }

    let total = resp.content_length().unwrap_or(0);
    let update_dir = dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("LanGuard")
        .join("update");
    std::fs::create_dir_all(&update_dir)?;
    let new_exe_path = update_dir.join("LanGuard_new.exe");

    let mut file = tokio::fs::File::create(&new_exe_path).await?;
    let mut stream = resp.bytes_stream();
    let mut downloaded: u64 = 0;
    let mut last_pct: u8 = 0;

    while let Some(chunk) = stream.next().await {
        let bytes = chunk?;
        file.write_all(&bytes).await?;
        downloaded += bytes.len() as u64;
        if total > 0 {
            let pct = ((downloaded * 100) / total).min(100) as u8;
            if pct != last_pct {
                last_pct = pct;
                state.inner.write().await.update.progress_pct = pct;
                state.emit_ui(UiEvent::StateChanged);
            }
        }
    }
    file.flush().await?;
    drop(file);

    #[cfg(windows)]
    {
        let current_exe = std::env::current_exe()?;
        let pid = std::process::id();
        let script_path = update_dir.join("apply_update.cmd");

        // Self-swap CMD script: waits for LanGuard PID to exit, moves new exe over current exe, relaunches.
        let script = format!(
            concat!(
                "@echo off\r\n",
                ":waitloop\r\n",
                "tasklist /FI \"PID eq {pid}\" 2>NUL | find /I \"{pid}\" >NUL\r\n",
                "if \"%ERRORLEVEL%\"==\"0\" (\r\n",
                "  timeout /t 1 /nobreak >NUL\r\n",
                "  goto waitloop\r\n",
                ")\r\n",
                "move /Y \"{new_exe}\" \"{cur_exe}\" >NUL\r\n",
                "start \"\" \"{cur_exe}\"\r\n",
                "del \"%~f0\"\r\n"
            ),
            pid = pid,
            new_exe = new_exe_path.display(),
            cur_exe = current_exe.display()
        );
        std::fs::write(&script_path, script)?;

        {
            let mut s = state.inner.write().await;
            s.update.downloading = false;
            s.update.progress_pct = 100;
            s.update.status_msg = Some("Installing update & restarting...".to_string());
        }
        state.emit_ui(UiEvent::StateChanged);

        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x08000000;
        std::process::Command::new("cmd.exe")
            .args(["/C", &script_path.to_string_lossy()])
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()?;

        // Cleanly exit current instance so the updater script swaps the binary immediately
        std::process::exit(0);
    }

    #[cfg(not(windows))]
    {
        Ok(())
    }
}
