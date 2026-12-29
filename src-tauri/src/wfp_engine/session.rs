use crate::wfp_ffi::*;
use anyhow::Result;
use std::ptr;

const FWP_E_ALREADY_EXISTS: u32 = 0x8032_0009;

pub(super) fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Opens a dynamic WFP engine session and ensures the LanGuard sublayer exists.
/// Because `FWPM_SESSION_FLAG_DYNAMIC` is set, Windows destroys all filters and
/// the sublayer automatically when the handle closes or the process exits.
pub(super) fn open_dynamic_session() -> Result<HANDLE> {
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
    if sl_status != 0 && sl_status != FWP_E_ALREADY_EXISTS {
        unsafe {
            let _ = FwpmEngineClose0(handle);
        }
        anyhow::bail!("FwpmSubLayerAdd0 failed (error 0x{:08X})", sl_status);
    }

    Ok(handle)
}

pub(super) fn close_session(handle: HANDLE) {
    unsafe {
        let _ = FwpmEngineClose0(handle);
    }
}
