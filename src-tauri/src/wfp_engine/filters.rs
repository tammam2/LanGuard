use super::session::to_wide;
use crate::wfp_ffi::*;
use anyhow::Result;
use std::ffi::c_void;
use std::ptr;

/// Exact FWP_DATA_TYPE value from Windows SDK fwptypes.h for IPv6 addr+prefix.
const FWP_V6_ADDR_MASK: UINT32 = 0x0000_0101;

#[repr(C)]
#[derive(Copy, Clone)]
struct FwpV6AddrAndMask {
    addr: [u8; 16],
    prefix_length: u8,
}

/// Private / LAN IPv4 subnets in host byte order: (addr, mask, display label).
const LAN_SUBNETS: [(u32, u32, &str); 7] = [
    (0x7F00_0000, 0xFF00_0000, "Allow Loopback 127.0.0.0/8"),
    (0x0A00_0000, 0xFF00_0000, "Allow LAN 10.0.0.0/8"),
    (0xAC10_0000, 0xFFF0_0000, "Allow LAN 172.16.0.0/12"),
    (0xC0A8_0000, 0xFFFF_0000, "Allow LAN 192.168.0.0/16"),
    (0xA9FE_0000, 0xFFFF_0000, "Allow Link-Local 169.254.0.0/16"),
    (0xE000_0000, 0xF000_0000, "Allow Multicast 224.0.0.0/4"),
    (0xFFFF_FFFF, 0xFFFF_FFFF, "Allow Broadcast 255.255.255.255/32"),
];

const LAN_V6_SUBNETS: [([u8; 16], u8, &str); 2] = [
    (
        [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1],
        128,
        "Allow Loopback ::1/128",
    ),
    (
        [0xFE, 0x80, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        10,
        "Allow Link-Local fe80::/10",
    ),
];

const PRIVATE_RANGES: [(u32, u32); 3] = [
    (0xC0A8_0000, 0xFFFF_0000),
    (0x0A00_0000, 0xFF00_0000),
    (0xAC10_0000, 0xFFF0_0000),
];

struct AppIdBlob(*mut FWP_BYTE_BLOB);

impl AppIdBlob {
    fn from_path(exe_path: &str) -> std::result::Result<Self, u32> {
        let wide_path = to_wide(exe_path);
        let mut app_blob: *mut FWP_BYTE_BLOB = ptr::null_mut();
        let status = unsafe { FwpmGetAppIdFromFileName0(wide_path.as_ptr(), &mut app_blob) };
        if status != 0 || app_blob.is_null() {
            return Err(status);
        }
        Ok(Self(app_blob))
    }

    fn as_ptr(&self) -> *mut FWP_BYTE_BLOB {
        self.0
    }
}

impl Drop for AppIdBlob {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                let mut raw = self.0 as *mut c_void;
                FwpmFreeMemory0(&mut raw);
            }
        }
    }
}

fn remote_addr_condition(addr_mask: &mut FWP_V4_ADDR_AND_MASK) -> FWPM_FILTER_CONDITION0 {
    FWPM_FILTER_CONDITION0 {
        field_key: FWPM_CONDITION_IP_REMOTE_ADDRESS,
        match_type: FWP_MATCH_EQUAL,
        condition_value: FWP_VALUE0 {
            value_type: FWP_V4_ADDR_MASK,
            value: FWP_VALUE0_UNION {
                v4_addr_mask: addr_mask,
            },
        },
    }
}

fn remote_v6_addr_condition(addr_mask: &mut FwpV6AddrAndMask) -> FWPM_FILTER_CONDITION0 {
    FWPM_FILTER_CONDITION0 {
        field_key: FWPM_CONDITION_IP_REMOTE_ADDRESS,
        match_type: FWP_MATCH_EQUAL,
        condition_value: FWP_VALUE0 {
            value_type: FWP_V6_ADDR_MASK,
            value: FWP_VALUE0_UNION {
                raw_ptr: addr_mask as *mut FwpV6AddrAndMask as *mut c_void,
            },
        },
    }
}

fn app_id_condition(app_blob: *mut FWP_BYTE_BLOB) -> FWPM_FILTER_CONDITION0 {
    FWPM_FILTER_CONDITION0 {
        field_key: FWPM_CONDITION_ALE_APP_ID,
        match_type: FWP_MATCH_EQUAL,
        condition_value: FWP_VALUE0 {
            value_type: FWP_BYTE_BLOB_TYPE,
            value: FWP_VALUE0_UNION {
                byte_blob: app_blob,
            },
        },
    }
}

/// Builds and registers a single WFP filter on `engine_handle`.
/// Callers must keep any pointees referenced inside `conditions` alive for this call.
unsafe fn add_filter(
    engine_handle: HANDLE,
    label: &str,
    layer_key: GUID,
    weight: u8,
    action_type: UINT32,
    conditions: &mut [FWPM_FILTER_CONDITION0],
) -> std::result::Result<u64, u32> {
    let mut name_w = to_wide(label);
    let (num_filter_conditions, filter_condition) = if conditions.is_empty() {
        (0, ptr::null_mut())
    } else {
        (conditions.len() as UINT32, conditions.as_mut_ptr())
    };

    let filter = FWPM_FILTER0 {
        filter_key: GUID::default(),
        display_data: FWPM_DISPLAY_DATA0 {
            name: name_w.as_mut_ptr(),
            description: ptr::null_mut(),
        },
        flags: 0,
        provider_key: ptr::null_mut(),
        provider_data: FWP_BYTE_BLOB::default(),
        layer_key,
        sub_layer_key: LANGUARD_SUBLAYER_GUID,
        weight: FWP_VALUE0 {
            value_type: FWP_UINT8,
            value: FWP_VALUE0_UNION { uint8: weight },
        },
        num_filter_conditions,
        filter_condition,
        action: FWPM_ACTION0 {
            action_type,
            action_key: FWPM_ACTION0_UNION {
                filter_type: GUID::default(),
            },
        },
        context: FWPM_FILTER0_CONTEXT { raw_context: 0 },
        reserved: ptr::null_mut(),
        filter_id: 0,
        effective_weight: FWP_VALUE0::default(),
    };

    let mut id: u64 = 0;
    let res = FwpmFilterAdd0(engine_handle, &filter, ptr::null(), &mut id);
    if res != 0 {
        Err(res)
    } else {
        Ok(id)
    }
}

pub(super) fn install_lan_only_filters(engine_handle: HANDLE) -> Result<Vec<u64>> {
    unsafe {
        let tx = FwpmTransactionBegin0(engine_handle, 0);
        if tx != 0 {
            anyhow::bail!("FwpmTransactionBegin0 failed: 0x{:08X}", tx);
        }

        let mut added_ids = Vec::new();
        let mut failed_code: Option<u32> = None;

        // 1. Permit LAN subnets with high weight (10)
        for (addr, mask, label) in &LAN_SUBNETS {
            let mut addr_mask = FWP_V4_ADDR_AND_MASK {
                addr: *addr,
                mask: *mask,
            };
            let mut conds = [remote_addr_condition(&mut addr_mask)];
            match add_filter(
                engine_handle,
                label,
                FWPM_LAYER_ALE_AUTH_CONNECT_V4,
                10,
                FWP_ACTION_PERMIT,
                &mut conds,
            ) {
                Ok(id) => added_ids.push(id),
                Err(code) => {
                    failed_code = Some(code);
                    break;
                }
            }
        }

        // 2. Permit IPv6 loopback (::1/128) & link-local (fe80::/10) with high weight (10)
        if failed_code.is_none() {
            for (addr, prefix_length, label) in &LAN_V6_SUBNETS {
                let mut v6_mask = FwpV6AddrAndMask {
                    addr: *addr,
                    prefix_length: *prefix_length,
                };
                let mut conds = [remote_v6_addr_condition(&mut v6_mask)];
                match add_filter(
                    engine_handle,
                    label,
                    FWPM_LAYER_ALE_AUTH_CONNECT_V6,
                    10,
                    FWP_ACTION_PERMIT,
                    &mut conds,
                ) {
                    Ok(id) => added_ids.push(id),
                    Err(code) => {
                        failed_code = Some(code);
                        break;
                    }
                }
            }
        }

        // 3. Block all remaining outbound IPv4 internet (weight 1)
        if failed_code.is_none() {
            match add_filter(
                engine_handle,
                "LanGuard Block Outbound IPv4 Internet",
                FWPM_LAYER_ALE_AUTH_CONNECT_V4,
                1,
                FWP_ACTION_BLOCK,
                &mut [],
            ) {
                Ok(id) => added_ids.push(id),
                Err(code) => failed_code = Some(code),
            }
        }

        // 4. Block outbound IPv6 internet leaks (weight 1)
        if failed_code.is_none() {
            match add_filter(
                engine_handle,
                "LanGuard Block Outbound IPv6 Internet",
                FWPM_LAYER_ALE_AUTH_CONNECT_V6,
                1,
                FWP_ACTION_BLOCK,
                &mut [],
            ) {
                Ok(id) => added_ids.push(id),
                Err(code) => failed_code = Some(code),
            }
        }

        if let Some(code) = failed_code {
            let _ = FwpmTransactionAbort0(engine_handle);
            anyhow::bail!("Failed adding WFP LAN-only filters: 0x{:08X}", code);
        }

        let commit = FwpmTransactionCommit0(engine_handle);
        if commit != 0 {
            anyhow::bail!("FwpmTransactionCommit0 failed: 0x{:08X}", commit);
        }

        Ok(added_ids)
    }
}

pub(super) fn add_app_internet_allow(engine_handle: HANDLE, exe_path: &str) -> Result<Vec<u64>> {
    let app_blob = AppIdBlob::from_path(exe_path).map_err(|status| {
        anyhow::anyhow!(
            "FwpmGetAppIdFromFileName0 failed for '{}' (0x{:08X})",
            exe_path,
            status
        )
    })?;

    let label_v4 = format!("LanGuard App Internet Allow (IPv4): {}", exe_path);
    let mut conds_v4 = [app_id_condition(app_blob.as_ptr())];
    let id_v4 = unsafe {
        add_filter(
            engine_handle,
            &label_v4,
            FWPM_LAYER_ALE_AUTH_CONNECT_V4,
            12,
            FWP_ACTION_PERMIT,
            &mut conds_v4,
        )
    }
    .map_err(|res| anyhow::anyhow!("Failed to add app allow filter: 0x{:08X}", res))?;

    let mut ids = vec![id_v4];
    let label_v6 = format!("LanGuard App Internet Allow (IPv6): {}", exe_path);
    let mut conds_v6 = [app_id_condition(app_blob.as_ptr())];
    if let Ok(id_v6) = unsafe {
        add_filter(
            engine_handle,
            &label_v6,
            FWPM_LAYER_ALE_AUTH_CONNECT_V6,
            12,
            FWP_ACTION_PERMIT,
            &mut conds_v6,
        )
    } {
        ids.push(id_v6);
    }

    Ok(ids)
}

pub(super) fn add_game_lan_filters(engine_handle: HANDLE, exe_path: &str) -> Result<Vec<u64>> {
    let app_blob = AppIdBlob::from_path(exe_path).map_err(|status| {
        anyhow::anyhow!(
            "Could not resolve App ID for '{}' (0x{:08X})",
            exe_path,
            status
        )
    })?;

    let mut ids = Vec::new();
    let layers = [
        (FWPM_LAYER_ALE_AUTH_RECV_ACCEPT_V4, "Inbound LAN"),
        (FWPM_LAYER_ALE_AUTH_CONNECT_V4, "Outbound LAN"),
    ];

    for (layer, dir) in layers {
        let label = format!("LanGuard Game {} Allow", dir);
        for (addr, mask) in PRIVATE_RANGES {
            let mut addr_mask = FWP_V4_ADDR_AND_MASK { addr, mask };
            let mut conds = [
                app_id_condition(app_blob.as_ptr()),
                remote_addr_condition(&mut addr_mask),
            ];
            let res = unsafe {
                add_filter(engine_handle, &label, layer, 14, FWP_ACTION_PERMIT, &mut conds)
            };
            if let Ok(id) = res {
                ids.push(id);
            }
        }
    }

    if ids.is_empty() {
        anyhow::bail!(
            "Failed to add any WFP LAN permit filters for '{}'",
            exe_path
        );
    }

    Ok(ids)
}

pub(super) fn delete_filters(engine_handle: HANDLE, ids: impl IntoIterator<Item = u64>) {
    unsafe {
        for id in ids {
            let _ = FwpmFilterDeleteById0(engine_handle, id);
        }
    }
}
