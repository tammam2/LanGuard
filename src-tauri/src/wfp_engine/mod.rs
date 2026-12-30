use anyhow::Result;

#[cfg(windows)]
mod filters;
#[cfg(windows)]
mod net_events;
#[cfg(windows)]
mod session;

#[cfg(windows)]
use crate::wfp_ffi::HANDLE;
#[cfg(windows)]
use std::collections::HashMap;
#[cfg(windows)]
use std::ptr;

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
    allowed_app_filters: HashMap<String, Vec<u64>>,
    #[cfg(windows)]
    unblocked_game_filters: HashMap<String, Vec<u64>>,
    #[cfg(windows)]
    net_event_sub: Option<net_events::NetEventSubscription>,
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
            #[cfg(windows)]
            net_event_sub: None,
        }
    }

    pub fn is_blocking(&self) -> bool {
        self.active_lan_block
    }

    #[cfg(windows)]
    fn ensure_session(&mut self) -> Result<()> {
        if self.engine_handle.is_null() {
            self.engine_handle = session::open_dynamic_session()?;
        }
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
            self.block_filter_ids = filters::install_lan_only_filters(self.engine_handle)?;
        }

        self.active_lan_block = true;
        Ok(())
    }

    /// Disable LAN-Only Data Blocker, restoring normal internet immediately.
    pub fn disable_lan_only_block(&mut self) -> Result<()> {
        #[cfg(windows)]
        {
            self.unsubscribe_drop_events();
            if !self.engine_handle.is_null() {
                filters::delete_filters(self.engine_handle, self.block_filter_ids.drain(..));
                filters::delete_filters(
                    self.engine_handle,
                    self.allowed_app_filters.drain().flat_map(|(_, ids)| ids),
                );
            }
        }
        self.active_lan_block = false;
        Ok(())
    }

    /// Subscribe to real WFP classify-drop events (`FwpmNetEventSubscribe0`).
    /// Returns `Ok(true)` when subscribed, `Ok(false)` on non-Windows, or `Err` on failure.
    pub fn subscribe_drop_events(
        &mut self,
        tx: tokio::sync::mpsc::UnboundedSender<String>,
    ) -> Result<bool> {
        #[cfg(windows)]
        {
            if self.net_event_sub.is_some() {
                return Ok(true);
            }
            self.ensure_session()?;
            let sub = net_events::NetEventSubscription::start(self.engine_handle, tx)?;
            self.net_event_sub = Some(sub);
            return Ok(true);
        }
        #[cfg(not(windows))]
        {
            let _ = tx;
            Ok(false)
        }
    }

    /// Unsubscribe from real WFP classify-drop events if currently active.
    pub fn unsubscribe_drop_events(&mut self) {
        #[cfg(windows)]
        {
            if let Some(mut sub) = self.net_event_sub.take() {
                sub.stop();
            }
        }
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

            let ids = filters::add_app_internet_allow(self.engine_handle, exe_path)?;
            self.allowed_app_filters.insert(key, ids);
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
            if let Some(ids) = self.allowed_app_filters.remove(&key) {
                if !self.engine_handle.is_null() {
                    filters::delete_filters(self.engine_handle, ids);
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

            let ids = filters::add_game_lan_filters(self.engine_handle, exe_path)?;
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
            self.unsubscribe_drop_events();
            if !self.engine_handle.is_null() {
                session::close_session(self.engine_handle);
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
