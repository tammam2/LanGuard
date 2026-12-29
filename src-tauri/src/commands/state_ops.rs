use super::desktop::destroy_notify_popup;
use crate::actions;
use crate::models::{AppSettings, AppSnapshot, GameProfile, UiEvent};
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
