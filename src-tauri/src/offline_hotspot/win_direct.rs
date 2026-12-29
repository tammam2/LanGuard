use super::win_hotspot::{control_icssvc, init_mta, stop_windows_hotspot_native};
use anyhow::{anyhow, Result};
use std::sync::mpsc;
use std::time::{Duration, Instant};
use windows::core::HSTRING;
use windows::Devices::WiFiDirect::{
    WiFiDirectAdvertisementListenStateDiscoverability, WiFiDirectAdvertisementPublisher,
    WiFiDirectAdvertisementPublisherStatus,
};
use windows::Security::Credentials::PasswordCredential;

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
pub(super) fn start_wifi_direct_native(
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
