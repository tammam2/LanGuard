#[cfg(windows)]
use super::{win_adapters, win_firewall};
use super::{pick_active_adapter, snapshot_file_path, NetworkSnapshot};
use crate::models::{LanHealthReport, NetworkAdapterInfo, UiEvent};
use crate::state::AppState;
use anyhow::Result;

pub async fn set_self_share_firewall_rule(enable: bool) -> Result<()> {
    #[cfg(windows)]
    {
        let _ = tokio::task::spawn_blocking(move || win_firewall::set_self_share_rule(enable)).await;
    }
    #[cfg(not(windows))]
    let _ = enable;
    Ok(())
}

pub async fn get_current_ssid() -> Option<String> {
    #[cfg(windows)]
    {
        tokio::task::spawn_blocking(win_adapters::get_current_ssid_native)
            .await
            .ok()
            .flatten()
    }
    #[cfg(not(windows))]
    {
        None
    }
}

pub async fn discover_adapters() -> Vec<NetworkAdapterInfo> {
    #[cfg(windows)]
    {
        let list = tokio::task::spawn_blocking(win_adapters::discover_adapters_native)
            .await
            .unwrap_or_default();
        if !list.is_empty() {
            return list;
        }
    }

    // Fallback via local-ip-address
    let ip = local_ip_address::local_ip()
        .map(|i| i.to_string())
        .unwrap_or_else(|_| "127.0.0.1".to_string());
    vec![NetworkAdapterInfo {
        name: "Default Adapter".to_string(),
        description: "Primary Network Interface".to_string(),
        interface_index: 1,
        ip,
        subnet_prefix: 24,
        gateway: None,
        ssid: None,
        network_category: "Private".to_string(),
        interface_metric: 25,
        is_wifi: true,
        is_virtual: false,
    }]
}

pub async fn refresh_adapters_in_state(state: &AppState) -> Vec<NetworkAdapterInfo> {
    let adapters = discover_adapters().await;
    let mut s = state.inner.write().await;
    s.adapters = adapters.clone();

    if let Some(a) = pick_active_adapter(&adapters, s.selected_adapter_index) {
        s.selected_adapter_index = Some(a.interface_index);
        s.local_ip = a.ip.clone();
        s.subnet_prefix = a.subnet_prefix;
    }
    adapters
}

pub async fn run_health_check(state: &AppState) -> LanHealthReport {
    let adapters = refresh_adapters_in_state(state).await;
    let (selected_idx, peer_count) = {
        let s = state.inner.read().await;
        (s.selected_adapter_index, s.peers.len())
    };

    let selected = pick_active_adapter(&adapters, selected_idx).cloned();

    let virtual_adapters: Vec<String> = adapters
        .iter()
        .filter(|a| a.is_virtual)
        .map(|a| format!("{} ({})", a.name, a.ip))
        .collect();

    let mut warnings = Vec::new();
    let is_private = selected
        .as_ref()
        .map(|a| a.network_category.eq_ignore_ascii_case("Private"))
        .unwrap_or(false);
    let metric_ok = selected
        .as_ref()
        .map(|a| a.interface_metric <= 5)
        .unwrap_or(false);

    if let Some(ref a) = selected {
        if !is_private {
            warnings.push(format!(
                "Adapter '{}' is set to '{}' profile — Windows blocks Ping & LAN games on Public Wi-Fi.",
                a.name, a.network_category
            ));
        }
        if !metric_ok {
            warnings.push(format!(
                "Adapter '{}' priority metric is {} (recommended: 1 so games bypass VPN/virtual adapters).",
                a.name, a.interface_metric
            ));
        }
    } else {
        warnings.push("No active IPv4 network adapter detected.".to_string());
    }

    if !virtual_adapters.is_empty() {
        warnings.push(format!(
            "Active virtual/VPN adapter(s) detected: {}. Click 'Fix All LAN Issues' so games bind to your physical adapter.",
            virtual_adapters.join(", ")
        ));
    }

    let ap_iso = peer_count == 0;
    if ap_iso {
        warnings.push(
            "No other LanGuard peers detected yet. Click Refresh, or ensure AP Isolation is off on the hotspot/router."
                .to_string(),
        );
    }

    let summary = if is_private && metric_ok && peer_count > 0 {
        "LAN Ready — Private profile, priority Metric 1, peers reachable.".to_string()
    } else if is_private && metric_ok {
        "Local adapter optimized (Private + Metric 1). Waiting for LAN peers.".to_string()
    } else {
        "LAN tweaks recommended — click 'Fix All LAN Issues'.".to_string()
    };

    LanHealthReport {
        adapter: selected,
        virtual_adapters_detected: virtual_adapters,
        is_private_network: is_private,
        metric_optimized: metric_ok,
        ap_isolation_suspected: ap_iso,
        warnings,
        summary,
    }
}

pub async fn fix_all_lan_issues(state: &AppState) -> Result<LanHealthReport> {
    let adapters = refresh_adapters_in_state(state).await;
    let selected_idx = state.inner.read().await.selected_adapter_index;
    let target = pick_active_adapter(&adapters, selected_idx)
        .cloned()
        .ok_or_else(|| anyhow::anyhow!("No active network adapter found to optimize."))?;

    let snap_path = snapshot_file_path();
    if !snap_path.exists() {
        let snap = NetworkSnapshot {
            interface_index: target.interface_index,
            original_metric: target.interface_metric,
            original_category: target.network_category.clone(),
            firewall_rules_added: true,
        };
        if let Ok(json) = serde_json::to_string_pretty(&snap) {
            let _ = std::fs::write(&snap_path, json);
        }
    }

    #[cfg(windows)]
    {
        let idx = target.interface_index;
        tokio::task::spawn_blocking(move || {
            win_adapters::set_connected_networks_category_native(true);
            win_adapters::set_interface_metric_native(idx, 1, false);
            win_firewall::install_lan_firewall_rules();
        })
        .await?;
    }

    let report = run_health_check(state).await;
    state.emit_ui(UiEvent::StateChanged);
    Ok(report)
}

pub async fn restore_network_snapshot() -> Result<()> {
    let snap_path = snapshot_file_path();
    if !snap_path.exists() {
        #[cfg(windows)]
        {
            let _ = tokio::task::spawn_blocking(win_firewall::remove_lan_firewall_rules).await;
        }
        return Ok(());
    }

    let raw = std::fs::read_to_string(&snap_path).unwrap_or_default();
    if let Ok(snap) = serde_json::from_str::<NetworkSnapshot>(&raw) {
        #[cfg(windows)]
        {
            tokio::task::spawn_blocking(move || {
                win_firewall::remove_lan_firewall_rules();
                win_adapters::set_interface_metric_native(
                    snap.interface_index,
                    snap.original_metric,
                    true,
                );
                if snap.original_category.eq_ignore_ascii_case("Public") {
                    win_adapters::set_connected_networks_category_native(false);
                }
            })
            .await?;
        }
        #[cfg(not(windows))]
        let _ = snap;
    }

    let _ = std::fs::remove_file(&snap_path);
    Ok(())
}
