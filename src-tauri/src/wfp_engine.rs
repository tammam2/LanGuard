use anyhow::Result;

#[cfg(windows)]
use crate::wfp_ffi::*;
#[cfg(windows)]
use std::collections::HashMap;
#[cfg(windows)]
use std::ffi::c_void;
#[cfg(windows)]
use std::ptr;

#[cfg(windows)]
fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Ephemeral Windows Filtering Platform (WFP) engine.
/// Uses FWPM_SESSION_FLAG_DYNAMIC so every single filter and sublayer is
/// automatically destroyed by the Windows kernel the instant LanGuard exits or crashes.
pub struct WfpEngine {
    #[cfg(windows)]
    engine_handle: HANDLE,
    active_lan_block: bool,
    #[cfg(windows)]
    block_filter_ids: Vec<u64>,
    #[cfg(windows)]
    allowed_app_filters: HashMap<String, u64>,
    #[cfg(windows)]
    unblocked_game_filters: HashMap<String, Vec<u64>>,
}

// SAFETY: Access to WfpEngine is serialized via tokio::sync::Mutex in AppState.
unsafe impl Send for WfpEngine {}

impl WfpEngine {
    pub fn new() -> Self {
        Self {
            #[cfg(windows)]
            engine_handle: ptr::null_mut(),
            active_lan_block: false,
            #[cfg(windows)]
            block_filter_ids: Vec::new(),
            #[cfg(windows)]
            allowed_app_filters: HashMap::new(),
            #[cfg(windows)]
            unblocked_game_filters: HashMap::new(),
        }
    }

    pub fn is_blocking(&self) -> bool {
        self.active_lan_block
    }

    #[cfg(windows)]
    fn ensure_session(&mut self) -> Result<()> {
        if !self.engine_handle.is_null() {
            return Ok(());
        }

        let mut name_w = to_wide("LanGuard Dynamic Session");
        let mut desc_w = to_wide("Ephemeral zero-leak LAN firewall session (auto-cleans on exit)");
        let mut session = FWPM_SESSION0::default();
        session.display_data.name = name_w.as_mut_ptr();
        session.display_data.description = desc_w.as_mut_ptr();
        session.flags = FWPM_SESSION_FLAG_DYNAMIC;

        let mut handle: HANDLE = ptr::null_mut();
        let status = unsafe {
            FwpmEngineOpen0(
                ptr::null(),
                RPC_C_AUTHN_WINNT,
                ptr::null(),
                &session,
                &mut handle,
            )
        };
        if status != 0 {
            anyhow::bail!(
                "FwpmEngineOpen0 failed (error 0x{:08X}). Run LanGuard as Administrator.",
                status
            );
        }

        // Register LanGuard sublayer inside this dynamic session
        let mut sl_name = to_wide("LanGuard Sublayer");
        let mut sl_desc = to_wide("LanGuard ephemeral LAN-only sublayer");
        let sublayer = FWPM_SUBLAYER0 {
            sub_layer_key: LANGUARD_SUBLAYER_GUID,
            display_data: FWPM_DISPLAY_DATA0 {
                name: sl_name.as_mut_ptr(),
                description: sl_desc.as_mut_ptr(),
            },
            flags: 0,
            provider_key: ptr::null_mut(),
            provider_data: FWP_BYTE_BLOB::default(),
            weight: 0xFFFF,
        };

        let sl_status = unsafe { FwpmSubLayerAdd0(handle, &sublayer, ptr::null()) };
        // Ignore FWP_E_ALREADY_EXISTS (0x80320009)
        if sl_status != 0 && sl_status != 0x8032_0009 {
            unsafe { FwpmEngineClose0(handle) };
            anyhow::bail!("FwpmSubLayerAdd0 failed (error 0x{:08X})", sl_status);
        }

        self.engine_handle = handle;
        Ok(())
    }

    /// Enable LAN-Only Data Blocker: permits private RFC 1918, loopback, link-local,
    /// multicast, and broadcast; blocks all other IPv4 & IPv6 outbound internet traffic.
    pub fn enable_lan_only_block(&mut self) -> Result<()> {
        if self.active_lan_block {
            return Ok(());
        }

        #[cfg(windows)]
        {
            self.ensure_session()?;

            // Private / LAN subnets in host byte order: (addr, mask)
            let lan_subnets: [(u32, u32, &str); 7] = [
                (0x7F00_0000, 0xFF00_0000, "Allow Loopback 127.0.0.0/8"),
                (0x0A00_0000, 0xFF00_0000, "Allow LAN 10.0.0.0/8"),
                (0xAC10_0000, 0xFFF0_0000, "Allow LAN 172.16.0.0/12"),
                (0xC0A8_0000, 0xFFFF_0000, "Allow LAN 192.168.0.0/16"),
                (0xA9FE_0000, 0xFFFF_0000, "Allow Link-Local 169.254.0.0/16"),
                (0xE000_0000, 0xF000_0000, "Allow Multicast 224.0.0.0/4"),
                (0xFFFF_FFFF, 0xFFFF_FFFF, "Allow Broadcast 255.255.255.255/32"),
            ];

            unsafe {
                let tx = FwpmTransactionBegin0(self.engine_handle, 0);
                if tx != 0 {
                    anyhow::bail!("FwpmTransactionBegin0 failed: 0x{:08X}", tx);
                }

                let mut added_ids = Vec::new();
                let mut failed_code: Option<u32> = None;

                // 1. Permit LAN subnets with high weight (10)
                for (addr, mask, label) in &lan_subnets {
                    let mut name_w = to_wide(label);
                    let mut addr_mask = FWP_V4_ADDR_AND_MASK {
                        addr: *addr,
                        mask: *mask,
                    };
                    let mut cond = FWPM_FILTER_CONDITION0 {
                        field_key: FWPM_CONDITION_IP_REMOTE_ADDRESS,
                        match_type: FWP_MATCH_EQUAL,
                        condition_value: FWP_VALUE0 {
                            value_type: FWP_V4_ADDR_MASK,
                            value: FWP_VALUE0_UNION {
                                v4_addr_mask: &mut addr_mask,
                            },
                        },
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
                        layer_key: FWPM_LAYER_ALE_AUTH_CONNECT_V4,
                        sub_layer_key: LANGUARD_SUBLAYER_GUID,
                        weight: FWP_VALUE0 {
                            value_type: FWP_UINT8,
                            value: FWP_VALUE0_UNION { uint8: 10 },
                        },
                        num_filter_conditions: 1,
                        filter_condition: &mut cond,
                        action: FWPM_ACTION0 {
                            action_type: FWP_ACTION_PERMIT,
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
                    let res = FwpmFilterAdd0(self.engine_handle, &filter, ptr::null(), &mut id);
                    if res != 0 {
                        failed_code = Some(res);
                        break;
                    }
                    added_ids.push(id);
                }

                // 2. Block all remaining outbound IPv4 internet (weight 1)
                if failed_code.is_none() {
                    let mut name_w = to_wide("LanGuard Block Outbound IPv4 Internet");
                    let block_v4 = FWPM_FILTER0 {
                        filter_key: GUID::default(),
                        display_data: FWPM_DISPLAY_DATA0 {
                            name: name_w.as_mut_ptr(),
                            description: ptr::null_mut(),
                        },
                        flags: 0,
                        provider_key: ptr::null_mut(),
                        provider_data: FWP_BYTE_BLOB::default(),
                        layer_key: FWPM_LAYER_ALE_AUTH_CONNECT_V4,
                        sub_layer_key: LANGUARD_SUBLAYER_GUID,
                        weight: FWP_VALUE0 {
                            value_type: FWP_UINT8,
                            value: FWP_VALUE0_UNION { uint8: 1 },
                        },
                        num_filter_conditions: 0,
                        filter_condition: ptr::null_mut(),
                        action: FWPM_ACTION0 {
                            action_type: FWP_ACTION_BLOCK,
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
                    let res = FwpmFilterAdd0(self.engine_handle, &block_v4, ptr::null(), &mut id);
                    if res != 0 {
                        failed_code = Some(res);
                    } else {
                        added_ids.push(id);
                    }
                }

                // 3. Block outbound IPv6 internet leaks (weight 1)
                if failed_code.is_none() {
                    let mut name_w = to_wide("LanGuard Block Outbound IPv6 Internet");
                    let block_v6 = FWPM_FILTER0 {
                        filter_key: GUID::default(),
                        display_data: FWPM_DISPLAY_DATA0 {
                            name: name_w.as_mut_ptr(),
                            description: ptr::null_mut(),
                        },
                        flags: 0,
                        provider_key: ptr::null_mut(),
                        provider_data: FWP_BYTE_BLOB::default(),
                        layer_key: FWPM_LAYER_ALE_AUTH_CONNECT_V6,
                        sub_layer_key: LANGUARD_SUBLAYER_GUID,
                        weight: FWP_VALUE0 {
                            value_type: FWP_UINT8,
                            value: FWP_VALUE0_UNION { uint8: 1 },
                        },
                        num_filter_conditions: 0,
                        filter_condition: ptr::null_mut(),
                        action: FWPM_ACTION0 {
                            action_type: FWP_ACTION_BLOCK,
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
                    let res = FwpmFilterAdd0(self.engine_handle, &block_v6, ptr::null(), &mut id);
                    if res != 0 {
                        failed_code = Some(res);
                    } else {
                        added_ids.push(id);
                    }
                }

                if let Some(code) = failed_code {
                    let _ = FwpmTransactionAbort0(self.engine_handle);
                    anyhow::bail!("Failed adding WFP LAN-only filters: 0x{:08X}", code);
                }

                let commit = FwpmTransactionCommit0(self.engine_handle);
                if commit != 0 {
                    anyhow::bail!("FwpmTransactionCommit0 failed: 0x{:08X}", commit);
                }

                self.block_filter_ids = added_ids;
            }
        }

        self.active_lan_block = true;
        Ok(())
    }

    /// Disable LAN-Only Data Blocker, restoring normal internet immediately.
    pub fn disable_lan_only_block(&mut self) -> Result<()> {
        #[cfg(windows)]
        {
            if !self.engine_handle.is_null() {
                unsafe {
                    for id in self.block_filter_ids.drain(..) {
                        let _ = FwpmFilterDeleteById0(self.engine_handle, id);
                    }
                    for (_, id) in self.allowed_app_filters.drain() {
                        let _ = FwpmFilterDeleteById0(self.engine_handle, id);
                    }
                }
            }
        }
        self.active_lan_block = false;
        Ok(())
    }

    /// Allow a single `.exe` to access the internet (for Smart Auth Peeks like steam.exe)
    /// while keeping all other apps 100% blocked.
    pub fn allow_app_internet(&mut self, exe_path: &str) -> Result<()> {
        #[cfg(windows)]
        {
            self.ensure_session()?;
            let key = exe_path.to_lowercase();
            if self.allowed_app_filters.contains_key(&key) {
                return Ok(());
            }

            let wide_path = to_wide(exe_path);
            let mut app_blob: *mut FWP_BYTE_BLOB = ptr::null_mut();
            let status = unsafe { FwpmGetAppIdFromFileName0(wide_path.as_ptr(), &mut app_blob) };
            if status != 0 || app_blob.is_null() {
                anyhow::bail!(
                    "FwpmGetAppIdFromFileName0 failed for '{}' (0x{:08X})",
                    exe_path,
                    status
                );
            }

            let mut name_w = to_wide(&format!("LanGuard App Internet Allow: {}", exe_path));
            let mut cond = FWPM_FILTER_CONDITION0 {
                field_key: FWPM_CONDITION_ALE_APP_ID,
                match_type: FWP_MATCH_EQUAL,
                condition_value: FWP_VALUE0 {
                    value_type: FWP_BYTE_BLOB_TYPE,
                    value: FWP_VALUE0_UNION {
                        byte_blob: app_blob,
                    },
                },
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
                layer_key: FWPM_LAYER_ALE_AUTH_CONNECT_V4,
                sub_layer_key: LANGUARD_SUBLAYER_GUID,
                weight: FWP_VALUE0 {
                    value_type: FWP_UINT8,
                    value: FWP_VALUE0_UNION { uint8: 12 },
                },
                num_filter_conditions: 1,
                filter_condition: &mut cond,
                action: FWPM_ACTION0 {
                    action_type: FWP_ACTION_PERMIT,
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
            let res = unsafe { FwpmFilterAdd0(self.engine_handle, &filter, ptr::null(), &mut id) };
            unsafe {
                let mut raw = app_blob as *mut c_void;
                FwpmFreeMemory0(&mut raw);
            }

            if res != 0 {
                anyhow::bail!("Failed to add app allow filter: 0x{:08X}", res);
            }
            self.allowed_app_filters.insert(key, id);
        }
        #[cfg(not(windows))]
        let _ = exe_path;
        Ok(())
    }

    /// Revoke a previously allowed `.exe`'s internet access.
    pub fn revoke_app_internet(&mut self, exe_path: &str) -> Result<()> {
        #[cfg(windows)]
        {
            let key = exe_path.to_lowercase();
            if let Some(id) = self.allowed_app_filters.remove(&key) {
                if !self.engine_handle.is_null() {
                    unsafe {
                        let _ = FwpmFilterDeleteById0(self.engine_handle, id);
                    }
                }
            }
        }
        #[cfg(not(windows))]
        let _ = exe_path;
        Ok(())
    }

    /// One-Click Ephemeral Game Firewall Unblocker:
    /// Adds dynamic inbound + outbound LAN permit rules for the chosen game `.exe`
    /// so Windows Firewall never blocks LAN hosting/joining, and leaves zero permanent rules.
    pub fn unblock_game_lan_ephemeral(&mut self, exe_path: &str) -> Result<()> {
        #[cfg(windows)]
        {
            self.ensure_session()?;
            let key = exe_path.to_lowercase();
            if self.unblocked_game_filters.contains_key(&key) {
                return Ok(());
            }

            let wide_path = to_wide(exe_path);
            let mut app_blob: *mut FWP_BYTE_BLOB = ptr::null_mut();
            let status = unsafe { FwpmGetAppIdFromFileName0(wide_path.as_ptr(), &mut app_blob) };
            if status != 0 || app_blob.is_null() {
                anyhow::bail!("Could not resolve App ID for '{}' (0x{:08X})", exe_path, status);
            }

            let mut ids = Vec::new();
            let layers = [
                (FWPM_LAYER_ALE_AUTH_RECV_ACCEPT_V4, "Inbound LAN"),
                (FWPM_LAYER_ALE_AUTH_CONNECT_V4, "Outbound LAN"),
            ];
            let private_ranges: [(u32, u32); 3] = [
                (0xC0A8_0000, 0xFFFF_0000),
                (0x0A00_0000, 0xFF00_0000),
                (0xAC10_0000, 0xFFF0_0000),
            ];

            for (layer, dir) in layers {
                for (addr, mask) in private_ranges {
                    let mut name_w = to_wide(&format!("LanGuard Game {} Allow", dir));
                    let mut addr_mask = FWP_V4_ADDR_AND_MASK { addr, mask };
                    let mut conds = [
                        FWPM_FILTER_CONDITION0 {
                            field_key: FWPM_CONDITION_ALE_APP_ID,
                            match_type: FWP_MATCH_EQUAL,
                            condition_value: FWP_VALUE0 {
                                value_type: FWP_BYTE_BLOB_TYPE,
                                value: FWP_VALUE0_UNION {
                                    byte_blob: app_blob,
                                },
                            },
                        },
                        FWPM_FILTER_CONDITION0 {
                            field_key: FWPM_CONDITION_IP_REMOTE_ADDRESS,
                            match_type: FWP_MATCH_EQUAL,
                            condition_value: FWP_VALUE0 {
                                value_type: FWP_V4_ADDR_MASK,
                                value: FWP_VALUE0_UNION {
                                    v4_addr_mask: &mut addr_mask,
                                },
                            },
                        },
                    ];

                    let filter = FWPM_FILTER0 {
                        filter_key: GUID::default(),
                        display_data: FWPM_DISPLAY_DATA0 {
                            name: name_w.as_mut_ptr(),
                            description: ptr::null_mut(),
                        },
                        flags: 0,
                        provider_key: ptr::null_mut(),
                        provider_data: FWP_BYTE_BLOB::default(),
                        layer_key: layer,
                        sub_layer_key: LANGUARD_SUBLAYER_GUID,
                        weight: FWP_VALUE0 {
                            value_type: FWP_UINT8,
                            value: FWP_VALUE0_UNION { uint8: 14 },
                        },
                        num_filter_conditions: 2,
                        filter_condition: conds.as_mut_ptr(),
                        action: FWPM_ACTION0 {
                            action_type: FWP_ACTION_PERMIT,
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
                    let res = unsafe {
                        FwpmFilterAdd0(self.engine_handle, &filter, ptr::null(), &mut id)
                    };
                    if res == 0 {
                        ids.push(id);
                    }
                }
            }

            unsafe {
                let mut raw = app_blob as *mut c_void;
                FwpmFreeMemory0(&mut raw);
            }

            self.unblocked_game_filters.insert(key, ids);
        }
        #[cfg(not(windows))]
        let _ = exe_path;
        Ok(())
    }

    /// Close the dynamic WFP session completely (destroys every filter instantly).
    pub fn shutdown(&mut self) {
        #[cfg(windows)]
        {
            if !self.engine_handle.is_null() {
                unsafe {
                    let _ = FwpmEngineClose0(self.engine_handle);
                }
                self.engine_handle = ptr::null_mut();
            }
            self.block_filter_ids.clear();
            self.allowed_app_filters.clear();
            self.unblocked_game_filters.clear();
        }
        self.active_lan_block = false;
    }
}

impl Drop for WfpEngine {
    fn drop(&mut self) {
        self.shutdown();
    }
}
