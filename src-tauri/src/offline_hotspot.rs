use crate::models::HotspotStatus;
use crate::state::AppState;
use anyhow::Result;

/// Formats a clean Wi-Fi Direct SSID that Windows strictly accepts.
/// Windows `WiFiDirectAdvertisementPublisher` REQUIRES LegacySettings.Ssid to start with `DIRECT-XX-`
/// (2 alphanumeric chars). If you omit that prefix, Windows ignores your SSID and broadcasts a random
/// garbage name like `DIRECT-a9-DESKTOP-XYZ` with a random password.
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

/// Starts a PC Hotspot in one of two modes:
/// 1. `windows_hotspot` (Recommended when laptop has any network profile):
///    Uses Windows `NetworkOperatorTetheringManager` with explicit 2.4 GHz / 5 GHz / Auto band
///    selection and standard WPA2-PSK (exact custom SSID, built-in DHCP 192.168.137.1).
/// 2. `offline_direct` (Works with ZERO internet):
///    Uses `WiFiDirectAdvertisementPublisher` Legacy AP with a valid `DIRECT-LG-...` SSID,
///    verifies `Status == Started`, and reads back the EXACT live SSID & password from Windows.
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
        use tokio::io::{AsyncBufReadExt, AsyncReadExt, BufReader};
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;

        if chosen_mode == "windows_hotspot" {
            let safe_ssid = final_ssid.replace('\'', "''");
            let safe_pass = final_pass.replace('\'', "''");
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
  $profiles = [Windows.Networking.Connectivity.NetworkInformation]::GetConnectionProfiles()
  if ($profiles -and $profiles.Count -gt 0) {{
    $profile = $profiles[0]
  }}
}}
if (-not $profile) {{
  throw 'Windows Mobile Hotspot requires at least one active network adapter profile. Use Offline Wi-Fi Direct mode when completely disconnected.'
}}
try {{ Start-Service -Name 'icssvc' -ErrorAction SilentlyContinue }} catch {{}}
$mgr = [Windows.Networking.NetworkOperators.NetworkOperatorTetheringManager]::CreateFromConnectionProfile($profile)
try {{
  if ($mgr.TetheringOperationalState.ToString() -eq 'On') {{
    Await ($mgr.StopTetheringAsync()) ([Windows.Networking.NetworkOperators.NetworkOperatorTetheringOperationResult]) | Out-Null
  }}
}} catch {{}}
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
$liveCfg = $mgr.GetCurrentAccessPointConfiguration()
Write-Output ('STARTED|' + $liveCfg.Ssid + '|' + $liveCfg.Passphrase)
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
            let stdout_str = String::from_utf8_lossy(&out.stdout);
            for line in stdout_str.lines() {
                if let Some(rest) = line.strip_prefix("STARTED|") {
                    let mut parts = rest.splitn(2, '|');
                    if let Some(s) = parts.next() {
                        if !s.trim().is_empty() {
                            final_ssid = s.trim().to_string();
                        }
                    }
                    if let Some(p) = parts.next() {
                        if !p.trim().is_empty() {
                            final_pass = p.trim().to_string();
                        }
                    }
                }
            }
        } else {
            // Offline Wi-Fi Direct Legacy AP:
            // Clean PowerShell 5.1 WinRT script.
            // 1) Releases Windows Mobile Hotspot (StopTetheringAsync + Stop-Service icssvc)
            //    so the Microsoft Wi-Fi Direct Virtual Adapter is not locked (ResourceInUse).
            // 2) Runs a 3-tier start (None + custom SSID -> Normal + custom SSID -> Windows default SSID)
            //    and reads back the EXACT live SSID & password from Windows.
            final_ssid = format_wifi_direct_ssid(&final_ssid);
            let safe_ssid = final_ssid.replace('\'', "''");
            let safe_pass = final_pass.replace('\'', "''");

            let ps_script = format!(
                r#"
$ErrorActionPreference = 'Stop'
try {{
  Add-Type -AssemblyName System.Runtime.WindowsRuntime
  $asTaskGeneric = ([System.WindowsRuntimeSystemExtensions].GetMethods() | Where-Object {{ $_.Name -eq 'AsTask' -and $_.GetParameters().Count -eq 1 -and $_.GetParameters()[0].ParameterType.Name -eq 'IAsyncOperation`1' }})[0]
  Function Await($WinRtTask, $ResultType) {{
    $asTask = $asTaskGeneric.MakeGenericMethod($ResultType)
    $netTask = $asTask.Invoke($null, @($WinRtTask))
    $netTask.Wait(-1) | Out-Null
    $netTask.Result
  }}

  # 1. Gracefully stop Windows Mobile Hotspot AND force-stop icssvc if still holding the virtual adapter
  $releasedHotspot = $false
  try {{
    [Windows.Networking.Connectivity.NetworkInformation, Windows.Networking.Connectivity, ContentType=WindowsRuntime] | Out-Null
    [Windows.Networking.NetworkOperators.NetworkOperatorTetheringManager, Windows.Networking.NetworkOperators, ContentType=WindowsRuntime] | Out-Null
    $profList = @()
    $inet = [Windows.Networking.Connectivity.NetworkInformation]::GetInternetConnectionProfile()
    if ($inet) {{ $profList += $inet }}
    $allProfs = [Windows.Networking.Connectivity.NetworkInformation]::GetConnectionProfiles()
    if ($allProfs) {{ foreach ($p in $allProfs) {{ $profList += $p }} }}
    foreach ($p in $profList) {{
      try {{
        $mgr = [Windows.Networking.NetworkOperators.NetworkOperatorTetheringManager]::CreateFromConnectionProfile($p)
        if ($mgr -and $mgr.TetheringOperationalState.ToString() -eq 'On') {{
          Await ($mgr.StopTetheringAsync()) ([Windows.Networking.NetworkOperators.NetworkOperatorTetheringOperationResult]) | Out-Null
          $releasedHotspot = $true
          break
        }}
      }} catch {{}}
    }}
  }} catch {{}}
  try {{
    $ics = Get-Service -Name 'icssvc' -ErrorAction SilentlyContinue
    if ($ics -and $ics.Status -eq 'Running') {{
      Stop-Service -Name 'icssvc' -Force -ErrorAction SilentlyContinue
      $releasedHotspot = $true
    }}
  }} catch {{}}
  if ($releasedHotspot) {{
    Start-Sleep -Milliseconds 1400
  }}

  [Windows.Devices.WiFiDirect.WiFiDirectAdvertisementPublisher, Windows.Devices.WiFiDirect, ContentType=WindowsRuntime] | Out-Null
  [Windows.Devices.WiFiDirect.WiFiDirectAdvertisementListenStateDiscoverability, Windows.Devices.WiFiDirect, ContentType=WindowsRuntime] | Out-Null
  [Windows.Security.Credentials.PasswordCredential, Windows.Security.Credentials, ContentType=WindowsRuntime] | Out-Null

  Function Start-DirectAp($discMode, $useCustomCreds) {{
    $p = New-Object Windows.Devices.WiFiDirect.WiFiDirectAdvertisementPublisher
    $p.Advertisement.IsAutonomousGroupOwnerEnabled = $true
    if ($discMode -eq 'None') {{
      $p.Advertisement.ListenStateDiscoverability = [Windows.Devices.WiFiDirect.WiFiDirectAdvertisementListenStateDiscoverability]::None
    }} elseif ($discMode -eq 'Normal') {{
      $p.Advertisement.ListenStateDiscoverability = [Windows.Devices.WiFiDirect.WiFiDirectAdvertisementListenStateDiscoverability]::Normal
    }}
    $p.Advertisement.LegacySettings.IsEnabled = $true
    if ($useCustomCreds) {{
      $p.Advertisement.LegacySettings.Ssid = '{ssid}'
      $cred = New-Object Windows.Security.Credentials.PasswordCredential
      $cred.Password = '{pass}'
      $p.Advertisement.LegacySettings.Passphrase = $cred
    }}
    $p.Start()
    $dl = (Get-Date).AddSeconds(4)
    while ($p.Status.ToString() -ne 'Started' -and $p.Status.ToString() -ne 'Aborted' -and (Get-Date) -lt $dl) {{
      Start-Sleep -Milliseconds 150
    }}
    return $p
  }}

  # Tier 1: Exact config that works on standard Windows Wi-Fi Direct drivers
  $pub = Start-DirectAp 'None' $true
  if ($pub.Status.ToString() -ne 'Started') {{
    try {{ $pub.Stop() }} catch {{}}
    try {{ Stop-Service -Name 'icssvc' -Force -ErrorAction SilentlyContinue }} catch {{}}
    Start-Sleep -Milliseconds 1200
    # Tier 2: Normal discoverability + custom SSID
    $pub = Start-DirectAp 'Normal' $true
  }}
  if ($pub.Status.ToString() -ne 'Started') {{
    try {{ $pub.Stop() }} catch {{}}
    Start-Sleep -Milliseconds 1000
    # Tier 3: Let Windows assign native Wi-Fi Direct SSID/password (avoids driver custom-SSID rejection)
    $pub = Start-DirectAp 'Normal' $false
  }}

  if ($pub.Status.ToString() -ne 'Started') {{
    $wifiState = 'unknown'
    try {{
      $wa = Get-NetAdapter -ErrorAction SilentlyContinue | Where-Object {{ $_.MediaType -eq 'Native 802.11' -or $_.InterfaceDescription -match 'Wi-Fi|Wireless|802\.11|WLAN' }} | Select-Object -First 1
      if ($wa) {{ $wifiState = $wa.Status.ToString() }}
    }} catch {{}}
    $icsState = 'unknown'
    try {{ $icsState = (Get-Service -Name 'icssvc' -ErrorAction SilentlyContinue).Status.ToString() }} catch {{}}
    Write-Output ('FAILED|Wi-Fi Direct AP failed (Status=' + $pub.Status.ToString() + ', WiFi=' + $wifiState + ', HotspotSvc=' + $icsState + '). Turn off Windows Mobile Hotspot in Settings and retry.')
    [Console]::Out.Flush()
    exit 1
  }}

  $liveSsid = $pub.Advertisement.LegacySettings.Ssid
  $livePass = $pub.Advertisement.LegacySettings.Passphrase.Password
  Write-Output ('STARTED|' + $liveSsid + '|' + $livePass)
  [Console]::Out.Flush()
  while ($pub.Status.ToString() -eq 'Started') {{
    Start-Sleep -Seconds 3
  }}
}} catch {{
  Write-Output ('FAILED|' + $_.Exception.Message)
  [Console]::Out.Flush()
  exit 1
}}
"#,
                ssid = safe_ssid,
                pass = safe_pass
            );

            let mut child = tokio::process::Command::new("powershell")
                .args(["-NoProfile", "-NonInteractive", "-Command", &ps_script])
                .stdout(std::process::Stdio::piped())
                .stderr(std::process::Stdio::piped())
                .creation_flags(CREATE_NO_WINDOW)
                .kill_on_drop(true)
                .spawn()?;

            let stdout = child
                .stdout
                .take()
                .ok_or_else(|| anyhow::anyhow!("Failed to read Wi-Fi Direct output"))?;
            let stderr = child.stderr.take();
            let mut reader = BufReader::new(stdout);
            let mut line = String::new();
            let read_res = tokio::time::timeout(
                std::time::Duration::from_secs(24),
                reader.read_line(&mut line),
            )
            .await;

            match read_res {
                Ok(Ok(n)) if n > 0 => {
                    let trimmed = line.trim();
                    if let Some(rest) = trimmed.strip_prefix("STARTED|") {
                        let mut parts = rest.splitn(2, '|');
                        if let Some(s) = parts.next() {
                            if !s.trim().is_empty() {
                                final_ssid = s.trim().to_string();
                            }
                        }
                        if let Some(p) = parts.next() {
                            if !p.trim().is_empty() {
                                final_pass = p.trim().to_string();
                            }
                        }
                    } else if let Some(err_msg) = trimmed.strip_prefix("FAILED|") {
                        let _ = child.kill().await;
                        anyhow::bail!("{}", err_msg);
                    } else {
                        let _ = child.kill().await;
                        anyhow::bail!("Unexpected Wi-Fi Direct output: {}", trimmed);
                    }
                }
                _ => {
                    let _ = child.kill().await;
                    let mut err_buf = String::new();
                    if let Some(mut se) = stderr {
                        let _ = tokio::time::timeout(
                            std::time::Duration::from_secs(1),
                            se.read_to_string(&mut err_buf),
                        )
                        .await;
                    }
                    let detail = err_buf.trim();
                    if detail.is_empty() {
                        anyhow::bail!(
                            "Timed out starting Offline Wi-Fi Direct AP. Ensure your Wi-Fi adapter is enabled."
                        );
                    } else {
                        anyhow::bail!("Wi-Fi Direct error: {}", detail);
                    }
                }
            }

            *state.hotspot_child.lock().await = Some(child);
        }
    }

    let message = if chosen_mode == "windows_hotspot" {
        format!(
            "Windows Mobile Hotspot active ({} band, standard WPA2-PSK). Connect to '{}' with your password.",
            chosen_band.to_uppercase(),
            final_ssid
        )
    } else {
        format!(
            "Offline Wi-Fi Direct AP active. Connect phones or PCs to '{}' using password '{}' (on Windows laptops, click 'Connect using a security key instead' if prompted for PIN).",
            final_ssid,
            final_pass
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
if (-not $profile) {
  $profiles = [Windows.Networking.Connectivity.NetworkInformation]::GetConnectionProfiles()
  if ($profiles -and $profiles.Count -gt 0) { $profile = $profiles[0] }
}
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
