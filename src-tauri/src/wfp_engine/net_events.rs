use crate::wfp_ffi::{GUID, HANDLE};
use crate::wfp_ffi_events::*;
use anyhow::Result;
use std::ffi::c_void;
use std::ptr;
use tokio::sync::mpsc::UnboundedSender;

/// RAII wrapper for an active `FwpmNetEventSubscribe0` subscription.
pub(super) struct NetEventSubscription {
    engine_handle: HANDLE,
    events_handle: HANDLE,
    ctx_ptr: *mut UnboundedSender<String>,
}

// SAFETY: Access is serialized through `Mutex<WfpEngine>` in AppState;
// `ctx_ptr` is only read inside the WFP callback while subscribed, and
// freed strictly after `FwpmNetEventUnsubscribe0` returns.
unsafe impl Send for NetEventSubscription {}

impl NetEventSubscription {
    pub(super) fn start(engine_handle: HANDLE, tx: UnboundedSender<String>) -> Result<Self> {
        let mut template = FWPM_NET_EVENT_ENUM_TEMPLATE0::default();
        let subscription = FWPM_NET_EVENT_SUBSCRIPTION0 {
            enumTemplate: &mut template,
            flags: 0,
            sessionKey: GUID::default(),
        };

        let ctx_ptr = Box::into_raw(Box::new(tx));
        let mut events_handle: HANDLE = ptr::null_mut();
        let status = unsafe {
            FwpmNetEventSubscribe0(
                engine_handle,
                &subscription,
                Some(net_event_callback),
                ctx_ptr as *mut c_void,
                &mut events_handle,
            )
        };
        if status != 0 || events_handle.is_null() {
            unsafe {
                drop(Box::from_raw(ctx_ptr));
            }
            anyhow::bail!("FwpmNetEventSubscribe0 failed (error 0x{:08X})", status);
        }

        Ok(Self {
            engine_handle,
            events_handle,
            ctx_ptr,
        })
    }

    pub(super) fn stop(&mut self) {
        if !self.events_handle.is_null() {
            unsafe {
                let _ = FwpmNetEventUnsubscribe0(self.engine_handle, self.events_handle);
            }
            self.events_handle = ptr::null_mut();
        }
        if !self.ctx_ptr.is_null() {
            unsafe {
                drop(Box::from_raw(self.ctx_ptr));
            }
            self.ctx_ptr = ptr::null_mut();
        }
    }
}

impl Drop for NetEventSubscription {
    fn drop(&mut self) {
        self.stop();
    }
}

unsafe extern "system" fn net_event_callback(context: *mut c_void, event: *const FWPM_NET_EVENT1) {
    if context.is_null() || event.is_null() {
        return;
    }
    let ev = &*event;
    if ev.event_type != FWPM_NET_EVENT_TYPE_CLASSIFY_DROP {
        return;
    }
    let app_id = ev.header.appId;
    if app_id.data.is_null() || app_id.size < 4 {
        return;
    }
    let u16_len = (app_id.size as usize) / 2;
    let slice = std::slice::from_raw_parts(app_id.data as *const u16, u16_len);
    let end = slice.iter().position(|&c| c == 0).unwrap_or(slice.len());
    if end == 0 {
        return;
    }
    let raw_nt_path = String::from_utf16_lossy(&slice[..end]);
    let tx = &*(context as *const UnboundedSender<String>);
    let _ = tx.send(nt_path_to_win32(&raw_nt_path));
}

/// Best-effort conversion of NT device path (e.g. `\device\harddiskvolume3\...`)
/// to a Win32 drive path (`C:\...`) via `QueryDosDeviceW`.
fn nt_path_to_win32(nt_path: &str) -> String {
    let lower = nt_path.to_lowercase();
    if !lower.starts_with("\\device\\") {
        return nt_path.to_string();
    }
    let mut buf = [0u16; 512];
    for letter in b'A'..=b'Z' {
        let drive_name: [u16; 3] = [letter as u16, b':' as u16, 0];
        let written = unsafe {
            QueryDosDeviceW(drive_name.as_ptr(), buf.as_mut_ptr(), buf.len() as u32)
        };
        if written == 0 {
            continue;
        }
        let end = buf[..written as usize]
            .iter()
            .position(|&c| c == 0)
            .unwrap_or(written as usize);
        let prefix = String::from_utf16_lossy(&buf[..end]).to_lowercase();
        if !prefix.is_empty() && lower.starts_with(&prefix) {
            let rest = &nt_path[prefix.len()..];
            return format!("{}:{}", letter as char, rest);
        }
    }
    nt_path.to_string()
}
