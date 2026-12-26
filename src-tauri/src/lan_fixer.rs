use crate::models::{InternetPolicy, LanHealthReport, NetworkAdapterInfo};
use crate::state::AppState;
use anyhow::Result;
use chrono::Utc;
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

const VIRTUAL_KEYWORDS: &[&str] = &[
    "radmin",
    "proton",
    "wireguard",
    "wintun",
    "tap-windows",
    "tap ",
    "openvpn",
    "zerotier",
    "tailscale",
    "hamachi",
    "vethernet",
    "wsl",
    "virtualbox",
    "vmware",
    "hyper-v",
    "loopback",
    "npcap",
    "mullvad",
    "nordlynx",
    "warp",
    "cloudflare",
    "vpn",
    "virtual",
];

fn is_virtual_name(name: &str, desc: &str) -> bool {
    let n = name.to_lowercase();
    let d = desc.to_lowercase();
    VIRTUAL_KEYWORDS
        .iter()
        .any(|kw| n.contains(kw) || d.contains(kw))
}

fn is_rfc1918_ip(ip: &str) -> bool {
    ip.starts_with("192.168.")
        || ip.starts_with("10.")
        || (ip.starts_with("172.")
            && ip
                .split('.')
                .nth(1)
                .and_then(|o| o.parse::<u8>().ok())
                .map(|b| (16..=31).contains(&b))
                .unwrap_or(false))
}

fn recovery_file_path() -> PathBuf {
    let base = dirs::data_local_dir().unwrap_or_else(|| PathBuf::from("."));
    let dir = base.join("LanGuard");
    let _ = std::fs::create_dir_all(&dir);
    dir.join("recovery_snapshot.json")
}

#[cfg(windows)]
async fn run_powershell(script: &str) -> Result<String> {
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

/// Apply an InternetPolicy immediately (non-recursive) to WFP + AppState.
pub async fn apply_local_policy_now(state: &AppState, policy: InternetPolicy) -> Result<()> {
    {
        let mut wfp = state.wfp.lock().await;
        match &policy {
            InternetPolicy::BlockAll => {
                wfp.disable_lan_only_block()?;
                wfp.enable_lan_only_block()?;
            }
            InternetPolicy::FullInternet => {
                wfp.disable_lan_only_block()?;
            }
            InternetPolicy::TimedPeek { .. } => {
                wfp.disable_lan_only_block()?;
            }
            InternetPolicy::AppWhitelist { apps, .. } => {
                wfp.enable_lan_only_block()?;
                for exe in apps {
                    let _ = wfp.allow_app_internet(exe);
                }
            }
        }
    }

    {
        let mut s = state.inner.write().await;
        s.policy = policy.clone();
        s.data_blocker_active = !matches!(
            policy,
            InternetPolicy::FullInternet | InternetPolicy::TimedPeek { .. }
        );
        s.traffic.data_blocker_active = s.data_blocker_active;
    }

    Ok(())
}

/// Apply an InternetPolicy and auto-relock to BlockAll when timed peek expires.
pub async fn apply_local_policy(state: &AppState, policy: InternetPolicy) -> Result<()> {
    let now = Utc::now().timestamp();
    let expiry = match &policy {
        InternetPolicy::TimedPeek { until_unix } => Some(*until_unix),
        InternetPolicy::AppWhitelist { until_unix, .. } => *until_unix,
        _ => None,
    };

    apply_local_policy_now(state, policy).await?;

    if let Some(until) = expiry {
        let wait_secs = (until - now).max(1) as u64;
        let st = state.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_secs(wait_secs)).await;
            let should_revert = {
                let s = st.inner.read().await;
                match &s.policy {
                    InternetPolicy::TimedPeek { until_unix } => *until_unix == until,
                    InternetPolicy::AppWhitelist {
                        until_unix: Some(u),
                        ..
                    } => *u == until,
                    _ => false,
                }
            };
            if should_revert {
                let _ = apply_local_policy_now(&st, InternetPolicy::BlockAll).await;
            }
        });
    }

    Ok(())
}

/// Detect currently active Wi-Fi SSID (for Dead-Man's Switch).
pub async fn get_current_ssid() -> Option<String> {
    #[cfg(windows)]
    {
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

/// Enumerate all active IPv4 adapters, filtering and deprioritizing virtual/VPN adapters
/// (Radmin, ProtonVPN, WireGuard, WSL, VirtualBox, Hamachi, Tailscale, etc.)
/// so the real physical Wi-Fi / Ethernet LAN adapter is always picked first.
pub async fn list_lan_adapters() -> Result<Vec<NetworkAdapterInfo>> {
    #[cfg(windows)]
    {
        let script = r#"
$ips = Get-NetIPAddress -AddressFamily IPv4 |
  Where-Object { $_.IPAddress -notlike '127.*' -and $_.IPAddress -notlike '169.254.*' }
$list = @()
foreach ($ip in $ips) {
  $adp = Get-NetAdapter -InterfaceIndex $ip.InterfaceIndex -ErrorAction SilentlyContinue
  if (-not $adp -or $adp.Status -ne 'Up') { continue }
  $iface = Get-NetIPInterface -InterfaceIndex $ip.InterfaceIndex -AddressFamily IPv4 -ErrorAction SilentlyContinue | Select-Object -First 1
  $prof = Get-NetConnectionProfile -InterfaceIndex $ip.InterfaceIndex -ErrorAction SilentlyContinue | Select-Object -First 1
  $route = Get-NetRoute -InterfaceIndex $ip.InterfaceIndex -DestinationPrefix '0.0.0.0/0' -ErrorAction SilentlyContinue | Select-Object -First 1
  $list += [PSCustomObject]@{
    name = $ip.InterfaceAlias
    description = if ($adp.InterfaceDescription) { $adp.InterfaceDescription } else { '' }
    interface_index = [uint32]$ip.InterfaceIndex
    ip = $ip.IPAddress
    subnet_prefix = [byte]$ip.PrefixLength
    gateway = if ($route) { $route.NextHop } else { $null }
    network_category = if ($prof) { $prof.NetworkCategory.ToString() } else { 'Unknown' }
    interface_metric = if ($iface) { [uint32]$iface.InterfaceMetric } else { 99 }
    is_wifi = ($ip.InterfaceAlias -match 'Wi-Fi|Wireless|WLAN' -or $adp.InterfaceDescription -match 'Wi-Fi|Wireless|WLAN')
    is_virtual = (-not [bool]$adp.HardwareInterface)
  }
}
$list | ConvertTo-Json -Compress
"#;
        let raw = run_powershell(script).await?;
        if raw.is_empty() {
            return Ok(Vec::new());
        }

        let ssid = get_current_ssid().await;
        let val: serde_json::Value = serde_json::from_str(&raw)?;
        let items: Vec<serde_json::Value> = match val {
            serde_json::Value::Array(arr) => arr,
            serde_json::Value::Object(_) => vec![val],
            _ => Vec::new(),
        };

        let mut adapters = Vec::new();
        for mut item in items {
            let is_wifi = item["is_wifi"].as_bool().unwrap_or(false);
            item["ssid"] = if is_wifi {
                match &ssid {
                    Some(s) => serde_json::Value::String(s.clone()),
                    None => serde_json::Value::Null,
                }
            } else {
                serde_json::Value::Null
            };
            if let Ok(mut info) = serde_json::from_value::<NetworkAdapterInfo>(item) {
                if is_virtual_name(&info.name, &info.description) {
                    info.is_virtual = true;
                }
                adapters.push(info);
            }
        }

        // Sort: real physical LAN adapters with RFC1918 IPs first, Wi-Fi preferred for hotspots,
        // virtual/VPN adapters (Radmin 26.x.x.x, ProtonVPN, WSL) pushed to the bottom.
        adapters.sort_by_key(|a| {
            let virt_rank = if a.is_virtual { 1 } else { 0 };
            let rfc_rank = if is_rfc1918_ip(&a.ip) { 0 } else { 1 };
            let wifi_rank = if a.is_wifi { 0 } else { 1 };
            (virt_rank, rfc_rank, wifi_rank, a.interface_metric)
        });

        return Ok(adapters);
    }
    #[cfg(not(windows))]
    {
        Ok(Vec::new())
    }
}

/// Refresh adapter list in AppState and ensure selected_adapter_index points to a real LAN adapter.
pub async fn refresh_adapters_in_state(state: &AppState) -> Result<Option<NetworkAdapterInfo>> {
    let adapters = list_lan_adapters().await?;
    let mut s = state.inner.write().await;
    s.adapters = adapters.clone();

    let chosen = s
        .selected_adapter_index
        .and_then(|idx| adapters.iter().find(|a| a.interface_index == idx).cloned())
        .or_else(|| adapters.first().cloned());

    if let Some(ref a) = chosen {
        s.selected_adapter_index = Some(a.interface_index);
        s.local_ip = a.ip.clone();
        s.subnet_prefix = a.subnet_prefix;
    } else if let Ok(ip) = local_ip_address::local_ip() {
        s.local_ip = ip.to_string();
    }

    Ok(chosen)
}

/// Run LAN Health Check against the selected physical adapter, flagging virtual/VPN conflicts.
pub async fn run_lan_health_check(state: &AppState) -> Result<LanHealthReport> {
    let adapter = refresh_adapters_in_state(state).await?;
    let (all_adapters, peer_count) = {
        let s = state.inner.read().await;
        (s.adapters.clone(), s.peers.len())
    };

    let virtual_adapters_detected: Vec<String> = all_adapters
        .iter()
        .filter(|a| a.is_virtual)
        .map(|a| format!("{} ({})", a.name, a.ip))
        .collect();

    let mut warnings = Vec::new();
    let mut is_private = false;
    let mut metric_ok = false;

    if let Some(ref a) = adapter {
        is_private = a.network_category.eq_ignore_ascii_case("Private");
        metric_ok = a.interface_metric <= 5;
        if a.is_virtual {
            warnings.push(format!(
                "Selected adapter '{}' ({}) is virtual/VPN. Switch to your physical Wi-Fi or Ethernet adapter in the top bar.",
                a.name, a.ip
            ));
        }
        if !is_private {
            warnings.push(format!(
                "Active network '{}' is set to Public — Windows Firewall blocks inbound ping & LAN game hosting.",
                a.name
            ));
        }
        if !metric_ok {
            warnings.push(format!(
                "Adapter metric is {} (recommended: 1) so games bypass Radmin/Proton/WSL virtual adapters.",
                a.interface_metric
            ));
        }
    } else {
        warnings.push("No active physical Wi-Fi or Ethernet IPv4 adapter detected.".to_string());
    }

    if !virtual_adapters_detected.is_empty() {
        warnings.push(format!(
            "Active virtual/VPN adapter(s) detected: {}. LanGuard automatically bypasses them for discovery/ping; click 'Fix All LAN Issues' so games bypass them too.",
            virtual_adapters_detected.join(", ")
        ));
    }

    let ap_isolation_suspected = adapter.is_some() && peer_count == 0;
    if ap_isolation_suspected {
        warnings.push(
            "No other LanGuard peers detected yet. Click Refresh, or ensure AP Isolation is off on the hotspot/router."
                .to_string(),
        );
    }

    let summary = if warnings.is_empty() {
        "All LAN checks passed — ready to play.".to_string()
    } else {
        format!(
            "{} item(s) to check — click Fix All LAN Issues to repair automatically.",
            warnings.len()
        )
    };

    Ok(LanHealthReport {
        adapter,
        virtual_adapters_detected,
        is_private_network: is_private,
        metric_optimized: metric_ok,
        ap_isolation_suspected,
        warnings,
        summary,
    })
}

/// Auto-fix all common LAN issues on the selected physical adapter:
/// 1. Snapshot original metric + profile category for zero-junk restore on exit.
/// 2. Switch Public -> Private network profile.
/// 3. Set physical adapter Interface Metric = 1 (beats Radmin, ProtonVPN, WSL, VirtualBox).
/// 4. Add temporary Private-LAN firewall allow rules for Inbound Ping (ICMPv4) and LanGuard
///    discovery/ping/file-drop ports (fixes one-way 'Request timed out' pings; auto-deleted on exit!).

#[cfg(windows)]
async fn run_powershell_elevated(script: &str) -> Result<()> {
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let tmp = std::env::temp_dir().join(format!("languard_fix_{}.ps1", uuid::Uuid::new_v4()));
    std::fs::write(&tmp, script)?;
    let tmp_str = tmp.to_string_lossy().replace('\'', "''");
    let wrapper = format!(
        "$p = Start-Process powershell -Verb RunAs -WindowStyle Hidden -PassThru -Wait -ArgumentList '-NoProfile','-ExecutionPolicy','Bypass','-File','{}'; exit $p.ExitCode",
        tmp_str
    );
    let out = tokio::process::Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", &wrapper])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .await;
    let _ = std::fs::remove_file(&tmp);
    let out = out?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        if err.is_empty() {
            anyhow::bail!("Administrator permission was cancelled or denied.");
        }
        anyhow::bail!("Elevated LAN fix failed: {}", err);
    }
    Ok(())
}

pub async fn auto_fix_lan_issues(state: &AppState) -> Result<String> {
    let Some(adapter) = refresh_adapters_in_state(state).await? else {
        anyhow::bail!("No active physical Wi-Fi or Ethernet adapter found.");
    };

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
            r#"
Set-NetConnectionProfile -InterfaceIndex {idx} -NetworkCategory Private -ErrorAction SilentlyContinue
Set-NetIPInterface -InterfaceIndex {idx} -InterfaceMetric 1 -ErrorAction Stop
Remove-NetFirewallRule -DisplayName 'LanGuard-Temp-*' -ErrorAction SilentlyContinue
New-NetFirewallRule -DisplayName 'LanGuard-Temp-ICMPv4-In' -Direction Inbound -Protocol ICMPv4 -IcmpType 8 -RemoteAddress LocalSubnet -Action Allow -Profile Any | Out-Null
New-NetFirewallRule -DisplayName 'LanGuard-Temp-UDP-In' -Direction Inbound -Protocol UDP -LocalPort 45454,45455 -RemoteAddress LocalSubnet -Action Allow -Profile Any | Out-Null
New-NetFirewallRule -DisplayName 'LanGuard-Temp-FileDrop-In' -Direction Inbound -Protocol TCP -LocalPort 45457,45458 -RemoteAddress LocalSubnet -Action Allow -Profile Any | Out-Null
"#,
            idx = adapter.interface_index
        );
        // Try directly first (if already Admin); if Access Denied, elevate via on-demand UAC prompt
        if run_powershell(&script).await.is_err() {
            run_powershell_elevated(&script).await?;
        }
    }

    Ok(format!(
        "Fixed '{}' ({}): Private profile enabled, Metric=1 (bypasses Radmin/VPN), and temporary 2-way Ping + LAN rules enabled (auto-cleaned on exit).",
        adapter.name, adapter.ip
    ))
}

/// Restore original interface metric, network category, and delete all temporary LanGuard firewall rules.
pub async fn restore_network_snapshot() -> Result<()> {
    #[cfg(windows)]
    {
        let _ = run_powershell(
            "Remove-NetFirewallRule -DisplayName 'LanGuard-Temp-*' -ErrorAction SilentlyContinue",
        )
        .await;
    }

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
/// immediately restored and temporary network tweaks are rolled back.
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
                    let _ = apply_local_policy_now(&state, InternetPolicy::FullInternet).await;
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
