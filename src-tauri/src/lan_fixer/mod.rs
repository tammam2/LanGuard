#[cfg(windows)]
mod win_adapters;
#[cfg(windows)]
mod win_firewall;
mod health;
mod policy;

pub use health::{
    discover_adapters, fix_all_lan_issues, get_current_ssid, refresh_adapters_in_state,
    restore_network_snapshot, run_health_check, set_self_share_firewall_rule,
};
pub use policy::{apply_local_policy_now, spawn_ssid_failsafe_watcher};

use crate::models::NetworkAdapterInfo;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NetworkSnapshot {
    pub interface_index: u32,
    pub original_metric: u32,
    pub original_category: String,
    pub firewall_rules_added: bool,
}

pub(super) fn snapshot_file_path() -> PathBuf {
    let base = dirs::data_local_dir().unwrap_or_else(|| PathBuf::from("."));
    let dir = base.join("LanGuard");
    let _ = std::fs::create_dir_all(&dir);
    dir.join("network_snapshot.json")
}

pub(super) fn pick_active_adapter(
    adapters: &[NetworkAdapterInfo],
    selected_idx: Option<u32>,
) -> Option<&NetworkAdapterInfo> {
    selected_idx
        .and_then(|idx| adapters.iter().find(|a| a.interface_index == idx))
        .or_else(|| adapters.iter().find(|a| !a.is_virtual))
        .or_else(|| adapters.first())
}
