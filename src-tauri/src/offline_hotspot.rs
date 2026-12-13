use crate::models::HotspotStatus;
use crate::state::AppState;
use anyhow::Result;

/// Starts an Offline PC Hotspot using Windows WinRT WiFiDirectAdvertisementPublisher
/// (Wi-Fi Direct Legacy AP). Unlike Windows Mobile Hotspot, this works with ZERO internet
/// connection and creates a real WPA2 Wi-Fi network other laptops can join directly.
pub async fn start_offline_hotspot(
    state: &AppState,
    ssid: String,
    password: String,
) -> Result<HotspotStatus> {
    if ssid.trim().len() < 3 {
        anyhow::bail!("SSID must be at least 3 characters.");
    }
    if password.trim().len() < 8 {
        anyhow::bail!("WPA2 passphrase must be at least 8 characters.");
    }

    // Stop any previous instance first
    stop_offline_hotspot(state).await?;

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;

        let safe_ssid = ssid.replace('\'', "''");
        let safe_pass = password.replace('\'', "''");

        let ps_script = format!(
            r#"
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Runtime.WindowsRuntime
[Windows.Devices.WiFiDirect.WiFiDirectAdvertisementPublisher, Windows.Devices.WiFiDirect, ContentType=WindowsRuntime] | Out-Null
[Windows.Security.Credentials.PasswordCredential, Windows.Security.Credentials, ContentType=WindowsRuntime] | Out-Null

$pub = New-Object Windows.Devices.WiFiDirect.WiFiDirectAdvertisementPublisher
$pub.Advertisement.IsAutonomousGroupOwnerEnabled = $true
$pub.Advertisement.LegacySettings.IsEnabled = $true
$pub.Advertisement.LegacySettings.Ssid = '{ssid}'
$cred = New-Object Windows.Security.Credentials.PasswordCredential
$cred.Password = '{pass}'
$pub.Advertisement.LegacySettings.Passphrase = $cred
$pub.Start()
Write-Output 'STARTED'
while ($true) {{ Start-Sleep -Seconds 5 }}
"#,
            ssid = safe_ssid,
            pass = safe_pass
        );

        let child = tokio::process::Command::new("powershell")
            .args(["-NoProfile", "-NonInteractive", "-Command", &ps_script])
            .creation_flags(CREATE_NO_WINDOW)
            .kill_on_drop(true)
            .spawn()?;

        *state.hotspot_child.lock().await = Some(child);
    }

    let status = HotspotStatus {
        active: true,
        ssid,
        password,
        message: "Offline Wi-Fi Direct Legacy AP active (zero internet required).".to_string(),
    };
    state.inner.write().await.hotspot = status.clone();
    Ok(status)
}

pub async fn stop_offline_hotspot(state: &AppState) -> Result<HotspotStatus> {
    if let Some(mut child) = state.hotspot_child.lock().await.take() {
        let _ = child.kill().await;
    }
    let status = HotspotStatus {
        active: false,
        ssid: String::new(),
        password: String::new(),
        message: "Offline hotspot stopped.".to_string(),
    };
    state.inner.write().await.hotspot = status.clone();
    Ok(status)
}
