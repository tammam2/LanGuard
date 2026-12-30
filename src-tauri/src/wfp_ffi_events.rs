#![cfg(windows)]
#![allow(non_camel_case_types, non_snake_case, dead_code)]

use crate::wfp_ffi::{DWORD, FWPM_FILTER_CONDITION0, FWP_BYTE_BLOB, GUID, HANDLE, UINT16, UINT32, UINT8};
use std::ffi::c_void;

pub const FWPM_NET_EVENT_TYPE_CLASSIFY_DROP: UINT32 = 1;

#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct FILETIME {
    pub dwLowDateTime: DWORD,
    pub dwHighDateTime: DWORD,
}

#[repr(C)]
#[derive(Copy, Clone)]
pub struct FWPM_NET_EVENT_HEADER1 {
    pub timeStamp: FILETIME,
    pub flags: UINT32,
    pub ipVersion: UINT32,
    pub ipProtocol: UINT8,
    pub localAddr: [u8; 16],
    pub remoteAddr: [u8; 16],
    pub localPort: UINT16,
    pub remotePort: UINT16,
    pub scopeId: UINT32,
    pub appId: FWP_BYTE_BLOB,
    pub userId: *mut c_void,
    pub addressFamily: UINT32,
    pub packageSid: *mut c_void,
}

#[repr(C)]
pub struct FWPM_NET_EVENT1 {
    pub header: FWPM_NET_EVENT_HEADER1,
    pub event_type: UINT32,
    pub event_data: *mut c_void,
}

#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct FWPM_NET_EVENT_ENUM_TEMPLATE0 {
    pub startTime: FILETIME,
    pub endTime: FILETIME,
    pub numFilterConditions: UINT32,
    pub filterCondition: *mut FWPM_FILTER_CONDITION0,
}

#[repr(C)]
#[derive(Copy, Clone)]
pub struct FWPM_NET_EVENT_SUBSCRIPTION0 {
    pub enumTemplate: *mut FWPM_NET_EVENT_ENUM_TEMPLATE0,
    pub flags: UINT32,
    pub sessionKey: GUID,
}

pub type FWPM_NET_EVENT_CALLBACK0 =
    Option<unsafe extern "system" fn(context: *mut c_void, event: *const FWPM_NET_EVENT1)>;

#[link(name = "fwpuclnt")]
extern "system" {
    pub fn FwpmNetEventSubscribe0(
        engine_handle: HANDLE,
        subscription: *const FWPM_NET_EVENT_SUBSCRIPTION0,
        callback: FWPM_NET_EVENT_CALLBACK0,
        context: *mut c_void,
        events_handle: *mut HANDLE,
    ) -> DWORD;

    pub fn FwpmNetEventUnsubscribe0(engine_handle: HANDLE, events_handle: HANDLE) -> DWORD;
}

#[link(name = "kernel32")]
extern "system" {
    pub fn QueryDosDeviceW(
        lpDeviceName: *const u16,
        lpTargetPath: *mut u16,
        ucchMax: DWORD,
    ) -> DWORD;
}
