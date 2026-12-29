use crate::models::NetworkAdapterInfo;
use std::net::Ipv4Addr;
use windows::core::PWSTR;
use windows::Win32::Foundation::{BOOLEAN, ERROR_BUFFER_OVERFLOW, NO_ERROR};
use windows::Win32::NetworkManagement::IpHelper::{
    GetAdaptersAddresses, GetIpInterfaceEntry, SetIpInterfaceEntry, GAA_FLAG_INCLUDE_GATEWAYS,
    GAA_FLAG_INCLUDE_PREFIX, IP_ADAPTER_ADDRESSES_LH, MIB_IPINTERFACE_ROW,
};
use windows::Win32::NetworkManagement::Ndis::IfOperStatusUp;
use windows::Win32::NetworkManagement::WiFi::{
    wlan_intf_opcode_current_connection, WlanCloseHandle, WlanEnumInterfaces, WlanFreeMemory,
    WlanOpenHandle, WlanQueryInterface, WLAN_CONNECTION_ATTRIBUTES, WLAN_INTERFACE_INFO_LIST,
};
use windows::Win32::Networking::NetworkListManager::{
    INetworkListManager, NetworkListManager, NLM_ENUM_NETWORK_CONNECTED,
    NLM_NETWORK_CATEGORY_PRIVATE, NLM_NETWORK_CATEGORY_PUBLIC,
};
use windows::Win32::Networking::WinSock::{AF_INET, SOCKADDR_IN};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CLSCTX_ALL, COINIT_MULTITHREADED,
};

const VIRTUAL_ADAPTER_PATTERNS: &[&str] = &[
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

pub(super) fn init_com() {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
}

fn is_virtual_adapter(name: &str, desc: &str) -> bool {
    let combined = format!("{} {}", name.to_lowercase(), desc.to_lowercase());
    VIRTUAL_ADAPTER_PATTERNS.iter().any(|p| combined.contains(p))
}

unsafe fn pwstr_to_string(p: PWSTR) -> String {
    if p.is_null() {
        return String::new();
    }
    p.to_string().unwrap_or_default()
}

unsafe fn extract_ipv4(ptr: *const SOCKADDR_IN) -> Option<Ipv4Addr> {
    if ptr.is_null() {
        return None;
    }
    let sa = &*ptr;
    if sa.sin_family == AF_INET {
        Some(Ipv4Addr::from(u32::from_be(sa.sin_addr.S_un.S_addr)))
    } else {
        None
    }
}

pub(super) fn get_current_ssid_native() -> Option<String> {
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

/// Inspects connected networks (returning `"Public"` if any is public, else `"Private"`),
/// or updates all connected networks to Private/Public when `set_private` is `Some`.
fn connected_networks_category(set_private: Option<bool>) -> String {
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
        let target = set_private.map(|private| {
            if private {
                NLM_NETWORK_CATEGORY_PRIVATE
            } else {
                NLM_NETWORK_CATEGORY_PUBLIC
            }
        });
        let mut any_public = false;
        loop {
            let mut net = [None];
            let mut fetched = 0u32;
            if enum_nets.Next(&mut net, Some(&mut fetched)).is_err() || fetched == 0 {
                break;
            }
            if let Some(n) = &net[0] {
                if let Some(cat) = target {
                    let _ = n.SetCategory(cat);
                } else if let Ok(cat) = n.GetCategory() {
                    if cat == NLM_NETWORK_CATEGORY_PUBLIC {
                        any_public = true;
                    }
                }
            }
        }
        if any_public {
            "Public".to_string()
        } else {
            "Private".to_string()
        }
    }
}

pub(super) fn set_connected_networks_category_native(private: bool) {
    let _ = connected_networks_category(Some(private));
}

fn get_interface_metric_native(if_index: u32) -> u32 {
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

pub(super) fn set_interface_metric_native(if_index: u32, metric: u32, auto: bool) -> bool {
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

pub(super) fn discover_adapters_native() -> Vec<NetworkAdapterInfo> {
    let mut out = Vec::new();
    let current_ssid = get_current_ssid_native();
    let current_cat = connected_networks_category(None);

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
                    if let Some(addr) = extract_ipv4(u.Address.lpSockaddr as *const SOCKADDR_IN) {
                        if !addr.is_loopback() && !addr.is_link_local() {
                            ip_str = addr.to_string();
                            prefix = u.OnLinkPrefixLength;
                            break;
                        }
                    }
                    uni = u.Next;
                }

                let mut gateway = None;
                let mut gw = a.FirstGatewayAddress;
                while !gw.is_null() {
                    let g = &*gw;
                    if let Some(addr) = extract_ipv4(g.Address.lpSockaddr as *const SOCKADDR_IN) {
                        if !addr.is_unspecified() {
                            gateway = Some(addr.to_string());
                            break;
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
