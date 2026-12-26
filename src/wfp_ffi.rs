#![cfg(windows)]
#![allow(non_camel_case_types, non_snake_case, dead_code)]

use std::ffi::c_void;

pub type HANDLE = *mut c_void;
pub type DWORD = u32;
pub type UINT8 = u8;
pub type UINT16 = u16;
pub type UINT32 = u32;
pub type UINT64 = u64;
pub type BOOL = i32;

pub const RPC_C_AUTHN_WINNT: UINT32 = 10;
pub const FWPM_SESSION_FLAG_DYNAMIC: UINT32 = 0x0000_0001;

// Exact FWP_DATA_TYPE enum values from Windows SDK fwptypes.h
pub const FWP_EMPTY: UINT32 = 0;
pub const FWP_UINT8: UINT32 = 1;
pub const FWP_BYTE_BLOB_TYPE: UINT32 = 12;
pub const FWP_V4_ADDR_MASK: UINT32 = 0x0000_0100;

pub const FWP_MATCH_EQUAL: UINT32 = 0;

// Exact FWP_ACTION_TYPE values (must include FWP_ACTION_FLAG_TERMINATING = 0x1000)
pub const FWP_ACTION_BLOCK: UINT32 = 0x0000_1001;
pub const FWP_ACTION_PERMIT: UINT32 = 0x0000_1002;

#[repr(C)]
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct GUID {
    pub data1: u32,
    pub data2: u16,
    pub data3: u16,
    pub data4: [u8; 8],
}

impl GUID {
    pub const fn from_u128_parts(d1: u32, d2: u16, d3: u16, d4: [u8; 8]) -> Self {
        Self {
            data1: d1,
            data2: d2,
            data3: d3,
            data4: d4,
        }
    }
}

// Well-known WFP Layer GUIDs (Windows SDK fwpmtypes.h)
pub const FWPM_LAYER_ALE_AUTH_CONNECT_V4: GUID = GUID::from_u128_parts(
    0xc38d57d1,
    0x05a7,
    0x4c33,
    [0x90, 0x4f, 0x7f, 0xbc, 0xee, 0xe6, 0x0e, 0x82],
);

pub const FWPM_LAYER_ALE_AUTH_CONNECT_V6: GUID = GUID::from_u128_parts(
    0x4a72393b,
    0x319f,
    0x44bc,
    [0x84, 0xc3, 0xba, 0x54, 0xdc, 0xb3, 0xb6, 0xb4],
);

pub const FWPM_LAYER_ALE_AUTH_RECV_ACCEPT_V4: GUID = GUID::from_u128_parts(
    0xe1cd9fe7,
    0xf4b5,
    0x4273,
    [0x96, 0xc0, 0x59, 0x2e, 0x48, 0x7b, 0x86, 0x50],
);

// Well-known WFP Condition GUIDs
pub const FWPM_CONDITION_IP_REMOTE_ADDRESS: GUID = GUID::from_u128_parts(
    0xb235ae9a,
    0x1d64,
    0x49b8,
    [0xa4, 0x4c, 0x5f, 0xf3, 0xd9, 0x09, 0x50, 0x45],
);

pub const FWPM_CONDITION_ALE_APP_ID: GUID = GUID::from_u128_parts(
    0xd78e1e87,
    0x8644,
    0x4ea5,
    [0x94, 0x37, 0xd8, 0x09, 0xec, 0xef, 0xc9, 0x71],
);

// Custom Sublayer GUID for LanGuard
pub const LANGUARD_SUBLAYER_GUID: GUID = GUID::from_u128_parts(
    0x7a4e91c2,
    0x58b4,
    0x4f91,
    [0x9a, 0x11, 0x44, 0x77, 0x88, 0x22, 0xaa, 0x01],
);

#[repr(C)]
#[derive(Copy, Clone)]
pub struct FWPM_DISPLAY_DATA0 {
    pub name: *mut u16,
    pub description: *mut u16,
}

impl Default for FWPM_DISPLAY_DATA0 {
    fn default() -> Self {
        Self {
            name: std::ptr::null_mut(),
            description: std::ptr::null_mut(),
        }
    }
}

#[repr(C)]
pub struct FWPM_SESSION0 {
    pub session_key: GUID,
    pub display_data: FWPM_DISPLAY_DATA0,
    pub flags: UINT32,
    pub txn_wait_timeout_in_m_sec: UINT32,
    pub process_id: DWORD,
    pub sid: *mut c_void,
    pub username: *mut u16,
    pub kernel_mode: BOOL,
}

impl Default for FWPM_SESSION0 {
    fn default() -> Self {
        Self {
            session_key: GUID::default(),
            display_data: FWPM_DISPLAY_DATA0::default(),
            flags: 0,
            txn_wait_timeout_in_m_sec: 0,
            process_id: 0,
            sid: std::ptr::null_mut(),
            username: std::ptr::null_mut(),
            kernel_mode: 0,
        }
    }
}

#[repr(C)]
#[derive(Copy, Clone)]
pub struct FWP_BYTE_BLOB {
    pub size: UINT32,
    pub data: *mut UINT8,
}

impl Default for FWP_BYTE_BLOB {
    fn default() -> Self {
        Self {
            size: 0,
            data: std::ptr::null_mut(),
        }
    }
}

#[repr(C)]
#[derive(Copy, Clone)]
pub struct FWP_V4_ADDR_AND_MASK {
    pub addr: UINT32,
    pub mask: UINT32,
}

#[repr(C)]
#[derive(Copy, Clone)]
pub union FWP_VALUE0_UNION {
    pub uint8: UINT8,
    pub uint16: UINT16,
    pub uint32: UINT32,
    pub uint64: *mut UINT64,
    pub byte_blob: *mut FWP_BYTE_BLOB,
    pub v4_addr_mask: *mut FWP_V4_ADDR_AND_MASK,
    pub raw_ptr: *mut c_void,
}

#[repr(C)]
#[derive(Copy, Clone)]
pub struct FWP_VALUE0 {
    pub value_type: UINT32,
    pub value: FWP_VALUE0_UNION,
}

impl Default for FWP_VALUE0 {
    fn default() -> Self {
        Self {
            value_type: FWP_EMPTY,
            value: FWP_VALUE0_UNION { uint8: 0 },
        }
    }
}

#[repr(C)]
#[derive(Copy, Clone)]
pub struct FWPM_FILTER_CONDITION0 {
    pub field_key: GUID,
    pub match_type: UINT32,
    pub condition_value: FWP_VALUE0,
}

#[repr(C)]
#[derive(Copy, Clone)]
pub union FWPM_ACTION0_UNION {
    pub filter_type: GUID,
    pub callout_key: GUID,
}

#[repr(C)]
#[derive(Copy, Clone)]
pub struct FWPM_ACTION0 {
    pub action_type: UINT32,
    pub action_key: FWPM_ACTION0_UNION,
}

#[repr(C)]
#[derive(Copy, Clone)]
pub union FWPM_FILTER0_CONTEXT {
    pub raw_context: UINT64,
    pub provider_context_key: GUID,
}

#[repr(C)]
pub struct FWPM_FILTER0 {
    pub filter_key: GUID,
    pub display_data: FWPM_DISPLAY_DATA0,
    pub flags: UINT32,
    pub provider_key: *mut GUID,
    pub provider_data: FWP_BYTE_BLOB,
    pub layer_key: GUID,
    pub sub_layer_key: GUID,
    pub weight: FWP_VALUE0,
    pub num_filter_conditions: UINT32,
    pub filter_condition: *mut FWPM_FILTER_CONDITION0,
    pub action: FWPM_ACTION0,
    pub context: FWPM_FILTER0_CONTEXT,
    pub reserved: *mut GUID,
    pub filter_id: UINT64,
    pub effective_weight: FWP_VALUE0,
}

#[repr(C)]
pub struct FWPM_SUBLAYER0 {
    pub sub_layer_key: GUID,
    pub display_data: FWPM_DISPLAY_DATA0,
    pub flags: UINT32,
    pub provider_key: *mut GUID,
    pub provider_data: FWP_BYTE_BLOB,
    pub weight: UINT16,
}

#[link(name = "fwpuclnt")]
extern "system" {
    pub fn FwpmEngineOpen0(
        server_name: *const u16,
        authn_service: UINT32,
        auth_identity: *const c_void,
        session: *const FWPM_SESSION0,
        engine_handle: *mut HANDLE,
    ) -> DWORD;

    pub fn FwpmEngineClose0(engine_handle: HANDLE) -> DWORD;

    pub fn FwpmTransactionBegin0(engine_handle: HANDLE, flags: UINT32) -> DWORD;
    pub fn FwpmTransactionCommit0(engine_handle: HANDLE) -> DWORD;
    pub fn FwpmTransactionAbort0(engine_handle: HANDLE) -> DWORD;

    pub fn FwpmSubLayerAdd0(
        engine_handle: HANDLE,
        sub_layer: *const FWPM_SUBLAYER0,
        sd: *const c_void,
    ) -> DWORD;

    pub fn FwpmFilterAdd0(
        engine_handle: HANDLE,
        filter: *const FWPM_FILTER0,
        sd: *const c_void,
        id: *mut UINT64,
    ) -> DWORD;

    pub fn FwpmFilterDeleteById0(engine_handle: HANDLE, id: UINT64) -> DWORD;

    pub fn FwpmGetAppIdFromFileName0(
        file_name: *const u16,
        app_id: *mut *mut FWP_BYTE_BLOB,
    ) -> DWORD;

    pub fn FwpmFreeMemory0(p: *mut *mut c_void);
}
