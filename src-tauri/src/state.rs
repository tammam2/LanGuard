use crate::models::*;
use crate::settings::{default_drops_dir, load_settings};
use crate::wfp_engine::WfpEngine;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use tokio::sync::{broadcast, oneshot, watch, Mutex, RwLock};
use uuid::Uuid;

pub struct InnerState {
    pub peer_id: String,
    pub username: String,
    pub hostname: String,
    pub local_ip: String,
    pub subnet_prefix: u8,
    pub selected_adapter_index: Option<u32>,
    pub adapters: Vec<NetworkAdapterInfo>,
    pub policy: InternetPolicy,
    pub data_blocker_active: bool,
    pub broadcast_relay_active: bool,
    pub unblocked_exes: Vec<String>,
    pub peers: HashMap<String, PeerInfo>,
    pub blocked_apps: HashMap<String, BlockedAppEvent>,
    pub traffic: TrafficStats,
    pub hotspot: HotspotStatus,
    pub self_share: SelfShareStatus,
    pub profiles: Vec<GameProfile>,
    pub transfers: Vec<FileTransferProgress>,
    pub pending_incoming: Vec<PendingIncomingTransfer>,
    pub locked_ssid: Option<String>,
    pub active_games: Vec<ActiveGameServer>,
    pub settings: AppSettings,
    pub update: UpdateState,
}

#[derive(Clone)]
pub struct AppState {
    pub inner: Arc<RwLock<InnerState>>,
    pub wfp: Arc<Mutex<WfpEngine>>,
    pub hotspot_stop: Arc<Mutex<Option<std::sync::mpsc::Sender<()>>>>,
    pub self_share_stop: Arc<Mutex<Option<oneshot::Sender<()>>>>,
    pub pending_approvals: Arc<Mutex<HashMap<String, oneshot::Sender<bool>>>>,
    pub pending_batch_approvals: Arc<Mutex<HashMap<String, watch::Sender<Option<bool>>>>>,
    pub auto_accept_ips: Arc<Mutex<HashMap<String, i64>>>,
    pub accepted_batches: Arc<Mutex<HashMap<String, i64>>>,
    pub rejected_batches: Arc<Mutex<HashMap<String, i64>>>,
    pub cancel_flags: Arc<Mutex<HashMap<String, Arc<AtomicBool>>>>,
    pub pause_flags: Arc<Mutex<HashMap<String, Arc<AtomicBool>>>>,
    pub tls_identity: Option<Arc<crate::lan_tls::TlsIdentity>>,
    pub browser_upload_pin: Arc<RwLock<String>>,
    pub ui_tx: broadcast::Sender<UiEvent>,
    pub rt: Arc<tokio::runtime::Runtime>,
}

impl AppState {
    pub fn new(rt: Arc<tokio::runtime::Runtime>) -> Self {
        let hostname = std::env::var("COMPUTERNAME")
            .or_else(|_| std::env::var("HOSTNAME"))
            .unwrap_or_else(|_| "Gaming-PC".to_string());
        let settings = load_settings();
        let username = settings.device_name.clone();
        let profiles = crate::profiles::load_profiles();
        let (ui_tx, _) = broadcast::channel(512);
        let tls_identity = crate::lan_tls::load_or_create_identity().ok().map(Arc::new);
        let pin_uuid = Uuid::new_v4();
        let pin_bytes = pin_uuid.as_bytes();
        let browser_pin = format!(
            "{:04}",
            u16::from_be_bytes([pin_bytes[0], pin_bytes[1]]) % 10_000
        );

        let inner = InnerState {
            peer_id: Uuid::new_v4().to_string(),
            username,
            hostname,
            local_ip: "Detecting...".to_string(),
            subnet_prefix: 24,
            selected_adapter_index: None,
            adapters: Vec::new(),
            policy: InternetPolicy::FullInternet,
            data_blocker_active: false,
            broadcast_relay_active: false,
            unblocked_exes: Vec::new(),
            peers: HashMap::new(),
            blocked_apps: HashMap::new(),
            traffic: TrafficStats {
                failsafe_armed: true,
                ..Default::default()
            },
            hotspot: HotspotStatus::default(),
            self_share: SelfShareStatus::default(),
            profiles,
            transfers: Vec::new(),
            pending_incoming: Vec::new(),
            locked_ssid: None,
            active_games: Vec::new(),
            settings,
            update: UpdateState::default(),
        };

        Self {
            inner: Arc::new(RwLock::new(inner)),
            wfp: Arc::new(Mutex::new(WfpEngine::new())),
            hotspot_stop: Arc::new(Mutex::new(None)),
            self_share_stop: Arc::new(Mutex::new(None)),
            pending_approvals: Arc::new(Mutex::new(HashMap::new())),
            pending_batch_approvals: Arc::new(Mutex::new(HashMap::new())),
            auto_accept_ips: Arc::new(Mutex::new(HashMap::new())),
            accepted_batches: Arc::new(Mutex::new(HashMap::new())),
            rejected_batches: Arc::new(Mutex::new(HashMap::new())),
            cancel_flags: Arc::new(Mutex::new(HashMap::new())),
            pause_flags: Arc::new(Mutex::new(HashMap::new())),
            tls_identity,
            browser_upload_pin: Arc::new(RwLock::new(browser_pin)),
            ui_tx,
            rt,
        }
    }

    pub fn emit_ui(&self, ev: UiEvent) {
        let _ = self.ui_tx.send(ev);
    }

    pub async fn effective_drops_dir(&self) -> PathBuf {
        let custom = self.inner.read().await.settings.receive_folder.clone();
        let dir = match custom {
            Some(p) if !p.trim().is_empty() => PathBuf::from(p.trim()),
            _ => default_drops_dir(),
        };
        let _ = std::fs::create_dir_all(&dir);
        dir
    }

    pub async fn snapshot(&self) -> AppSnapshot {
        let upload_pin = self.browser_upload_pin.read().await.clone();
        let s = self.inner.read().await;
        let mut peers: Vec<PeerInfo> = s.peers.values().cloned().collect();
        peers.sort_by(|a, b| a.username.to_lowercase().cmp(&b.username.to_lowercase()));

        let mut blocked_apps: Vec<BlockedAppEvent> = s.blocked_apps.values().cloned().collect();
        blocked_apps.sort_by(|a, b| b.last_seen_unix.cmp(&a.last_seen_unix));

        let eff_dir = match &s.settings.receive_folder {
            Some(p) if !p.trim().is_empty() => p.trim().to_string(),
            _ => default_drops_dir().to_string_lossy().to_string(),
        };

        AppSnapshot {
            peer_id: s.peer_id.clone(),
            username: s.username.clone(),
            hostname: s.hostname.clone(),
            local_ip: s.local_ip.clone(),
            selected_adapter_index: s.selected_adapter_index,
            adapters: s.adapters.clone(),
            data_blocker_active: s.data_blocker_active,
            policy: s.policy.clone(),
            broadcast_relay_active: s.broadcast_relay_active,
            unblocked_exes: s.unblocked_exes.clone(),
            peers,
            blocked_apps,
            traffic: s.traffic.clone(),
            hotspot: s.hotspot.clone(),
            self_share: s.self_share.clone(),
            pending_incoming: s.pending_incoming.clone(),
            settings: s.settings.clone(),
            effective_drops_folder: eff_dir,
            update: s.update.clone(),
            browser_upload_pin: if s.settings.allow_browser_uploads {
                Some(upload_pin)
            } else {
                None
            },
        }
    }
}
