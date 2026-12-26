use crate::models::{HotspotStatus, UiEvent};
use crate::state::AppState;
use anyhow::Result;

/// Formats a clean Wi-Fi Direct SSID that Windows strictly accepts.
/// Windows `WiFiDirectAdvertisementPublisher` requires LegacySettings.Ssid to start with `DIRECT-XX-`.
fn format_wifi_direct_ssid(raw: &str) -> String {
    let cleaned: String = raw
        .trim()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_' || *c == ' ')
        .collect();
    let trimmed = cleaned.trim();
    let base = if trimmed.is_empty() {
        "LanGuard"
    } else {
        trimmed
    };
    let with_prefix = if base.len() >= 10
        && base.starts_with("DIRECT-")
        && base.as_bytes().get(9) == Some(&b'-')
    {
        base.to_string()
    } else {
        let stripped = base
            .strip_prefix("DIRECT-")
            .unwrap_or(base)
            .trim_start_matches('-');
        format!(
            "DIRECT-LG-{}",
            if stripped.is_empty() {
                "LanGuard"
            } else {
                stripped
            }
        )
    };
    with_prefix.chars().take(32).collect()
}

#[cfg(windows)]
mod win_native {
    use anyhow::{anyhow, Result};
    use std::sync::mpsc;
    use std::time::{Duration, Instant};
    use windows::core::{w, HSTRING};
    use windows::Devices::WiFiDirect::{
        WiFiDirectAdvertisementListenStateDiscoverability, WiFiDirectAdvertisementPublisher,
        WiFiDirectAdvertisementPublisherStatus,
    };
    use windows::Networking::Connectivity::NetworkInformation;
    use windows::Networking::NetworkOperators::{
        NetworkOperatorTetheringManager, TetheringOperationStatus, TetheringOperationalState,
        TetheringWiFiBand,
    };
    use windows::Security::Credentials::PasswordCredential;
    use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};
    use windows::Win32::System::Services::{
        CloseServiceHandle, ControlService, OpenSCManagerW, OpenServiceW, QueryServiceStatus,
        StartServiceW, SC_MANAGER_CONNECT, SERVICE_CONTROL_STOP, SERVICE_QUERY_STATUS,
        SERVICE_RUNNING, SERVICE_START, SERVICE_STATUS, SERVICE_STOP,
    };

    fn init_mta() {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
    }

    /// Starts or stops the Windows Mobile Hotspot Service (`icssvc`) via native Win32 SCM.
    pub fn control_icssvc(start: bool) -> bool {
        unsafe {
            let Ok(scm) = OpenSCManagerW(None, None, SC_MANAGER_CONNECT) else {
                return false;
            };
            let access = SERVICE_QUERY_STATUS | if start { SERVICE_START } else { SERVICE_STOP };
            let Ok(svc) = OpenServiceW(scm, w!("icssvc"), access) else {
                let _ = CloseServiceHandle(scm);
                return false;
            };

            let mut changed = false;
            let mut status = SERVICE_STATUS::default();
            if QueryServiceStatus(svc, &mut status).is_ok() {
                if start {
                    if status.dwCurrentState != SERVICE_RUNNING {
                        let _ = StartServiceW(svc, None);
                        changed = true;
                    }
                } else if status.dwCurrentState == SERVICE_RUNNING {
                    let mut stop_status = SERVICE_STATUS::default();
                    if ControlService(svc, SERVICE_CONTROL_STOP, &mut stop_status).is_ok() {
                        changed = true;
                    }
                }
            }

            let _ = CloseServiceHandle(svc);
            let _ = CloseServiceHandle(scm);
            changed
        }
    }

    /// Stops Windows Mobile Hotspot gracefully via WinRT + force-stops `icssvc` if still active.
    pub fn stop_windows_hotspot_native() -> bool {
        init_mta();
        let mut released = false;

        if let Ok(profile) = NetworkInformation::GetInternetConnectionProfile() {
            if let Ok(mgr) = NetworkOperatorTetheringManager::CreateFromConnectionProfile(&profile) {
                if mgr.TetheringOperationalState().ok() == Some(TetheringOperationalState::On) {
                    if let Ok(op) = mgr.StopTetheringAsync() {
                        let _ = op.get();
                        released = true;
                    }
                }
            }
        }

        if !released {
            if let Ok(profiles) = NetworkInformation::GetConnectionProfiles() {
                let count = profiles.Size().unwrap_or(0);
                for i in 0..count {
                    if let Ok(profile) = profiles.GetAt(i) {
                        if let Ok(mgr) =
                            NetworkOperatorTetheringManager::CreateFromConnectionProfile(&profile)
                        {
                            if mgr.TetheringOperationalState().ok()
                                == Some(TetheringOperationalState::On)
                            {
                                if let Ok(op) = mgr.StopTetheringAsync() {
                                    let _ = op.get();
                                    released = true;
                                    break;
                                }
                            }
                        }
                    }
                }
            }
        }

        if control_icssvc(false) {
            released = true;
        }
        released
    }

    /// Starts Windows Mobile Hotspot via native WinRT `NetworkOperatorTetheringManager`.
    pub fn start_windows_hotspot_native(
        ssid: String,
        password: String,
        band: String,
    ) -> Result<(String, String)> {
        init_mta();
        let _ = control_icssvc(true);

        let profile = NetworkInformation::GetInternetConnectionProfile()
            .ok()
            .or_else(|| {
                NetworkInformation::GetConnectionProfiles()
                    .ok()
                    .and_then(|list| list.GetAt(0).ok())
            })
            .ok_or_else(|| {
                anyhow!(
                    "Windows Mobile Hotspot requires at least one active network profile. Use Offline Wi-Fi Direct when completely disconnected."
                )
            })?;

        let mgr = NetworkOperatorTetheringManager::CreateFromConnectionProfile(&profile)
            .map_err(|e| anyhow!("Failed to create TetheringManager: {}", e))?;

        if mgr.TetheringOperationalState().ok() == Some(TetheringOperationalState::On) {
            if let Ok(op) = mgr.StopTetheringAsync() {
                let _ = op.get();
            }
            std::thread::sleep(Duration::from_millis(500));
        }

        let cfg = mgr
            .GetCurrentAccessPointConfiguration()
            .map_err(|e| anyhow!("Failed to read hotspot config: {}", e))?;
        cfg.SetSsid(&HSTRING::from(&ssid))
            .map_err(|e| anyhow!("Invalid SSID: {}", e))?;
        cfg.SetPassphrase(&HSTRING::from(&password))
            .map_err(|e| anyhow!("Invalid passphrase: {}", e))?;

        let winrt_band = match band.as_str() {
            "2.4ghz" => TetheringWiFiBand::TwoPointFourGigahertz,
            "5ghz" => TetheringWiFiBand::FiveGigahertz,
            _ => TetheringWiFiBand::Auto,
        };
        if cfg.SetBand(winrt_band).is_err() {
            let _ = cfg.SetBand(TetheringWiFiBand::Auto);
        }

        mgr.ConfigureAccessPointAsync(&cfg)
            .map_err(|e| anyhow!("ConfigureAccessPointAsync failed: {}", e))?
            .get()
            .map_err(|e| anyhow!("Failed to apply hotspot config: {}", e))?;

        let res = mgr
            .StartTetheringAsync()
            .map_err(|e| anyhow!("StartTetheringAsync failed: {}", e))?
            .get()
            .map_err(|e| anyhow!("Failed to start Windows Hotspot: {}", e))?;

        if res.Status()? != TetheringOperationStatus::Success {
            let extra = res.AdditionalErrorMessage().map(|s| s.to_string()).unwrap_or_default();
            return Err(anyhow!(
                "Failed to start Windows Hotspot ({:?}) {}",
                res.Status(),
                extra
            ));
        }

        let live = mgr.GetCurrentAccessPointConfiguration()?;
        let live_ssid = live.Ssid().map(|s| s.to_string()).unwrap_or(ssid);
        let live_pass = live.Passphrase().map(|s| s.to_string()).unwrap_or(password);
        Ok((live_ssid, live_pass))
    }

    fn try_start_publisher(
        disc: Option<WiFiDirectAdvertisementListenStateDiscoverability>,
        custom_creds: Option<(&str, &str)>,
    ) -> Result<WiFiDirectAdvertisementPublisher> {
        let publisher = WiFiDirectAdvertisementPublisher::new()?;
        let adv = publisher.Advertisement()?;
        adv.SetIsAutonomousGroupOwnerEnabled(true)?;
        if let Some(d) = disc {
            let _ = adv.SetListenStateDiscoverability(d);
        }
        let legacy = adv.LegacySettings()?;
        legacy.SetIsEnabled(true)?;
        if let Some((ssid, pass)) = custom_creds {
            legacy.SetSsid(&HSTRING::from(ssid))?;
            let cred = PasswordCredential::new()?;
            cred.SetPassword(&HSTRING::from(pass))?;
            legacy.SetPassphrase(&cred)?;
        }
        publisher.Start()?;

        let deadline = Instant::now() + Duration::from_secs(4);
        while Instant::now() < deadline {
            let st = publisher.Status()?;
            if st == WiFiDirectAdvertisementPublisherStatus::Started {
                return Ok(publisher);
            }
            if st == WiFiDirectAdvertisementPublisherStatus::Aborted {
                let _ = publisher.Stop();
                return Err(anyhow!("Aborted"));
            }
            std::thread::sleep(Duration::from_millis(120));
        }
        let _ = publisher.Stop();
        Err(anyhow!("Timed out"))
    }

    /// Spawns a native Rust thread holding `WiFiDirectAdvertisementPublisher` alive (0 PowerShell!).
    /// Releases `icssvc` / Windows Mobile Hotspot first and runs a 3-tier startup fallback.
    pub fn start_wifi_direct_native(
        ssid: String,
        password: String,
    ) -> Result<(String, String, mpsc::Sender<()>)> {
        let (ready_tx, ready_rx) = mpsc::channel::<Result<(String, String)>>();
        let (stop_tx, stop_rx) = mpsc::channel::<()>();

        std::thread::spawn(move || {
            init_mta();

            if stop_windows_hotspot_native() {
                std::thread::sleep(Duration::from_millis(1300));
            }

            // Tier 1: ListenStateDiscoverability::None + custom DIRECT-LG-... SSID
            let mut pub_res = try_start_publisher(
                Some(WiFiDirectAdvertisementListenStateDiscoverability::None),
                Some((&ssid, &password)),
            );

            // Tier 2: Re-release icssvc + Normal discoverability + custom SSID
            if pub_res.is_err() {
                let _ = control_icssvc(false);
                std::thread::sleep(Duration::from_millis(1200));
                pub_res = try_start_publisher(
                    Some(WiFiDirectAdvertisementListenStateDiscoverability::Normal),
                    Some((&ssid, &password)),
                );
            }

            // Tier 3: Native Windows Wi-Fi Direct SSID/passphrase (for drivers rejecting custom SSID)
            if pub_res.is_err() {
                std::thread::sleep(Duration::from_millis(900));
                pub_res = try_start_publisher(
                    Some(WiFiDirectAdvertisementListenStateDiscoverability::Normal),
                    None,
                );
            }

            match pub_res {
                Ok(publisher) => {
                    let (live_ssid, live_pass) = publisher
                        .Advertisement()
                        .and_then(|a| a.LegacySettings())
                        .map(|l| {
                            let s = l.Ssid().map(|v| v.to_string()).unwrap_or_else(|_| ssid.clone());
                            let p = l
                                .Passphrase()
                                .and_then(|c| c.Password())
                                .map(|v| v.to_string())
                                .unwrap_or_else(|_| password.clone());
                            (s, p)
                        })
                        .unwrap_or_else(|_| (ssid.clone(), password.clone()));

                    let _ = ready_tx.send(Ok((live_ssid, live_pass)));

                    // Hold publisher alive until stop signal is received
                    loop {
                        match stop_rx.recv_timeout(Duration::from_secs(2)) {
                            Ok(()) | Err(mpsc::RecvTimeoutError::Disconnected) => break,
                            Err(mpsc::RecvTimeoutError::Timeout) => {
                                if publisher.Status().ok()
                                    != Some(WiFiDirectAdvertisementPublisherStatus::Started)
                                {
                                    break;
                                }
                            }
                        }
                    }
                    let _ = publisher.Stop();
                }
                Err(e) => {
                    let _ = ready_tx.send(Err(anyhow!(
                        "Wi-Fi Direct AP failed to start ({}). Ensure Wi-Fi is ON and Windows Mobile Hotspot / Cast is turned OFF.",
                        e
                    )));
                }
            }
        });

        let (live_ssid, live_pass) = ready_rx
            .recv_timeout(Duration::from_secs(20))
            .map_err(|_| anyhow!("Timed out starting Offline Wi-Fi Direct AP."))??;

        Ok((live_ssid, live_pass, stop_tx))
    }
}

pub async fn start_offline_hotspot(
    state: &AppState,
    ssid: String,
    password: String,
    mode: String,
    band: String,
) -> Result<HotspotStatus> {
    if ssid.trim().len() < 3 {
        anyhow::bail!("SSID must be at least 3 characters.");
    }
    if password.trim().len() < 8 {
        anyhow::bail!("WPA2 passphrase must be at least 8 characters.");
    }

    stop_offline_hotspot(state).await?;

    let chosen_mode = if mode == "windows_hotspot" {
        "windows_hotspot".to_string()
    } else {
        "offline_direct".to_string()
    };
    let chosen_band = match band.as_str() {
        "2.4ghz" => "2.4ghz".to_string(),
        "5ghz" => "5ghz".to_string(),
        _ => "auto".to_string(),
    };

    let mut final_ssid = ssid.trim().to_string();
    let mut final_pass = password.trim().to_string();

    #[cfg(windows)]
    {
        if chosen_mode == "windows_hotspot" {
            let s = final_ssid.clone();
            let p = final_pass.clone();
            let b = chosen_band.clone();
            let (ls, lp) = tokio::task::spawn_blocking(move || {
                win_native::start_windows_hotspot_native(s, p, b)
            })
            .await??;
            final_ssid = ls;
            final_pass = lp;
        } else {
            final_ssid = format_wifi_direct_ssid(&final_ssid);
            let s = final_ssid.clone();
            let p = final_pass.clone();
            let (ls, lp, stop_tx) = tokio::task::spawn_blocking(move || {
                win_native::start_wifi_direct_native(s, p)
            })
            .await??;
            final_ssid = ls;
            final_pass = lp;
            *state.hotspot_stop.lock().await = Some(stop_tx);
        }
    }

    let message = if chosen_mode == "windows_hotspot" {
        format!(
            "Windows Mobile Hotspot active ({} band). Connect to '{}' with password '{}'.",
            chosen_band.to_uppercase(),
            final_ssid,
            final_pass
        )
    } else {
        format!(
            "Offline Wi-Fi Direct AP active (Pure Rust WinRT). Connect to '{}' with password '{}'.",
            final_ssid, final_pass
        )
    };

    let status = HotspotStatus {
        active: true,
        mode: chosen_mode,
        band: chosen_band,
        ssid: final_ssid,
        password: final_pass,
        message,
    };
    state.inner.write().await.hotspot = status.clone();
    state.emit_ui(UiEvent::StateChanged);
    Ok(status)
}

pub async fn stop_offline_hotspot(state: &AppState) -> Result<HotspotStatus> {
    if let Some(stop_tx) = state.hotspot_stop.lock().await.take() {
        let _ = stop_tx.send(());
    }

    let prev_mode = state.inner.read().await.hotspot.mode.clone();
    #[cfg(windows)]
    if prev_mode == "windows_hotspot" {
        let _ = tokio::task::spawn_blocking(win_native::stop_windows_hotspot_native).await;
    }
    #[cfg(not(windows))]
    let _ = prev_mode;

    let status = HotspotStatus {
        active: false,
        mode: String::new(),
        band: String::new(),
        ssid: String::new(),
        password: String::new(),
        message: "Hotspot stopped.".to_string(),
    };
    state.inner.write().await.hotspot = status.clone();
    state.emit_ui(UiEvent::StateChanged);
    Ok(status)
}
