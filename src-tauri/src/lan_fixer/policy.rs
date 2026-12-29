use super::health::{get_current_ssid, restore_network_snapshot};
use crate::models::{InternetPolicy, UiEvent};
use crate::state::AppState;
use anyhow::Result;
use chrono::Utc;
use std::time::Duration;

async fn apply_local_policy_core(state: &AppState, policy: InternetPolicy) -> Result<()> {
    let unblocked = state.inner.read().await.unblocked_exes.clone();

    {
        let mut wfp = state.wfp.lock().await;
        match &policy {
            InternetPolicy::BlockAll => {
                wfp.enable_lan_only_block()?;
                for exe in &unblocked {
                    let _ = wfp.allow_app_internet(exe);
                }
            }
            InternetPolicy::TimedPeek { .. } => {
                let _ = wfp.disable_lan_only_block();
            }
            InternetPolicy::AppWhitelist { apps, .. } => {
                wfp.enable_lan_only_block()?;
                let mut combined = unblocked.clone();
                for a in apps {
                    if !combined.iter().any(|x| x.eq_ignore_ascii_case(a)) {
                        combined.push(a.clone());
                    }
                }
                for exe in &combined {
                    let _ = wfp.allow_app_internet(exe);
                }
            }
            InternetPolicy::FullInternet => {
                let _ = wfp.disable_lan_only_block();
            }
        }
    }

    let blocking = matches!(
        policy,
        InternetPolicy::BlockAll | InternetPolicy::AppWhitelist { .. }
    );
    let ssid = if blocking {
        get_current_ssid().await
    } else {
        None
    };

    {
        let mut s = state.inner.write().await;
        s.data_blocker_active = blocking;
        s.policy = policy.clone();
        s.traffic.data_blocker_active = blocking;
        s.locked_ssid = ssid.clone();
        s.traffic.locked_ssid = ssid;
    }
    state.emit_ui(UiEvent::StateChanged);
    Ok(())
}

pub async fn apply_local_policy_now(state: &AppState, policy: InternetPolicy) -> Result<()> {
    apply_local_policy_core(state, policy.clone()).await?;

    if let InternetPolicy::TimedPeek { until_unix } = policy {
        let wait_secs = (until_unix - Utc::now().timestamp()).max(1) as u64;
        let st_clone = state.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_secs(wait_secs)).await;
            let still_peeking = matches!(
                st_clone.inner.read().await.policy,
                InternetPolicy::TimedPeek { until_unix: u } if u == until_unix
            );
            if still_peeking {
                let _ = apply_local_policy_core(&st_clone, InternetPolicy::BlockAll).await;
                st_clone.emit_ui(UiEvent::Toast {
                    message: "Smart Auth Peek ended — Internet Data Block re-engaged.".to_string(),
                    is_error: false,
                });
            }
        });
    }

    Ok(())
}

/// Auto-Fail-Safe (Dead-Man's Switch):
/// Watches the active Wi-Fi SSID every 3 seconds via native Win32 WLAN API.
pub fn spawn_ssid_failsafe_watcher(state: AppState) {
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
                    state.emit_ui(UiEvent::Toast {
                        message: format!(
                            "Wi-Fi changed from '{}'. Dead-Man's Switch restored full internet.",
                            locked_ssid
                        ),
                        is_error: false,
                    });
                }
            }
        }
    });
}
