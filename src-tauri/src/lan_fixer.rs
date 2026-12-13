use crate::models::{InternetPolicy, LanHealthReport, NetworkAdapterInfo};
use crate::room_control::apply_local_policy;
use crate::state::AppState;
use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::time::Duration;
use tauri::{AppHandle, Emitter};

#[derive(Debug, Clone, Serialize, Deserialize)]
struct RecoverySnapshot {
    interface_index: u32,
    original_metric: u32,
    original_category: String,
}

fn recovery_file_path() -> PathBuf {
    let base = dirs::data_local_dir().unwrap_or_else(|| PathBuf::from("."));
    let dir = base.join("LanGuard");
    let _ = std::fs::create_dir_all(&dir);
    dir.join("recovery_snapshot.json")
}

#[cfg(windows)]
async fn run_powershell(script: &str) -> Result<String> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    let out = tokio::process::Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .await?;

    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        anyhow::bail!("PowerShell command failed: {}", err);
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

#[cfg(not(windows))]
async fn run_powershell(_script: &str) -> Result<String> {
    Ok(String::new())
}

/// Detect the currently active Wi-Fi SSID (for Dead-Man's Switch).
pub async fn get_current_ssid() -> Option<String> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let out = tokio::process::Command::new("netsh")
            .args(["wlan", "show", "interfaces"])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .await
            .ok()?;
        let text = String::from_utf8_lossy(&out.stdout);
        for line in text.lines() {
            let trimmed = line.trim();
            if trimmed.starts_with("SSID") && !trimmed.starts_with("BSSID") {
                if let Some((_, val)) = trimmed.split_once(':') {
                    let ssid = val.trim().to_string();
                    if !ssid.is_empty() {
                        return Some(ssid);
                    }
                }
            }
        }
    }
    None
}

/// Inspect active network adapter, Public/Private profile, and interface metric.
pub async fn inspect_active_adapter() -> Result<Option<NetworkAdapterInfo>> {
    #[cfg(windows)]
    {
        let script = r#"
$ip = Get-NetIPAddress -AddressFamily IPv4 |
  Where-Object { $_.IPAddress -notlike '127.*' -and $_.IPAddress -notlike '169.254.*' -and $_.InterfaceAlias -notlike '*vEthernet*' -and $_.InterfaceAlias -notlike '*Loopback*' } |
  Sort-Object InterfaceMetric | Select-Object -First 1
if (-not $ip) { exit 0 }
$iface = Get-NetIPInterface -InterfaceIndex $ip.InterfaceIndex -AddressFamily IPv4 | Select-Object -First 1
$prof = Get-NetConnectionProfile -InterfaceIndex $ip.InterfaceIndex -ErrorAction SilentlyContinue | Select-Object -First 1
$route = Get-NetRoute -InterfaceIndex $ip.InterfaceIndex -DestinationPrefix '0.0.0.0/0' -ErrorAction SilentlyContinue | Select-Object -First 1
[PSCustomObject]@{
  name = $ip.InterfaceAlias
  interface_index = [uint32]$ip.InterfaceIndex
  ip = $ip.IPAddress
  subnet_prefix = [byte]$ip.PrefixLength
  gateway = if ($route) { $route.NextHop } else { $null }
  network_category = if ($prof) { $prof.NetworkCategory.ToString() } else { 'Unknown' }
  interface_metric = [uint32]$iface.InterfaceMetric
  is_wifi = ($ip.InterfaceAlias -match 'Wi-Fi|Wireless|WLAN')
} | ConvertTo-Json -Compress
"#;
        let raw = run_powershell(script).await?;
        if raw.is_empty() {
            return Ok(None);
        }
        let mut parsed: serde_json::Value = serde_json::from_str(&raw)?;
        let ssid = get_current_ssid().await;
        parsed["ssid"] = match ssid {
            Some(s) => serde_json::Value::String(s),
            None => serde_json::Value::Null,
        };
        let info: NetworkAdapterInfo = serde_json::from_value(parsed)?;
        return Ok(Some(info));
    }
    #[cfg(not(windows))]
    {
        Ok(None)
    }
}

/// Run a full LAN Health Check (Public/Private profile, metric priority, AP isolation warning).
pub async fn run_lan_health_check(state: &AppState) -> Result<LanHealthReport> {
    let adapter = inspect_active_adapter().await?;
    let peer_count = state.inner.read().await.peers.len();

    let mut warnings = Vec::new();
    let mut is_private = false;
    let mut metric_ok = false;

    if let Some(ref a) = adapter {
        is_private = a.network_category.eq_ignore_ascii_case("Private");
        metric_ok = a.interface_metric <= 5;
        if !is_private {
            warnings.push(format!(
                "Active network '{}' is set to Public — Windows Defender Firewall will block LAN game hosting.",
                a.name
            ));
        }
        if !metric_ok {
            warnings.push(format!(
                "Adapter metric is {} (recommended: 1). Older LAN games may bind to WSL/VirtualBox/VPN adapters instead.",
                a.interface_metric
            ));
        }
    } else {
        warnings.push("No active LAN/Wi-Fi IPv4 adapter detected.".to_string());
    }

    let ap_isolation_suspected = adapter.is_some() && peer_count == 0;
    if ap_isolation_suspected {
        warnings.push(
            "No other LanGuard peers detected yet. If friends are on the same hotspot/router, check that AP Isolation is disabled."
                .to_string(),
        );
    }

    let summary = if warnings.is_empty() {
        "All LAN checks passed — ready to host or join games.".to_string()
    } else {
        format!("{} issue(s) found — click Fix All LAN Issues to repair automatically.", warnings.len())
    };

    Ok(LanHealthReport {
        adapter,
        is_private_network: is_private,
        metric_optimized: metric_ok,
        ap_isolation_suspected,
        warnings,
        summary,
    })
}

/// Snapshot original adapter settings and apply:
/// 1. Public -> Private network profile
/// 2. Interface Metric -> 1 (fixes wrong adapter binding)
pub async fn auto_fix_lan_issues() -> Result<String> {
    let Some(adapter) = inspect_active_adapter().await? else {
        anyhow::bail!("No active Wi-Fi or Ethernet adapter found.");
    };

    // Save recovery snapshot only if one does not already exist (preserve true originals)
    let snap_path = recovery_file_path();
    if !snap_path.exists() {
        let snap = RecoverySnapshot {
            interface_index: adapter.interface_index,
            original_metric: adapter.interface_metric,
            original_category: adapter.network_category.clone(),
        };
        if let Ok(json) = serde_json::to_string_pretty(&snap) {
            let _ = std::fs::write(&snap_path, json);
        }
    }

    #[cfg(windows)]
    {
        let script = format!(
            "Set-NetConnectionProfile -InterfaceIndex {} -NetworkCategory Private -ErrorAction SilentlyContinue; \
             Set-NetIPInterface -InterfaceIndex {} -InterfaceMetric 1 -ErrorAction Stop",
            adapter.interface_index, adapter.interface_index
        );
        run_powershell(&script).await?;
    }

    Ok(format!(
        "Fixed '{}' (Private profile enabled, Interface Metric set to 1). Original settings snapshotted for auto-restore.",
        adapter.name
    ))
}

/// Restore original interface metric and network category (called on exit and on next-launch crash recovery).
pub async fn restore_network_snapshot() -> Result<()> {
    let snap_path = recovery_file_path();
    if !snap_path.exists() {
        return Ok(());
    }
    let content = std::fs::read_to_string(&snap_path)?;
    let snap: RecoverySnapshot = serde_json::from_str(&content)?;

    #[cfg(windows)]
    {
        let cat = if snap.original_category == "Public" || snap.original_category == "Private" {
            snap.original_category.as_str()
        } else {
            "Private"
        };
        let script = format!(
            "Set-NetIPInterface -InterfaceIndex {} -InterfaceMetric {} -ErrorAction SilentlyContinue; \
             Set-NetConnectionProfile -InterfaceIndex {} -NetworkCategory {} -ErrorAction SilentlyContinue",
            snap.interface_index, snap.original_metric, snap.interface_index, cat
        );
        let _ = run_powershell(&script).await;
    }

    let _ = std::fs::remove_file(&snap_path);
    Ok(())
}

/// Auto-Fail-Safe (Dead-Man's Switch):
/// Watches the active Wi-Fi SSID every 3 seconds. If the user disconnects from the hotspot
/// or switches to a different Wi-Fi network while Data Blocker is active, internet is
/// immediately restored and network tweaks are rolled back.
pub fn spawn_ssid_failsafe_watcher(state: AppState, app: AppHandle) {
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(Duration::from_secs(3));
        loop {
            interval.tick().await;
            let (blocking, locked) = {
                let s = state.inner.read().await;
                (s.data_blocker_active, s.locked_ssid.clone())
            };

            if !blocking {
                continue;
            }

            let current = get_current_ssid().await;
            if let Some(ref locked_ssid) = locked {
                let changed = match &current {
                    Some(cur) => cur != locked_ssid,
                    None => true,
                };
                if changed {
                    let _ = apply_local_policy(&state, InternetPolicy::FullInternet).await;
                    let _ = restore_network_snapshot().await;
                    {
                        let mut s = state.inner.write().await;
                        s.locked_ssid = None;
                        s.traffic.locked_ssid = None;
                    }
                    let _ = app.emit(
                        "failsafe-triggered",
                        format!(
                            "Wi-Fi changed from '{}'. Dead-Man's Switch restored full internet automatically.",
                            locked_ssid
                        ),
                    );
                }
            }
        }
    });
}
