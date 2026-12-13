use crate::models::*;
use crate::wfp_engine::WfpEngine;
use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::{mpsc, Mutex, RwLock};
use uuid::Uuid;

pub struct InnerState {
    pub peer_id: String,
    pub username: String,
    pub hostname: String,
    pub local_ip: String,
    pub role: RoomRole,
    pub room_name: Option<String>,
    pub room_pin: Option<String>,
    pub host_ip: Option<String>,
    pub policy: InternetPolicy,
    pub data_blocker_active: bool,
    pub broadcast_relay_active: bool,
    pub unblocked_exes: Vec<String>,
    pub peers: HashMap<String, PeerInfo>,
    pub pending_requests: Vec<AccessRequest>,
    pub blocked_apps: HashMap<String, BlockedAppEvent>,
    pub traffic: TrafficStats,
    pub hotspot: HotspotStatus,
    pub profiles: Vec<GameProfile>,
    pub transfers: Vec<FileTransferProgress>,
    pub locked_ssid: Option<String>,
    pub active_games: Vec<ActiveGameServer>,
    pub client_policy_txs: HashMap<String, mpsc::UnboundedSender<String>>,
    pub host_outbound_tx: Option<mpsc::UnboundedSender<String>>,
}

#[derive(Clone)]
pub struct AppState {
    pub inner: Arc<RwLock<InnerState>>,
    pub wfp: Arc<Mutex<WfpEngine>>,
    pub hotspot_child: Arc<Mutex<Option<tokio::process::Child>>>,
}

impl AppState {
    pub fn new() -> Self {
        let hostname = std::env::var("COMPUTERNAME")
            .or_else(|_| std::env::var("HOSTNAME"))
            .unwrap_or_else(|_| "Gaming-PC".to_string());
        let username = std::env::var("USERNAME")
            .or_else(|_| std::env::var("USER"))
            .unwrap_or_else(|_| hostname.clone());
        let local_ip = local_ip_address::local_ip()
            .map(|ip| ip.to_string())
            .unwrap_or_else(|_| "127.0.0.1".to_string());

        let profiles = crate::profiles::load_profiles();

        let inner = InnerState {
            peer_id: Uuid::new_v4().to_string(),
            username,
            hostname,
            local_ip,
            role: RoomRole::Standalone,
            room_name: None,
            room_pin: None,
            host_ip: None,
            policy: InternetPolicy::FullInternet,
            data_blocker_active: false,
            broadcast_relay_active: false,
            unblocked_exes: Vec::new(),
            peers: HashMap::new(),
            pending_requests: Vec::new(),
            blocked_apps: HashMap::new(),
            traffic: TrafficStats {
                failsafe_armed: true,
                ..Default::default()
            },
            hotspot: HotspotStatus::default(),
            profiles,
            transfers: Vec::new(),
            locked_ssid: None,
            active_games: Vec::new(),
            client_policy_txs: HashMap::new(),
            host_outbound_tx: None,
        };

        Self {
            inner: Arc::new(RwLock::new(inner)),
            wfp: Arc::new(Mutex::new(WfpEngine::new())),
            hotspot_child: Arc::new(Mutex::new(None)),
        }
    }

    pub async fn snapshot(&self) -> RoomSnapshot {
        let s = self.inner.read().await;
        let mut peers: Vec<PeerInfo> = s.peers.values().cloned().collect();
        peers.sort_by(|a, b| a.username.to_lowercase().cmp(&b.username.to_lowercase()));

        let mut blocked_apps: Vec<BlockedAppEvent> = s.blocked_apps.values().cloned().collect();
        blocked_apps.sort_by(|a, b| b.last_seen_unix.cmp(&a.last_seen_unix));

        RoomSnapshot {
            peer_id: s.peer_id.clone(),
            username: s.username.clone(),
            hostname: s.hostname.clone(),
            local_ip: s.local_ip.clone(),
            role: s.role.clone(),
            room_name: s.room_name.clone(),
            room_pin: s.room_pin.clone(),
            host_ip: s.host_ip.clone(),
            data_blocker_active: s.data_blocker_active,
            policy: s.policy.clone(),
            broadcast_relay_active: s.broadcast_relay_active,
            unblocked_exes: s.unblocked_exes.clone(),
            peers,
            pending_requests: s.pending_requests.clone(),
            blocked_apps,
            traffic: s.traffic.clone(),
            hotspot: s.hotspot.clone(),
        }
    }
}
