use anyhow::{anyhow, Result};
use std::time::Duration;
use windows::core::{w, HSTRING};
use windows::Networking::Connectivity::NetworkInformation;
use windows::Networking::NetworkOperators::{
    NetworkOperatorTetheringManager, TetheringOperationStatus, TetheringOperationalState,
    TetheringWiFiBand,
};
use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};
use windows::Win32::System::Services::{
    CloseServiceHandle, ControlService, OpenSCManagerW, OpenServiceW, QueryServiceStatus,
    StartServiceW, SC_MANAGER_CONNECT, SERVICE_CONTROL_STOP, SERVICE_QUERY_STATUS,
    SERVICE_RUNNING, SERVICE_START, SERVICE_STATUS, SERVICE_STOP,
};

pub(super) fn init_mta() {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
}

/// Starts or stops the Windows Mobile Hotspot Service (`icssvc`) via native Win32 SCM.
pub(super) fn control_icssvc(start: bool) -> bool {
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
pub(super) fn stop_windows_hotspot_native() -> bool {
    init_mta();
    let mut released = false;

    let try_stop = |mgr: NetworkOperatorTetheringManager| -> bool {
        if mgr.TetheringOperationalState().ok() == Some(TetheringOperationalState::On) {
            if let Ok(op) = mgr.StopTetheringAsync() {
                let _ = op.get();
                return true;
            }
        }
        false
    };

    if let Ok(profile) = NetworkInformation::GetInternetConnectionProfile() {
        if let Ok(mgr) = NetworkOperatorTetheringManager::CreateFromConnectionProfile(&profile) {
            released = try_stop(mgr);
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
                        if try_stop(mgr) {
                            released = true;
                            break;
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
pub(super) fn start_windows_hotspot_native(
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
        let extra = res
            .AdditionalErrorMessage()
            .map(|s| s.to_string())
            .unwrap_or_default();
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
