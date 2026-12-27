use crate::models::{UiEvent, UpdateInfo};
use crate::state::AppState;
use anyhow::{anyhow, Result};
use futures_util::StreamExt;
use serde::Deserialize;
use std::path::PathBuf;
use tokio::io::AsyncWriteExt;

pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
const GITHUB_RELEASES_API: &str = "https://api.github.com/repos/tammam2/LanGuard/releases?per_page=15";

#[derive(Deserialize)]
struct GhRelease {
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

/// Extract version `X.Y.Z` directly from a filename like
/// `LanGuard-Windows-v2.0.2-Setup.exe` or `LanGuard-Windows-v2.0.2.exe`.
fn extract_version_from_filename(name: &str) -> Option<String> {
    let lower = name.to_lowercase();
    let idx = lower.find("-v")?;
    let after = &name[idx + 2..];
    let ver: String = after
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '.')
        .collect();
    let trimmed = ver.trim_end_matches('.');
    if trimmed.matches('.').count() >= 1 && trimmed.chars().next().map(|c| c.is_ascii_digit()).unwrap_or(false) {
        Some(trimmed.to_string())
    } else {
        None
    }
}

pub fn is_newer_version(remote: &str, local: &str) -> bool {
    parse_semver(remote) > parse_semver(local)
}

/// Reads `HKLM\Software\LanGuard\InstallDir` (written by our NSIS installer,
/// even when the user picks a custom directory) using native Win32 Registry APIs.
#[cfg(windows)]
fn read_installed_dir_from_registry() -> Option<PathBuf> {
    use windows::core::w;
    use windows::Win32::System::Registry::{
        RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_LOCAL_MACHINE, KEY_READ,
        KEY_WOW64_32KEY, KEY_WOW64_64KEY, REG_VALUE_TYPE,
    };

    // Check both 64-bit registry and legacy 32-bit WOW6432Node (written by pre-2.0.4 NSIS installers)
    for sam in [KEY_READ | KEY_WOW64_64KEY, KEY_READ | KEY_WOW64_32KEY] {
        unsafe {
            let mut hkey = HKEY::default();
            if RegOpenKeyExW(
                HKEY_LOCAL_MACHINE,
                w!("Software\\LanGuard"),
                0,
                sam,
                &mut hkey,
            )
            .is_err()
            {
                continue;
            }
            let mut buf = vec![0u16; 520];
            let mut cb_data = (buf.len() * 2) as u32;
            let mut typ = REG_VALUE_TYPE(0);
            let res = RegQueryValueExW(
                hkey,
                w!("InstallDir"),
                None,
                Some(&mut typ),
                Some(buf.as_mut_ptr() as *mut u8),
                Some(&mut cb_data),
            );
            let _ = RegCloseKey(hkey);
            if res.is_err() || cb_data < 2 {
                continue;
            }
            let wchar_len = (cb_data as usize) / 2;
            let slice = &buf[..wchar_len.min(buf.len())];
            let nul_pos = slice.iter().position(|&c| c == 0).unwrap_or(slice.len());
            let s = String::from_utf16_lossy(&slice[..nul_pos]).trim().to_string();
            if !s.is_empty() {
                return Some(PathBuf::from(s));
            }
        }
    }
    None
}

#[cfg(not(windows))]
fn read_installed_dir_from_registry() -> Option<PathBuf> {
    None
}

/// Returns `true` if the currently running `LanGuard.exe` resides inside the
/// recorded NSIS `InstallDir` (installed mode), or `false` if running portable.
pub fn is_installed_mode() -> bool {
    let Ok(cur_exe) = std::env::current_exe() else {
        return false;
    };
    let cur_str = cur_exe
        .to_string_lossy()
        .replace('/', "\\")
        .to_lowercase();

    if let Some(install_dir) = read_installed_dir_from_registry() {
        let dir_str = install_dir
            .to_string_lossy()
            .replace('/', "\\")
            .trim_end_matches('\\')
            .to_lowercase();
        if !dir_str.is_empty() && cur_str.starts_with(&dir_str) {
            return true;
        }
    }

    // Fallback: if Uninstall.exe sits next to LanGuard.exe or exe is in Program Files, treat as installed
    if cur_exe
        .parent()
        .map(|d| d.join("Uninstall.exe").exists())
        .unwrap_or(false)
    {
        return true;
    }
    cur_str.contains("\\program files\\") || cur_str.contains("\\program files (x86)\\")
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

    let client = reqwest::Client::builder()
        .user_agent(format!("LanGuard/{}", APP_VERSION))
        .timeout(std::time::Duration::from_secs(12))
        .build()?;

    let resp = match client.get(GITHUB_RELEASES_API).send().await {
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
            s.update.error = Some(if code.as_u16() == 404 {
                "HTTP 404: Repo is private or no release published yet.".to_string()
            } else {
                format!("GitHub API returned HTTP {}", code)
            });
            s.update.status_msg = None;
        }
        state.emit_ui(UiEvent::StateChanged);
        return Err(anyhow!("GitHub API HTTP {}", code));
    }

    let releases: Vec<GhRelease> = resp.json().await?;
    let want_setup = is_installed_mode();

    // Scan recent releases and compare strictly by the version encoded in the Windows asset filename!
    let mut best: Option<((u64, u64, u64), UpdateInfo)> = None;

    for rel in releases.into_iter().filter(|r| !r.draft && !r.prerelease) {
        let setup_asset = rel.assets.iter().find(|a| {
            let l = a.name.to_lowercase();
            l.contains("languard-windows-v") && l.ends_with("-setup.exe")
        });
        let portable_asset = rel.assets.iter().find(|a| {
            let l = a.name.to_lowercase();
            l.contains("languard-windows-v") && l.ends_with(".exe") && !l.ends_with("-setup.exe")
        });

        let chosen = if want_setup {
            setup_asset.or(portable_asset)
        } else {
            portable_asset.or(setup_asset)
        };

        let Some(asset) = chosen else {
            continue;
        };

        let Some(asset_ver) = extract_version_from_filename(&asset.name) else {
            continue;
        };

        if !is_newer_version(&asset_ver, APP_VERSION) {
            continue;
        }

        let sem = parse_semver(&asset_ver);
        let replace = match &best {
            None => true,
            Some((prev_sem, _)) => sem > *prev_sem,
        };
        if replace {
            best = Some((
                sem,
                UpdateInfo {
                    version: asset_ver,
                    download_url: asset.browser_download_url.clone(),
                    asset_name: asset.name.clone(),
                    release_notes: rel.body.unwrap_or_default().chars().take(240).collect(),
                    html_url: rel.html_url,
                },
            ));
        }
    }

    let Some((_, info)) = best else {
        let mut s = state.inner.write().await;
        s.update.checking = false;
        s.update.available = None;
        if !silent {
            s.update.status_msg = Some(format!("You are up to date (v{}).", APP_VERSION));
        }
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

    let is_setup = info.asset_name.to_lowercase().ends_with("-setup.exe");
    let target_file = if is_setup {
        update_dir.join(&info.asset_name)
    } else {
        update_dir.join("LanGuard_new.exe")
    };

    let mut file = tokio::fs::File::create(&target_file).await?;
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
                let mut s = state.inner.write().await;
                s.update.progress_pct = pct;
                s.update.status_msg = Some(format!("Downloading {} ({}%)...", info.asset_name, pct));
                drop(s);
                state.emit_ui(UiEvent::StateChanged);
            }
        }
    }
    file.flush().await?;
    drop(file);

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
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x08000000;

        if is_setup {
            // Launch NSIS Setup silently (/S) with UAC elevation: kills all instances, updates in-place, and auto-relaunches!
            use windows::core::{w, HSTRING, PCWSTR};
            use windows::Win32::Foundation::HWND;
            use windows::Win32::UI::Shell::ShellExecuteW;
            use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

            let file_w = HSTRING::from(target_file.as_os_str());
            let rc = unsafe {
                ShellExecuteW(
                    HWND::default(),
                    w!("runas"),
                    PCWSTR(file_w.as_ptr()),
                    w!("/S"),
                    PCWSTR::null(),
                    SW_SHOWNORMAL,
                )
            };
            if (rc.0 as isize) <= 32 {
                let err = "Update cancelled (Administrator permission required).".to_string();
                let mut s = state.inner.write().await;
                s.update.downloading = false;
                s.update.error = Some(err.clone());
                s.update.status_msg = None;
                drop(s);
                state.emit_ui(UiEvent::StateChanged);
                return Err(anyhow!(err));
            }
            std::thread::sleep(std::time::Duration::from_millis(400));
            std::process::exit(0);
        } else {
            // Portable mode: kill ALL running LanGuard.exe instances, retry copy up to 8x, then relaunch
            let current_exe = std::env::current_exe()?;
            let exe_name = current_exe
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| "LanGuard.exe".to_string());
            let script_path = update_dir.join("apply_update.cmd");
            let script = format!(
                "@echo off\r\n\
                 timeout /t 1 /nobreak >nul\r\n\
                 taskkill /F /IM \"{exe_name}\" >nul 2>&1\r\n\
                 taskkill /F /IM \"LanGuard.exe\" >nul 2>&1\r\n\
                 set tries=0\r\n\
                 :retry\r\n\
                 set /a tries+=1\r\n\
                 copy /Y \"{new}\" \"{cur}\" >nul 2>&1\r\n\
                 if errorlevel 1 (\r\n\
                   if %tries% LSS 10 (\r\n\
                     timeout /t 1 /nobreak >nul\r\n\
                     goto retry\r\n\
                   )\r\n\
                 )\r\n\
                 start \"\" \"{cur}\"\r\n\
                 del /f /q \"{new}\" >nul 2>&1\r\n\
                 del /f /q \"%~f0\" >nul 2>&1\r\n",
                exe_name = exe_name,
                new = target_file.to_string_lossy(),
                cur = current_exe.to_string_lossy(),
            );
            std::fs::write(&script_path, script)?;
            std::process::Command::new("cmd.exe")
                .args(["/C", &script_path.to_string_lossy()])
                .creation_flags(CREATE_NO_WINDOW)
                .spawn()?;
            std::thread::sleep(std::time::Duration::from_millis(400));
            std::process::exit(0);
        }
    }

    #[cfg(not(windows))]
    Ok(())
}
