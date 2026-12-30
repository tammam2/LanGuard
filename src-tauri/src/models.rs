use serde::{Deserialize, Serialize};
use std::collections::HashMap;

fn default_compression_mode() -> String {
    "auto".to_string()
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "mode", rename_all = "snake_case")]
pub enum InternetPolicy {
    BlockAll,
    TimedPeek {
        until_unix: i64,
    },
    AppWhitelist {
        apps: Vec<String>,
        until_unix: Option<i64>,
    },
    FullInternet,
}

impl Default for InternetPolicy {
    fn default() -> Self {
        Self::FullInternet
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppSettings {
    pub device_name: String,
    pub receive_folder: Option<String>,
    pub receive_policy: String,   // "always_ask" | "auto_trusted" | "auto_all"
    pub duplicate_policy: String, // "auto_rename" | "overwrite"
    pub auto_sort_subfolders: bool,
    #[serde(default)]
    pub max_transfer_mbps: Option<u32>,
    #[serde(default = "default_compression_mode")]
    pub compression_mode: String,
    #[serde(default = "default_true")]
    pub allow_legacy_plaintext: bool,
    #[serde(default)]
    pub allow_browser_uploads: bool,
    #[serde(default)]
    pub trusted_peer_certs: HashMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CertInfo {
    pub fingerprint: String,
    pub pairing_code: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActiveGameServer {
    pub game_name: String,
    pub ip: String,
    pub port: u16,
    pub protocol: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PeerInfo {
    pub peer_id: String,
    pub username: String,
    pub hostname: String,
    pub ip: String,
    pub ping_ms: Option<f64>,
    pub jitter_ms: Option<f64>,
    pub packet_loss_pct: f64,
    pub data_blocked: bool,
    pub active_games: Vec<ActiveGameServer>,
    pub last_seen_unix: i64,
    #[serde(default)]
    pub device_type: String,
    #[serde(default)]
    pub tls_port: Option<u16>,
    #[serde(default)]
    pub cert_fingerprint: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BlockedAppEvent {
    pub id: String,
    pub app_name: String,
    pub app_path: String,
    pub is_known_launcher: bool,
    pub launcher_label: Option<String>,
    pub blocked_count: u64,
    pub last_seen_unix: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GameProfile {
    pub id: String,
    pub name: String,
    pub exe_path: String,
    pub lan_ports: Vec<u16>,
    pub needs_auth_peek: bool,
    pub auth_launcher: Option<String>,
    pub unblocked_in_session: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NetworkAdapterInfo {
    pub name: String,
    pub description: String,
    pub interface_index: u32,
    pub ip: String,
    pub subnet_prefix: u8,
    pub gateway: Option<String>,
    pub ssid: Option<String>,
    pub network_category: String,
    pub interface_metric: u32,
    pub is_wifi: bool,
    pub is_virtual: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LanHealthReport {
    pub adapter: Option<NetworkAdapterInfo>,
    pub virtual_adapters_detected: Vec<String>,
    pub is_private_network: bool,
    pub metric_optimized: bool,
    pub ap_isolation_suspected: bool,
    pub warnings: Vec<String>,
    pub summary: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct TrafficStats {
    pub rx_bytes_per_sec: u64,
    pub tx_bytes_per_sec: u64,
    pub active_transfer_bps: u64,
    pub monitored_adapter: Option<String>,
    pub lan_bytes_per_sec: u64,
    pub internet_bytes_per_sec: u64,
    pub total_lan_bytes: u64,
    pub total_blocked_attempts: u64,
    pub data_blocker_active: bool,
    pub failsafe_armed: bool,
    pub locked_ssid: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileTransferProgress {
    pub transfer_id: String,
    pub batch_id: Option<String>,
    pub batch_total: Option<u64>,
    pub filename: String,
    pub is_folder: bool,
    pub is_text: bool,
    pub text_content: Option<String>,
    pub files_transferred: u64,
    pub total_files: u64,
    pub peer_name: String,
    pub peer_ip: String,
    pub direction: String,
    pub bytes_transferred: u64,
    pub total_bytes: u64,
    pub speed_bps: u64,
    pub eta_secs: Option<u64>,
    pub status: String,
    pub saved_path: Option<String>,
    #[serde(default)]
    pub paused: bool,
    #[serde(default)]
    pub peer_paused: bool,
    #[serde(default)]
    pub can_retry: bool,
    #[serde(default)]
    pub source_paths: Vec<String>,
    #[serde(default)]
    pub sha256_verified: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PendingIncomingTransfer {
    pub transfer_id: String,
    pub batch_id: Option<String>,
    pub batch_total: Option<u64>,
    pub filename: String,
    pub is_folder: bool,
    pub total_bytes: u64,
    pub file_count: u64,
    pub sender_name: String,
    pub sender_ip: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct HotspotStatus {
    pub active: bool,
    pub mode: String,
    pub band: String,
    pub ssid: String,
    pub password: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct SelfShareStatus {
    pub active: bool,
    pub url: String,
    pub port: u16,
    pub filename: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateInfo {
    pub version: String,
    pub download_url: String,
    pub asset_name: String,
    pub release_notes: String,
    pub html_url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct UpdateState {
    pub checking: bool,
    pub available: Option<UpdateInfo>,
    pub downloading: bool,
    pub progress_pct: u8,
    pub status_msg: Option<String>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppSnapshot {
    pub peer_id: String,
    pub username: String,
    pub hostname: String,
    pub local_ip: String,
    pub selected_adapter_index: Option<u32>,
    pub adapters: Vec<NetworkAdapterInfo>,
    pub data_blocker_active: bool,
    pub policy: InternetPolicy,
    pub broadcast_relay_active: bool,
    pub unblocked_exes: Vec<String>,
    pub peers: Vec<PeerInfo>,
    pub blocked_apps: Vec<BlockedAppEvent>,
    pub traffic: TrafficStats,
    pub hotspot: HotspotStatus,
    pub self_share: SelfShareStatus,
    pub pending_incoming: Vec<PendingIncomingTransfer>,
    pub settings: AppSettings,
    pub effective_drops_folder: String,
    pub update: UpdateState,
    pub browser_upload_pin: Option<String>,
}

#[derive(Debug, Clone)]
pub enum UiEvent {
    StateChanged,
    Toast { message: String, is_error: bool },
    IncomingTransfer(PendingIncomingTransfer),
    PendingCleared,
    SmartAuthDetected(BlockedAppEvent),
}
