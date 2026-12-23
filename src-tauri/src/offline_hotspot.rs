use crate::models::HotspotStatus;
use crate::state::AppState;
use anyhow::Result;

/// Starts a PC Hotspot in one of two modes:
/// 1. `windows_hotspot` (Recommended when laptop has any network):
///    Uses Windows `NetworkOperatorTetheringManager` with explicit 2.4 GHz / 5 GHz / Auto band
///    selection and standard WPA2-PSK (never prompts other Windows laptops for a WPS PIN).
/// 2. `offline_direct` (Works with ZERO internet):
///    Uses `WiFiDirectAdvertisementPublisher` Legacy AP with `ListenStateDiscoverability = None`
///    to suppress WPS PIN prompts on Windows 10/11 laptops.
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

    #[cfg(windows)]
    {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let safe_ssid = ssid.replace('\'', "''");
        let safe_pass = password.replace('\'', "''");

        if chosen_mode == "windows_hotspot" {
            let winrt_band = match chosen_band.as_str() {
                "2.4ghz" => "TwoPointFourGigahertz",
                "5ghz" => "FiveGigahertz",
                _ => "Auto",
            };

            let ps_script = format!(
                r#"
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Runtime.WindowsRuntime
$asTaskGeneric = ([System.WindowsRuntimeSystemExtensions].GetMethods() | Where-Object {{ $_.Name -eq 'AsTask' -and $_.GetParameters().Count -eq 1 -and $_.GetParameters()[0].ParameterType.Name -eq 'IAsyncOperation`1' }})[0]
Function Await($WinRtTask, $ResultType) {{
  $asTask = $asTaskGeneric.MakeGenericMethod($ResultType)
  $netTask = $asTask.Invoke($null, @($WinRtTask))
  $netTask.Wait(-1) | Out-Null
  $netTask.Result
}}
$asTaskAction = ([System.WindowsRuntimeSystemExtensions].GetMethods() | Where-Object {{ $_.Name -eq 'AsTask' -and $_.GetParameters().Count -eq 1 -and $_.GetParameters()[0].ParameterType.Name -eq 'IAsyncAction' }})[0]
Function AwaitAction($WinRtTask) {{
  $netTask = $asTaskAction.Invoke($null, @($WinRtTask))
  $netTask.Wait(-1) | Out-Null
}}

[Windows.Networking.Connectivity.NetworkInformation, Windows.Networking.Connectivity, ContentType=WindowsRuntime] | Out-Null
[Windows.Networking.NetworkOperators.NetworkOperatorTetheringManager, Windows.Networking.NetworkOperators, ContentType=WindowsRuntime] | Out-Null
[Windows.Networking.NetworkOperators.TetheringWiFiBand, Windows.Networking.NetworkOperators, ContentType=WindowsRuntime] | Out-Null

$profile = [Windows.Networking.Connectivity.NetworkInformation]::GetInternetConnectionProfile()
if (-not $profile) {{
  throw 'Windows Mobile Hotspot requires an active network profile (e.g. Wi-Fi or USB tether). Use Offline Wi-Fi Direct mode when completely offline.'
}}
$mgr = [Windows.Networking.NetworkOperators.NetworkOperatorTetheringManager]::CreateFromConnectionProfile($profile)
$cfg = $mgr.GetCurrentAccessPointConfiguration()
$cfg.Ssid = '{ssid}'
$cfg.Passphrase = '{pass}'
try {{
  $cfg.Band = [Windows.Networking.NetworkOperators.TetheringWiFiBand]::{band}
}} catch {{
  $cfg.Band = [Windows.Networking.NetworkOperators.TetheringWiFiBand]::Auto
}}
AwaitAction ($mgr.ConfigureAccessPointAsync($cfg))
$res = Await ($mgr.StartTetheringAsync()) ([Windows.Networking.NetworkOperators.NetworkOperatorTetheringOperationResult])
if ($res.Status.ToString() -ne 'Success') {{
  throw ('Failed to start Windows Hotspot: ' + $res.Status.ToString() + ' ' + $res.AdditionalErrorMessage)
}}
Write-Output 'STARTED'
"#,
                ssid = safe_ssid,
                pass = safe_pass,
                band = winrt_band
            );

            let out = tokio::process::Command::new("powershell")
                .args(["-NoProfile", "-NonInteractive", "-Command", &ps_script])
                .creation_flags(CREATE_NO_WINDOW)
                .output()
                .await?;

            if !out.status.success() {
                let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
                anyhow::bail!("{}", err);
            }
        } else {
            // Offline Wi-Fi Direct Legacy AP with ListenStateDiscoverability = None
            // so Windows 10/11 client laptops use WPA2-PSK password instead of WPS PIN!
            let ps_script = format!(
                r#"
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Runtime.WindowsRuntime
[Windows.Devices.WiFiDirect.WiFiDirectAdvertisementPublisher, Windows.Devices.WiFiDirect, ContentType=WindowsRuntime] | Out-Null
[Windows.Devices.WiFiDirect.WiFiDirectAdvertisementListenStateDiscoverability, Windows.Devices.WiFiDirect, ContentType=WindowsRuntime] | Out-Null
[Windows.Security.Credentials.PasswordCredential, Windows.Security.Credentials, ContentType=WindowsRuntime] | Out-Null

$pub = New-Object Windows.Devices.WiFiDirect.WiFiDirectAdvertisementPublisher
$pub.Advertisement.IsAutonomousGroupOwnerEnabled = $true
$pub.Advertisement.ListenStateDiscoverability = [Windows.Devices.WiFiDirect.WiFiDirectAdvertisementListenStateDiscoverability]::None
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
    }

    let message = if chosen_mode == "windows_hotspot" {
        format!(
            "Windows Mobile Hotspot active ({} band, standard WPA2-PSK — no PIN prompt).",
            chosen_band.to_uppercase()
        )
    } else {
        "Offline Wi-Fi Direct AP active (WPA2-PSK). If another Windows laptop still shows a PIN box, click 'Connect using a security key instead'.".to_string()
    };

    let status = HotspotStatus {
        active: true,
        mode: chosen_mode,
        band: chosen_band,
        ssid,
        password,
        message,
    };
    state.inner.write().await.hotspot = status.clone();
    Ok(status)
}

pub async fn stop_offline_hotspot(state: &AppState) -> Result<HotspotStatus> {
    if let Some(mut child) = state.hotspot_child.lock().await.take() {
        let _ = child.kill().await;
    }

    let prev_mode = state.inner.read().await.hotspot.mode.clone();
    #[cfg(windows)]
    if prev_mode == "windows_hotspot" {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let ps_stop = r#"
Add-Type -AssemblyName System.Runtime.WindowsRuntime
$asTaskGeneric = ([System.WindowsRuntimeSystemExtensions].GetMethods() | Where-Object { $_.Name -eq 'AsTask' -and $_.GetParameters().Count -eq 1 -and $_.GetParameters()[0].ParameterType.Name -eq 'IAsyncOperation`1' })[0]
Function Await($WinRtTask, $ResultType) {
  $asTask = $asTaskGeneric.MakeGenericMethod($ResultType)
  $netTask = $asTask.Invoke($null, @($WinRtTask))
  $netTask.Wait(-1) | Out-Null
  $netTask.Result
}
[Windows.Networking.Connectivity.NetworkInformation, Windows.Networking.Connectivity, ContentType=WindowsRuntime] | Out-Null
[Windows.Networking.NetworkOperators.NetworkOperatorTetheringManager, Windows.Networking.NetworkOperators, ContentType=WindowsRuntime] | Out-Null
$profile = [Windows.Networking.Connectivity.NetworkInformation]::GetInternetConnectionProfile()
if ($profile) {
  $mgr = [Windows.Networking.NetworkOperators.NetworkOperatorTetheringManager]::CreateFromConnectionProfile($profile)
  Await ($mgr.StopTetheringAsync()) ([Windows.Networking.NetworkOperators.NetworkOperatorTetheringOperationResult]) | Out-Null
}
"#;
        let _ = tokio::process::Command::new("powershell")
            .args(["-NoProfile", "-NonInteractive", "-Command", ps_stop])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .await;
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
    Ok(status)
}
