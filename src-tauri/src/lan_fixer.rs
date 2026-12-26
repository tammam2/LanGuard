use crate::models::{
    InternetPolicy, LanHealthReport, NetworkAdapterInfo, UiEvent,
};
use crate::state::AppState;
use anyhow::Result;
use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::time::Duration;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NetworkSnapshot {
    pub interface_index: u32,
    pub original_metric: u32,
    pub original_category: String,
    pub firewall_rules_added: bool,
}

fn snapshot_file_path() -> PathBuf {
    let base = dirs::data_local_dir().unwrap_or_else(|| PathBuf::from("."));
    let dir = base.join("LanGuard");
    let _ = std::fs::create_dir_all(&dir);
    dir.join("network_snapshot.json")
}

fn is_virtual_adapter(name: &str, desc: &str) -> bool {
    let combined = format!("{} {}", name.to_lowercase(), desc.to_lowercase());
    let patterns = [
        "radmin",
        "proton",
        "wireguard",
        "wintun",
        "openvpn",
        "tap-windows",
        "nordlynx",
        "tailscale",
        "zerotier",
        "hamachi",
        "vethernet",
        "hyper-v",
        "wsl",
        "vmware",
        "virtualbox",
        "vbox",
        "loopback",
        "teredo",
        "isatap",
        "bluetooth",
        "wi-fi direct",
        "local area connection*",
    ];
    patterns.iter().any(|p| combined.contains(p))
}

#[cfg(windows)]
mod win_net {
    use super::{is_virtual_adapter, NetworkAdapterInfo};
    use std::net::Ipv4Addr;
    use windows::core::{BSTR, PWSTR};
    use windows::Win32::Foundation::{BOOLEAN, ERROR_BUFFER_OVERFLOW, NO_ERROR, VARIANT_BOOL};
    use windows::Win32::NetworkManagement::IpHelper::{
        GetAdaptersAddresses, GetIpInterfaceEntry, SetIpInterfaceEntry,
        GAA_FLAG_INCLUDE_GATEWAYS, GAA_FLAG_INCLUDE_PREFIX, IP_ADAPTER_ADDRESSES_LH,
        MIB_IPINTERFACE_ROW,
    };
    use windows::Win32::NetworkManagement::Ndis::IfOperStatusUp;
    use windows::Win32::NetworkManagement::WiFi::{
        wlan_intf_opcode_current_connection, WlanCloseHandle, WlanEnumInterfaces, WlanFreeMemory,
        WlanOpenHandle, WlanQueryInterface, WLAN_CONNECTION_ATTRIBUTES, WLAN_INTERFACE_INFO_LIST,
    };
    use windows::Win32::NetworkManagement::WindowsFirewall::{
        INetFwPolicy2, INetFwRule, NetFwPolicy2, NetFwRule, NET_FW_ACTION_ALLOW,
        NET_FW_IP_PROTOCOL_TCP, NET_FW_IP_PROTOCOL_UDP, NET_FW_PROFILE2_ALL, NET_FW_RULE_DIR_IN,
        NET_FW_RULE_DIR_OUT,
    };
    use windows::Win32::Networking::NetworkListManager::{
        INetworkListManager, NetworkListManager, NLM_ENUM_NETWORK_CONNECTED,
        NLM_NETWORK_CATEGORY_DOMAIN_AUTHENTICATED, NLM_NETWORK_CATEGORY_PRIVATE,
        NLM_NETWORK_CATEGORY_PUBLIC,
    };
    use windows::Win32::Networking::WinSock::{AF_INET, SOCKADDR_IN};
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CLSCTX_ALL, COINIT_MULTITHREADED,
    };

    fn init_com() {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
    }

    unsafe fn pwstr_to_string(p: PWSTR) -> String {
        if p.is_null() {
            return String::new();
        }
        p.to_string().unwrap_or_default()
    }

    pub fn get_current_ssid_native() -> Option<String> {
        unsafe {
            let mut negotiated = 0u32;
            let mut handle = windows::Win32::Foundation::HANDLE::default();
            if WlanOpenHandle(2, None, &mut negotiated, &mut handle) != 0 {
                return None;
            }
            let mut list_ptr: *mut WLAN_INTERFACE_INFO_LIST = std::ptr::null_mut();
            let mut ssid_out = None;
            if WlanEnumInterfaces(handle, None, &mut list_ptr) == 0 && !list_ptr.is_null() {
                let count = (*list_ptr).dwNumberOfItems as usize;
                let items = std::slice::from_raw_parts((*list_ptr).InterfaceInfo.as_ptr(), count);
                for iface in items {
                    let mut data_size = 0u32;
                    let mut data_ptr: *mut std::ffi::c_void = std::ptr::null_mut();
                    if WlanQueryInterface(
                        handle,
                        &iface.InterfaceGuid,
                        wlan_intf_opcode_current_connection,
                        None,
                        &mut data_size,
                        &mut data_ptr,
                        None,
                    ) == 0
                        && !data_ptr.is_null()
                    {
                        let attrs = &*(data_ptr as *const WLAN_CONNECTION_ATTRIBUTES);
                        let len = attrs.wlanAssociationAttributes.dot11Ssid.uSSIDLength as usize;
                        if len > 0 && len <= 32 {
                            let bytes = &attrs.wlanAssociationAttributes.dot11Ssid.ucSSID[..len];
                            let s = String::from_utf8_lossy(bytes).trim().to_string();
                            if !s.is_empty() {
                                ssid_out = Some(s);
                            }
                        }
                        WlanFreeMemory(data_ptr);
                        if ssid_out.is_some() {
                            break;
                        }
                    }
                }
                WlanFreeMemory(list_ptr as *mut std::ffi::c_void);
            }
            let _ = WlanCloseHandle(handle, None);
            ssid_out
        }
    }

    pub fn get_connected_network_category_native() -> String {
        init_com();
        unsafe {
            let Ok(mgr): windows::core::Result<INetworkListManager> =
                CoCreateInstance(&NetworkListManager, None, CLSCTX_ALL)
            else {
                return "Private".to_string();
            };
            let Ok(enum_nets) = mgr.GetNetworks(NLM_ENUM_NETWORK_CONNECTED) else {
                return "Private".to_string();
            };
            let mut any_public = false;
            let mut any_private = false;
            loop {
                let mut net = [None];
                let mut fetched = 0u32;
                if enum_nets.Next(&mut net, Some(&mut fetched)).is_err() || fetched == 0 {
                    break;
                }
                if let Some(n) = &net[0] {
                    if let Ok(cat) = n.GetCategory() {
                        if cat == NLM_NETWORK_CATEGORY_PUBLIC {
                            any_public = true;
                        } else if cat == NLM_NETWORK_CATEGORY_PRIVATE
                            || cat == NLM_NETWORK_CATEGORY_DOMAIN_AUTHENTICATED
                        {
                            any_private = true;
                        }
                    }
                }
            }
            if any_public {
                "Public".to_string()
            } else if any_private {
                "Private".to_string()
            } else {
                "Private".to_string()
            }
        }
    }

    pub fn set_connected_networks_category_native(private: bool) {
        init_com();
        unsafe {
            let Ok(mgr): windows::core::Result<INetworkListManager> =
                CoCreateInstance(&NetworkListManager, None, CLSCTX_ALL)
            else {
                return;
            };
            let Ok(enum_nets) = mgr.GetNetworks(NLM_ENUM_NETWORK_CONNECTED) else {
                return;
            };
            let target = if private {
                NLM_NETWORK_CATEGORY_PRIVATE
            } else {
                NLM_NETWORK_CATEGORY_PUBLIC
            };
            loop {
                let mut net = [None];
                let mut fetched = 0u32;
                if enum_nets.Next(&mut net, Some(&mut fetched)).is_err() || fetched == 0 {
                    break;
                }
                if let Some(n) = &net[0] {
                    let _ = n.SetCategory(target);
                }
            }
        }
    }

    pub fn get_interface_metric_native(if_index: u32) -> u32 {
        unsafe {
            let mut row = MIB_IPINTERFACE_ROW::default();
            row.Family = AF_INET;
            row.InterfaceIndex = if_index;
            if GetIpInterfaceEntry(&mut row) == NO_ERROR {
                row.Metric
            } else {
                25
            }
        }
    }

    pub fn set_interface_metric_native(if_index: u32, metric: u32, auto: bool) -> bool {
        unsafe {
            let mut row = MIB_IPINTERFACE_ROW::default();
            row.Family = AF_INET;
            row.InterfaceIndex = if_index;
            if GetIpInterfaceEntry(&mut row) != NO_ERROR {
                return false;
            }
            row.SitePrefixLength = 0;
            row.UseAutomaticMetric = BOOLEAN(if auto { 1 } else { 0 });
            if !auto {
                row.Metric = metric;
            }
            SetIpInterfaceEntry(&mut row) == NO_ERROR
        }
    }

    pub fn discover_adapters_native() -> Vec<NetworkAdapterInfo> {
        let mut out = Vec::new();
        let current_ssid = get_current_ssid_native();
        let current_cat = get_connected_network_category_native();

        unsafe {
            let flags = GAA_FLAG_INCLUDE_GATEWAYS | GAA_FLAG_INCLUDE_PREFIX;
            let mut buf_len = 16384u32;
            let mut buf: Vec<u8> = vec![0u8; buf_len as usize];
            let mut res = GetAdaptersAddresses(
                AF_INET.0 as u32,
                flags,
                None,
                Some(buf.as_mut_ptr() as *mut IP_ADAPTER_ADDRESSES_LH),
                &mut buf_len,
            );
            if res == ERROR_BUFFER_OVERFLOW.0 {
                buf.resize(buf_len as usize, 0);
                res = GetAdaptersAddresses(
                    AF_INET.0 as u32,
                    flags,
                    None,
                    Some(buf.as_mut_ptr() as *mut IP_ADAPTER_ADDRESSES_LH),
                    &mut buf_len,
                );
            }
            if res != NO_ERROR.0 {
                return out;
            }

            let mut cur = buf.as_ptr() as *const IP_ADAPTER_ADDRESSES_LH;
            while !cur.is_null() {
                let a = &*cur;
                if a.OperStatus == IfOperStatusUp {
                    let name = pwstr_to_string(a.FriendlyName);
                    let desc = pwstr_to_string(a.Description);
                    let if_index = a.Anonymous1.Anonymous.IfIndex;
                    let is_wifi = a.IfType == 71
                        || name.to_lowercase().contains("wi-fi")
                        || desc.to_lowercase().contains("wireless");
                    let is_virtual = is_virtual_adapter(&name, &desc);

                    let mut ip_str = String::new();
                    let mut prefix = 24u8;
                    let mut uni = a.FirstUnicastAddress;
                    while !uni.is_null() {
                        let u = &*uni;
                        if !u.Address.lpSockaddr.is_null() {
                            let sa = &*(u.Address.lpSockaddr as *const SOCKADDR_IN);
                            if sa.sin_family == AF_INET {
                                let addr = Ipv4Addr::from(u32::from_be(sa.sin_addr.S_un.S_addr));
                                if !addr.is_loopback() && !addr.is_link_local() {
                                    ip_str = addr.to_string();
                                    prefix = u.OnLinkPrefixLength;
                                    break;
                                }
                            }
                        }
                        uni = u.Next;
                    }

                    let mut gateway = None;
                    let mut gw = a.FirstGatewayAddress;
                    while !gw.is_null() {
                        let g = &*gw;
                        if !g.Address.lpSockaddr.is_null() {
                            let sa = &*(g.Address.lpSockaddr as *const SOCKADDR_IN);
                            if sa.sin_family == AF_INET {
                                let addr = Ipv4Addr::from(u32::from_be(sa.sin_addr.S_un.S_addr));
                                if !addr.is_unspecified() {
                                    gateway = Some(addr.to_string());
                                    break;
                                }
                            }
                        }
                        gw = g.Next;
                    }

                    if !ip_str.is_empty() {
                        let metric = get_interface_metric_native(if_index);
                        out.push(NetworkAdapterInfo {
                            name,
                            description: desc,
                            interface_index: if_index,
                            ip: ip_str,
                            subnet_prefix: prefix,
                            gateway,
                            ssid: if is_wifi { current_ssid.clone() } else { None },
                            network_category: current_cat.clone(),
                            interface_metric: metric,
                            is_wifi,
                            is_virtual,
                        });
                    }
                }
                cur = a.Next;
            }
        }

        out.sort_by_key(|a| (a.is_virtual, !a.is_wifi, a.interface_metric));
        out
    }

    fn add_fw_rule(
        name: &str,
        protocol: i32,
        local_ports: Option<&str>,
        inbound: bool,
    ) {
        init_com();
        unsafe {
            let Ok(policy): windows::core::Result<INetFwPolicy2> =
                CoCreateInstance(&NetFwPolicy2, None, CLSCTX_ALL)
            else {
                return;
            };
            let Ok(rules) = policy.Rules() else { return };
            let b_name = BSTR::from(name);
            let _ = rules.Remove(&b_name);

            let Ok(rule): windows::core::Result<INetFwRule> =
                CoCreateInstance(&NetFwRule, None, CLSCTX_ALL)
            else {
                return;
            };
            let _ = rule.SetName(&b_name);
            let _ = rule.SetDescription(&BSTR::from("Managed automatically by LanGuard"));
            let _ = rule.SetProtocol(protocol);
            if let Some(ports) = local_ports {
                let _ = rule.SetLocalPorts(&BSTR::from(ports));
            }
            let _ = rule.SetDirection(if inbound {
                NET_FW_RULE_DIR_IN
            } else {
                NET_FW_RULE_DIR_OUT
            });
            let _ = rule.SetAction(NET_FW_ACTION_ALLOW);
            let _ = rule.SetProfiles(NET_FW_PROFILE2_ALL.0);
            let _ = rule.SetEnabled(VARIANT_BOOL(-1));
            let _ = rules.Add(&rule);
        }
    }

    fn remove_fw_rule(name: &str) {
        init_com();
        unsafe {
            let Ok(policy): windows::core::Result<INetFwPolicy2> =
                CoCreateInstance(&NetFwPolicy2, None, CLSCTX_ALL)
            else {
                return;
            };
            if let Ok(rules) = policy.Rules() {
                let _ = rules.Remove(&BSTR::from(name));
            }
        }
    }

    pub fn install_lan_firewall_rules() {
        // ICMPv4 (Ping) = protocol 1
        add_fw_rule("LanGuard-Temp-Ping-In", 1, None, true);
        add_fw_rule("LanGuard-Temp-Ping-Out", 1, None, false);
        add_fw_rule(
            "LanGuard-Temp-Discovery-In",
            NET_FW_IP_PROTOCOL_UDP.0,
            Some("45454-45455"),
            true,
        );
        add_fw_rule(
            "LanGuard-Temp-FileDrop-In",
            NET_FW_IP_PROTOCOL_TCP.0,
            Some("45457,45458"),
            true,
        );
    }

    pub fn remove_lan_firewall_rules() {
        for name in [
            "LanGuard-Temp-Ping-In",
            "LanGuard-Temp-Ping-Out",
            "LanGuard-Temp-Discovery-In",
            "LanGuard-Temp-FileDrop-In",
        ] {
            remove_fw_rule(name);
        }
    }

    pub fn set_self_share_rule(enable: bool) {
        if enable {
            add_fw_rule(
                "LanGuard-SelfShare-In",
                NET_FW_IP_PROTOCOL_TCP.0,
                Some("45458"),
                true,
            );
        } else {
            remove_fw_rule("LanGuard-SelfShare-In");
        }
    }
}

pub async fn set_self_share_firewall_rule(enable: bool) -> Result<()> {
    #[cfg(windows)]
    {
        let _ = tokio::task::spawn_blocking(move || win_net::set_self_share_rule(enable)).await;
    }
    #[cfg(not(windows))]
    let _ = enable;
    Ok(())
}

pub async fn get_current_ssid() -> Option<String> {
    #[cfg(windows)]
    {
        tokio::task::spawn_blocking(win_net::get_current_ssid_native)
            .await
            .ok()
            .flatten()
    }
    #[cfg(not(windows))]
    {
        None
    }
}

pub async fn discover_adapters() -> Vec<NetworkAdapterInfo> {
    #[cfg(windows)]
    {
        let list = tokio::task::spawn_blocking(win_net::discover_adapters_native)
            .await
            .unwrap_or_default();
        if !list.is_empty() {
            return list;
        }
    }

    // Fallback via local-ip-address
    let ip = local_ip_address::local_ip()
        .map(|i| i.to_string())
        .unwrap_or_else(|_| "127.0.0.1".to_string());
    vec![NetworkAdapterInfo {
        name: "Default Adapter".to_string(),
        description: "Primary Network Interface".to_string(),
        interface_index: 1,
        ip,
        subnet_prefix: 24,
        gateway: None,
        ssid: None,
        network_category: "Private".to_string(),
        interface_metric: 25,
        is_wifi: true,
        is_virtual: false,
    }]
}

pub async fn refresh_adapters_in_state(state: &AppState) -> Vec<NetworkAdapterInfo> {
    let adapters = discover_adapters().await;
    let mut s = state.inner.write().await;
    s.adapters = adapters.clone();

    let chosen = s
        .selected_adapter_index
        .and_then(|idx| adapters.iter().find(|a| a.interface_index == idx))
        .or_else(|| adapters.iter().find(|a| !a.is_virtual))
        .or_else(|| adapters.first());

    if let Some(a) = chosen {
        s.selected_adapter_index = Some(a.interface_index);
        s.local_ip = a.ip.clone();
        s.subnet_prefix = a.subnet_prefix;
    }
    adapters
}

pub async fn run_health_check(state: &AppState) -> LanHealthReport {
    let adapters = refresh_adapters_in_state(state).await;
    let (selected_idx, peer_count) = {
        let s = state.inner.read().await;
        (s.selected_adapter_index, s.peers.len())
    };

    let selected = selected_idx
        .and_then(|idx| adapters.iter().find(|a| a.interface_index == idx))
        .or_else(|| adapters.iter().find(|a| !a.is_virtual))
        .or_else(|| adapters.first())
        .cloned();

    let virtual_adapters: Vec<String> = adapters
        .iter()
        .filter(|a| a.is_virtual)
        .map(|a| format!("{} ({})", a.name, a.ip))
        .collect();

    let mut warnings = Vec::new();
    let is_private = selected
        .as_ref()
        .map(|a| a.network_category.eq_ignore_ascii_case("Private"))
        .unwrap_or(false);
    let metric_ok = selected
        .as_ref()
        .map(|a| a.interface_metric <= 5)
        .unwrap_or(false);

    if let Some(ref a) = selected {
        if !is_private {
            warnings.push(format!(
                "Adapter '{}' is set to '{}' profile — Windows blocks Ping & LAN games on Public Wi-Fi.",
                a.name, a.network_category
            ));
        }
        if !metric_ok {
            warnings.push(format!(
                "Adapter '{}' priority metric is {} (recommended: 1 so games bypass VPN/virtual adapters).",
                a.name, a.interface_metric
            ));
        }
    } else {
        warnings.push("No active IPv4 network adapter detected.".to_string());
    }

    if !virtual_adapters.is_empty() {
        warnings.push(format!(
            "Active virtual/VPN adapter(s) detected: {}. Click 'Fix All LAN Issues' so games bind to your physical adapter.",
            virtual_adapters.join(", ")
        ));
    }

    let ap_iso = peer_count == 0;
    if ap_iso {
        warnings.push(
            "No other LanGuard peers detected yet. Click Refresh, or ensure AP Isolation is off on the hotspot/router."
                .to_string(),
        );
    }

    let summary = if is_private && metric_ok && peer_count > 0 {
        "LAN Ready — Private profile, priority Metric 1, peers reachable.".to_string()
    } else if is_private && metric_ok {
        "Local adapter optimized (Private + Metric 1). Waiting for LAN peers.".to_string()
    } else {
        "LAN tweaks recommended — click 'Fix All LAN Issues'.".to_string()
    };

    LanHealthReport {
        adapter: selected,
        virtual_adapters_detected: virtual_adapters,
        is_private_network: is_private,
        metric_optimized: metric_ok,
        ap_isolation_suspected: ap_iso,
        warnings,
        summary,
    }
}

pub async fn fix_all_lan_issues(state: &AppState) -> Result<LanHealthReport> {
    let adapters = refresh_adapters_in_state(state).await;
    let selected_idx = state.inner.read().await.selected_adapter_index;
    let target = selected_idx
        .and_then(|idx| adapters.iter().find(|a| a.interface_index == idx))
        .or_else(|| adapters.iter().find(|a| !a.is_virtual))
        .or_else(|| adapters.first())
        .cloned()
        .ok_or_else(|| anyhow::anyhow!("No active network adapter found to optimize."))?;

    let snap_path = snapshot_file_path();
    if !snap_path.exists() {
        let snap = NetworkSnapshot {
            interface_index: target.interface_index,
            original_metric: target.interface_metric,
            original_category: target.network_category.clone(),
            firewall_rules_added: true,
        };
        if let Ok(json) = serde_json::to_string_pretty(&snap) {
            let _ = std::fs::write(&snap_path, json);
        }
    }

    #[cfg(windows)]
    {
        let idx = target.interface_index;
        tokio::task::spawn_blocking(move || {
            win_net::set_connected_networks_category_native(true);
            win_net::set_interface_metric_native(idx, 1, false);
            win_net::install_lan_firewall_rules();
        })
        .await?;
    }

    let report = run_health_check(state).await;
    state.emit_ui(UiEvent::StateChanged);
    Ok(report)
}

pub async fn restore_network_snapshot() -> Result<()> {
    let snap_path = snapshot_file_path();
    if !snap_path.exists() {
        #[cfg(windows)]
        {
            let _ = tokio::task::spawn_blocking(win_net::remove_lan_firewall_rules).await;
        }
        return Ok(());
    }

    let raw = std::fs::read_to_string(&snap_path).unwrap_or_default();
    if let Ok(snap) = serde_json::from_str::<NetworkSnapshot>(&raw) {
        #[cfg(windows)]
        {
            tokio::task::spawn_blocking(move || {
                win_net::remove_lan_firewall_rules();
                win_net::set_interface_metric_native(
                    snap.interface_index,
                    snap.original_metric,
                    true,
                );
                if snap.original_category.eq_ignore_ascii_case("Public") {
                    win_net::set_connected_networks_category_native(false);
                }
            })
            .await?;
        }
        #[cfg(not(windows))]
        let _ = snap;
    }

    let _ = std::fs::remove_file(&snap_path);
    Ok(())
}

async fn apply_local_policy_core(state: &AppState, policy: InternetPolicy) -> Result<()> {
    let (local_ip, prefix, unblocked) = {
        let s = state.inner.read().await;
        (s.local_ip.clone(), s.subnet_prefix, s.unblocked_exes.clone())
    };

    {
        let mut wfp = state.wfp.lock().await;
        let _ = (&local_ip, prefix);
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

    let ssid = if matches!(policy, InternetPolicy::BlockAll | InternetPolicy::AppWhitelist { .. }) {
        get_current_ssid().await
    } else {
        None
    };

    {
        let mut s = state.inner.write().await;
        s.data_blocker_active = matches!(
            policy,
            InternetPolicy::BlockAll | InternetPolicy::AppWhitelist { .. }
        );
        s.policy = policy.clone();
        s.traffic.data_blocker_active = s.data_blocker_active;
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
