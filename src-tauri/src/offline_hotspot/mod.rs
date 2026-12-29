#[cfg(windows)]
mod win_direct;
#[cfg(windows)]
mod win_hotspot;

use crate::models::{HotspotStatus, UiEvent};
use crate::state::AppState;
use anyhow::Result;

/// Formats a clean Wi-Fi Direct SSID that Windows strictly accepts.
/// Windows `WiFiDirectAdvertisementPublisher` requires LegacySettings.Ssid to start with `DIRECT-XX-`.
#[cfg(windows)]
fn format_wifi_direct_ssid(raw: &str) -> String {
    let cleaned: String = raw
        .trim()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_' || *c == ' ')
        .collect();
    let trimmed = cleaned.trim();
    let base = if trimmed.is_empty() {
        "LanGuard"
    } else {
        trimmed
    };
    let with_prefix = if base.len() >= 10
        && base.starts_with("DIRECT-")
        && base.as_bytes().get(9) == Some(&b'-')
    {
        base.to_string()
    } else {
        let stripped = base
            .strip_prefix("DIRECT-")
            .unwrap_or(base)
            .trim_start_matches('-');
        format!(
            "DIRECT-LG-{}",
            if stripped.is_empty() {
                "LanGuard"
            } else {
                stripped
            }
        )
    };
    with_prefix.chars().take(32).collect()
}

pub async fn start_offline_hotspot(
    state: &AppState,
    ssid: String,
    password: String,
    mode: String,
    band: String,
) -> Result<HotspotStatus> {
    if ssid.trim().len() < 3 {
        anyhow::bail!("SSID must be at least 3 characters.");
    }
    if password.trim().len() < 8 {
        anyhow::bail!("WPA2 passphrase must be at least 8 characters.");
    }

    stop_offline_hotspot(state).await?;

    let chosen_mode = if mode == "windows_hotspot" {
        "windows_hotspot".to_string()
    } else {
        "offline_direct".to_string()
    };
    let chosen_band = match band.as_str() {
        "2.4ghz" => "2.4ghz".to_string(),
        "5ghz" => "5ghz".to_string(),
        _ => "auto".to_string(),
    };

    let mut final_ssid = ssid.trim().to_string();
    let mut final_pass = password.trim().to_string();

    #[cfg(windows)]
    {
        if chosen_mode == "windows_hotspot" {
            let s = final_ssid.clone();
            let p = final_pass.clone();
            let b = chosen_band.clone();
            let (ls, lp) = tokio::task::spawn_blocking(move || {
                win_hotspot::start_windows_hotspot_native(s, p, b)
            })
            .await??;
            final_ssid = ls;
            final_pass = lp;
        } else {
            final_ssid = format_wifi_direct_ssid(&final_ssid);
            let s = final_ssid.clone();
            let p = final_pass.clone();
            let (ls, lp, stop_tx) =
                tokio::task::spawn_blocking(move || win_direct::start_wifi_direct_native(s, p))
                    .await??;
            final_ssid = ls;
            final_pass = lp;
            *state.hotspot_stop.lock().await = Some(stop_tx);
        }
    }

    let message = if chosen_mode == "windows_hotspot" {
        format!(
            "Windows Mobile Hotspot active ({} band). Connect to '{}' with password '{}'.",
            chosen_band.to_uppercase(),
            final_ssid,
            final_pass
        )
    } else {
        format!(
            "Offline Wi-Fi Direct AP active (Pure Rust WinRT). Connect to '{}' with password '{}'.",
            final_ssid, final_pass
        )
    };

    let status = HotspotStatus {
        active: true,
        mode: chosen_mode,
        band: chosen_band,
        ssid: final_ssid,
        password: final_pass,
        message,
    };
    state.inner.write().await.hotspot = status.clone();
    state.emit_ui(UiEvent::StateChanged);
    Ok(status)
}

pub async fn stop_offline_hotspot(state: &AppState) -> Result<HotspotStatus> {
    if let Some(stop_tx) = state.hotspot_stop.lock().await.take() {
        let _ = stop_tx.send(());
    }

    let prev_mode = state.inner.read().await.hotspot.mode.clone();
    #[cfg(windows)]
    if prev_mode == "windows_hotspot" {
        let _ = tokio::task::spawn_blocking(win_hotspot::stop_windows_hotspot_native).await;
    }
    #[cfg(not(windows))]
    let _ = prev_mode;

    let status = HotspotStatus {
        active: false,
        mode: String::new(),
        band: String::new(),
        ssid: String::new(),
        password: String::new(),
        message: "Hotspot stopped.".to_string(),
    };
    state.inner.write().await.hotspot = status.clone();
    state.emit_ui(UiEvent::StateChanged);
    Ok(status)
}
