use super::desktop::destroy_notify_popup;
use crate::actions;
use crate::models::{AppSettings, AppSnapshot, CertInfo, GameProfile, UiEvent};
use crate::profiles;
use crate::state::AppState;
use tauri::AppHandle;
use uuid::Uuid;

pub(super) async fn patch_settings<F>(state: &AppState, patch: F) -> Result<(), String>
where
    F: FnOnce(&mut AppSettings) + Send,
{
    let mut updated = state.inner.read().await.settings.clone();
    patch(&mut updated);
    actions::update_settings(state, updated)
        .await
        .map_err(|e| e.to_string())
}

pub(super) async fn trigger_local_auth_peek(
    state: &AppState,
    duration_secs: u64,
    app_path: Option<String>,
) -> Result<AppSnapshot, String> {
    if let Some(p) = app_path {
        if !p.trim().is_empty() {
            let _ = actions::unblock_game_exe(state, p).await;
        }
    }
    actions::trigger_local_auth_peek(state, duration_secs)
        .await
        .map_err(|e| e.to_string())?;
    Ok(state.snapshot().await)
}

pub(super) async fn respond_incoming_transfer(
    app: &AppHandle,
    state: &AppState,
    transfer_id: String,
    accept: bool,
    trust_sender: Option<bool>,
) -> Result<AppSnapshot, String> {
    actions::respond_incoming_transfer(
        state,
        transfer_id,
        accept,
        trust_sender.unwrap_or(false),
    )
    .await;

    // Destroy on-demand popup window immediately if no pending transfers remain (0 MB idle RAM)
    if state.inner.read().await.pending_incoming.is_empty() {
        destroy_notify_popup(app);
    }

    Ok(state.snapshot().await)
}

pub(super) async fn open_drops_folder(state: &AppState) -> String {
    let dir = state.effective_drops_dir().await;
    let s = dir.to_string_lossy().to_string();
    actions::open_path_in_shell(&s);
    s
}

pub(super) async fn save_game_profile(
    state: &AppState,
    name: String,
    exe_path: String,
    lan_ports: Vec<u16>,
    needs_auth_peek: bool,
    auth_launcher: Option<String>,
) -> Vec<GameProfile> {
    let prof = GameProfile {
        id: Uuid::new_v4().to_string(),
        name,
        exe_path,
        lan_ports,
        needs_auth_peek,
        auth_launcher,
        unblocked_in_session: false,
    };
    let mut s = state.inner.write().await;
    s.profiles.push(prof);
    let _ = profiles::save_profiles(&s.profiles);
    let out = s.profiles.clone();
    drop(s);
    state.emit_ui(UiEvent::StateChanged);
    out
}

pub(super) async fn trust_peer_cert(
    state: &AppState,
    peer_id: String,
    fingerprint: String,
) -> Result<(), String> {
    let pid = peer_id.trim().to_string();
    let fp = fingerprint.trim().to_lowercase();
    if pid.is_empty() || fp.is_empty() {
        return Err("Peer ID and fingerprint are required.".to_string());
    }
    patch_settings(state, move |s| {
        s.trusted_peer_certs.insert(pid, fp);
    })
    .await
}

pub(super) async fn remove_trusted_peer_cert(
    state: &AppState,
    peer_id: String,
) -> Result<(), String> {
    let pid = peer_id.trim().to_string();
    patch_settings(state, move |s| {
        s.trusted_peer_certs.remove(&pid);
    })
    .await
}

pub(super) fn get_self_cert_info(state: &AppState) -> Result<CertInfo, String> {
    let id = state
        .tls_identity
        .as_ref()
        .ok_or_else(|| "LAN TLS identity is not available.".to_string())?;
    Ok(CertInfo {
        fingerprint: id.fingerprint.clone(),
        pairing_code: id.pairing_code.clone(),
    })
}

pub(super) async fn get_browser_upload_pin(state: &AppState) -> String {
    state.browser_upload_pin.read().await.clone()
}
