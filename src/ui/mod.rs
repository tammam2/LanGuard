pub mod notify_popup;
pub mod qr;
pub mod theme;

use crate::actions;
use crate::lan_discovery;
use crate::lan_fixer;
use crate::models::{
    AppSettings, AppSnapshot, FileTransferProgress, GameProfile, LanHealthReport, UiEvent,
};
use crate::state::AppState;
use crate::ui::notify_popup::NotifyPopupView;
use crate::win_drop;
use gpui::{
    div, point, prelude::*, px, size, Bounds, ClipboardItem, Context, ExternalPaths, FocusHandle, FontWeight,
    KeyDownEvent, SharedString, Window, WindowBackgroundAppearance, WindowBounds,
    WindowKind, WindowOptions,
};
use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Eq)]
enum NavTab {
    Lobby,
    SmartAuth,
    LanFixer,
    FileDrop,
    Settings,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum TransferFilter {
    All,
    Recv,
    Sent,
    Texts,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ActiveInput {
    None,
    HotspotSsid,
    HotspotPass,
    QuickText,
    DeviceName,
    NewProfileName,
}

pub struct LanGuardView {
    state: AppState,
    focus_handle: FocusHandle,
    tab: NavTab,
    snap: AppSnapshot,
    health: Option<LanHealthReport>,
    profiles: Vec<GameProfile>,
    transfers: Vec<FileTransferProgress>,

    // UI state
    active_input: ActiveInput,
    hotspot_mode: String, // "windows_hotspot" | "offline_direct"
    hotspot_band: String, // "auto" | "2.4ghz" | "5ghz"
    hotspot_ssid: String,
    hotspot_pass: String,
    hotspot_busy: bool,

    selected_peer_ip: Option<String>,
    queued_paths: Vec<String>,
    quick_text: String,
    transfer_filter: TransferFilter,
    expanded_batches: HashSet<String>,

    device_name_draft: String,
    new_profile_name: String,

    toast: Option<(String, bool, Instant)>,
    popup_open: bool,
}

impl LanGuardView {
    pub fn new(state: AppState, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus_handle = cx.focus_handle();
        window.focus(&focus_handle, cx);

        let (snap, profiles, transfers) = state.rt.block_on(async {
            let s = state.snapshot().await;
            let inner = state.inner.read().await;
            (s, inner.profiles.clone(), inner.transfers.clone())
        });

        let device_name_draft = snap.settings.device_name.clone();
        let selected_peer_ip = snap.peers.first().map(|p| p.ip.clone());

        // Trigger initial health check
        let st_hc = state.clone();
        cx.spawn_in(window, async move |this, cx| {
            let st_bg = st_hc.clone();
            let report = st_bg
                .rt.clone()
                .spawn(async move { lan_fixer::run_health_check(&st_bg).await })
                .await
                .ok();
            let _ = this.update_in(cx, |this, _, cx| {
                if let Some(r) = report {
                    this.health = Some(r);
                    cx.notify();
                }
            });
        })
        .detach();

        // Event-driven UI listener + gentle 1.5s sync (skips redraw when idle & unfocused!)
        let mut ui_rx = state.ui_tx.subscribe();
        let st_ev = state.clone();
        cx.spawn_in(window, async move |this, cx| {
            let mut last_tick = Instant::now();
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(250))
                    .await;

                let mut events = Vec::new();
                while let Ok(ev) = ui_rx.try_recv() {
                    events.push(ev);
                }

                let periodic_due = last_tick.elapsed() >= Duration::from_millis(1500);
                if events.is_empty() && !periodic_due {
                    continue;
                }
                if periodic_due {
                    last_tick = Instant::now();
                }

                let st_read = st_ev.clone();
                let (s, p, t) = st_read
                    .rt.clone()
                    .spawn(async move {
                        let s = st_read.snapshot().await;
                        let inner = st_read.inner.read().await;
                        (s, inner.profiles.clone(), inner.transfers.clone())
                    })
                    .await
                    .unwrap_or_else(|_| {
                        let s = st_ev.rt.block_on(st_ev.snapshot());
                        (s, Vec::new(), Vec::new())
                    });

                let res = this.update_in(cx, |this, window, cx| {
                    let is_active = window.is_window_active();
                    this.snap = s;
                    this.profiles = p;
                    this.transfers = t;

                    if this.selected_peer_ip.is_none() {
                        this.selected_peer_ip = this.snap.peers.first().map(|p| p.ip.clone());
                    }

                    // Auto-expire toast after 5s
                    if let Some((_, _, at)) = &this.toast {
                        if at.elapsed() >= Duration::from_secs(5) {
                            this.toast = None;
                        }
                    }

                    let mut need_notify = !events.is_empty() || is_active;
                    for ev in events {
                        match ev {
                            UiEvent::Toast { message, is_error } => {
                                this.toast = Some((message, is_error, Instant::now()));
                                need_notify = true;
                            }
                            UiEvent::IncomingTransfer(pending) => {
                                this.toast = Some((
                                    format!(
                                        "Incoming drop from {}: {}",
                                        pending.sender_name, pending.filename
                                    ),
                                    false,
                                    Instant::now(),
                                ));
                                if !is_active && !this.popup_open {
                                    this.open_incoming_popup(cx);
                                }
                                need_notify = true;
                            }
                            UiEvent::PendingCleared => {
                                this.popup_open = false;
                                need_notify = true;
                            }
                            UiEvent::SmartAuthDetected(ev) => {
                                this.toast = Some((
                                    format!(
                                        "{} blocked — use Smart Auth Peek if login is needed.",
                                        ev.launcher_label.unwrap_or(ev.app_name)
                                    ),
                                    false,
                                    Instant::now(),
                                ));
                                need_notify = true;
                            }
                            UiEvent::StateChanged => {
                                need_notify = true;
                            }
                        }
                    }

                    if need_notify {
                        cx.notify();
                    }
                });

                if res.is_err() {
                    break;
                }
            }
        })
        .detach();

        Self {
            state,
            focus_handle,
            tab: NavTab::LanFixer,
            snap,
            health: None,
            profiles,
            transfers,
            active_input: ActiveInput::None,
            hotspot_mode: "windows_hotspot".to_string(),
            hotspot_band: "auto".to_string(),
            hotspot_ssid: "LanGuard-Direct".to_string(),
            hotspot_pass: "LanGuard1234".to_string(),
            hotspot_busy: false,
            selected_peer_ip,
            queued_paths: Vec::new(),
            quick_text: String::new(),
            transfer_filter: TransferFilter::All,
            expanded_batches: HashSet::new(),
            device_name_draft,
            new_profile_name: String::new(),
            toast: None,
            popup_open: false,
        }
    }

    fn show_toast(&mut self, msg: impl Into<String>, is_error: bool, cx: &mut Context<Self>) {
        self.toast = Some((msg.into(), is_error, Instant::now()));
        cx.notify();
    }

    fn open_incoming_popup(&mut self, cx: &mut Context<Self>) {
        self.popup_open = true;
        let st = self.state.clone();
        let popup_size = size(px(390.0), px(185.0));
        let (display_id, bounds) = if let Some(screen) = cx.displays().into_iter().next() {
            let b = Bounds {
                origin: screen.bounds().bottom_right()
                    - point(popup_size.width + px(20.0), popup_size.height + px(64.0)),
                size: popup_size,
            };
            (Some(screen.id()), b)
        } else {
            (None, Bounds::centered(None, popup_size, cx))
        };

        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                display_id,
                titlebar: None,
                window_background: WindowBackgroundAppearance::Opaque,
                focus: false,
                show: true,
                kind: WindowKind::PopUp,
                is_movable: false,
                ..Default::default()
            },
            move |window, cx| cx.new(|cx| NotifyPopupView::new(st, window, cx)),
        )
        .detach_and_log_err(cx);
    }

    fn active_input_mut(&mut self) -> Option<&mut String> {
        match self.active_input {
            ActiveInput::None => None,
            ActiveInput::HotspotSsid => Some(&mut self.hotspot_ssid),
            ActiveInput::HotspotPass => Some(&mut self.hotspot_pass),
            ActiveInput::QuickText => Some(&mut self.quick_text),
            ActiveInput::DeviceName => Some(&mut self.device_name_draft),
            ActiveInput::NewProfileName => Some(&mut self.new_profile_name),
        }
    }

    fn add_to_queue(&mut self, paths: Vec<String>, switch_tab: bool, cx: &mut Context<Self>) {
        let mut added = 0usize;
        for p in paths {
            if !p.trim().is_empty() && !self.queued_paths.iter().any(|x| x.eq_ignore_ascii_case(&p)) {
                self.queued_paths.push(p);
                added += 1;
            }
        }
        if switch_tab && added > 0 {
            self.tab = NavTab::FileDrop;
        }
        if added > 0 {
            self.show_toast(
                format!(
                    "Added {} item(s) to Send Queue ({} staged total).",
                    added,
                    self.queued_paths.len()
                ),
                false,
                cx,
            );
        }
        cx.notify();
    }

    fn paste_files_from_clipboard(&mut self, cx: &mut Context<Self>) {
        let paths = win_drop::read_clipboard_files();
        if paths.is_empty() {
            self.show_toast(
                "No files or folders in clipboard. Copy files in Explorer (Ctrl+C) first.",
                true,
                cx,
            );
            return;
        }
        self.add_to_queue(paths, true, cx);
    }

    fn handle_key_down(&mut self, event: &KeyDownEvent, _window: &mut Window, cx: &mut Context<Self>) {
        let key = event.keystroke.key.as_str();
        let ctrl = event.keystroke.modifiers.control || event.keystroke.modifiers.platform;

        if ctrl && key.eq_ignore_ascii_case("v") {
            if self.active_input == ActiveInput::None {
                self.paste_files_from_clipboard(cx);
                return;
            }
            if let Some(clip) = cx.read_from_clipboard().and_then(|c| c.text()) {
                if let Some(buf) = self.active_input_mut() {
                    buf.push_str(&clip);
                    cx.notify();
                }
            }
            return;
        }

        if self.active_input == ActiveInput::None {
            return;
        }

        match key {
            "escape" | "enter" => {
                self.active_input = ActiveInput::None;
                cx.notify();
            }
            "backspace" => {
                if let Some(buf) = self.active_input_mut() {
                    buf.pop();
                    cx.notify();
                }
            }
            _ => {
                if !ctrl {
                    if let Some(ch) = &event.keystroke.key_char {
                        if !ch.chars().any(|c| c.is_control()) {
                            if let Some(buf) = self.active_input_mut() {
                                buf.push_str(ch);
                                cx.notify();
                            }
                        }
                    }
                }
            }
        }
    }

    fn render_input_box(
        &self,
        id: &'static str,
        field: ActiveInput,
        value: &str,
        placeholder: &str,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let focused = self.active_input == field;
        let display = if value.is_empty() {
            placeholder.to_string()
        } else if focused {
            format!("{}|", value)
        } else {
            value.to_string()
        };
        let text_col = if value.is_empty() {
            theme::text_faint()
        } else {
            theme::text_primary()
        };

        div()
            .id(id)
            .w_full()
            .px_3()
            .py_2()
            .rounded_lg()
            .bg(theme::bg_input())
            .border_1()
            .border_color(if focused {
                theme::emerald()
            } else {
                theme::border_subtle()
            })
            .text_sm()
            .text_color(text_col)
            .cursor_text()
            .on_click(cx.listener(move |this, _, window, cx| {
                this.active_input = field;
                window.focus(&this.focus_handle, cx);
                cx.notify();
            }))
            .child(display)
    }

    fn render_header(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let blocking = self.snap.data_blocker_active;
        let cur_adapter = self
            .snap
            .selected_adapter_index
            .and_then(|idx| self.snap.adapters.iter().find(|a| a.interface_index == idx))
            .or_else(|| self.snap.adapters.first());
        let adapter_label = cur_adapter
            .map(|a| format!("{} ({})", a.name, a.ip))
            .unwrap_or_else(|| format!("Adapter ({})", self.snap.local_ip));

        div()
            .w_full()
            .px_4()
            .py_3()
            .bg(theme::bg_sidebar())
            .border_b_1()
            .border_color(theme::border_subtle())
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_3()
                    .child(
                        div()
                            .w(px(34.0))
                            .h(px(34.0))
                            .rounded_lg()
                            .bg(theme::emerald_bg())
                            .border_1()
                            .border_color(theme::emerald())
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_sm()
                            .font_weight(FontWeight::BOLD)
                            .text_color(theme::emerald_bright())
                            .child("LG"),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(theme::text_primary())
                                    .child("LanGuard"),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(theme::text_faint())
                                    .child(self.snap.username.clone()),
                            ),
                    )
                    .child(
                        div()
                            .px_2()
                            .py(px(3.0))
                            .rounded_md()
                            .bg(theme::emerald_bg())
                            .border_1()
                            .border_color(theme::border_subtle())
                            .text_xs()
                            .text_color(theme::emerald_bright())
                            .child(self.snap.local_ip.clone()),
                    )
                    .child(
                        div()
                            .id("adapter-cycle-btn")
                            .px_3()
                            .py(px(5.0))
                            .rounded_lg()
                            .bg(theme::bg_card())
                            .border_1()
                            .border_color(theme::border_subtle())
                            .text_xs()
                            .text_color(theme::text_primary())
                            .cursor_pointer()
                            .on_click(cx.listener(|this, _, _, cx| {
                                if this.snap.adapters.len() <= 1 {
                                    return;
                                }
                                let cur = this.snap.selected_adapter_index;
                                let cur_pos = this
                                    .snap
                                    .adapters
                                    .iter()
                                    .position(|a| Some(a.interface_index) == cur)
                                    .unwrap_or(0);
                                let next = &this.snap.adapters[(cur_pos + 1) % this.snap.adapters.len()];
                                let idx = next.interface_index;
                                let name = next.name.clone();
                                let st = this.state.clone();
                                st.rt.clone().spawn(async move {
                                    let _ = actions::select_adapter(&st, idx).await;
                                });
                                this.show_toast(format!("Switched adapter to {}", name), false, cx);
                            }))
                            .child(format!("{}  ▾", adapter_label)),
                    ),
            )
            .child(
                div()
                    .id("block-internet-btn")
                    .px_4()
                    .py_2()
                    .rounded_lg()
                    .bg(if blocking {
                        theme::rose_bg()
                    } else {
                        theme::amber_bg()
                    })
                    .border_1()
                    .border_color(if blocking {
                        theme::rose()
                    } else {
                        theme::amber()
                    })
                    .text_xs()
                    .font_weight(FontWeight::BOLD)
                    .text_color(if blocking {
                        theme::rose()
                    } else {
                        theme::amber()
                    })
                    .cursor_pointer()
                    .on_click(cx.listener(|this, _, _, cx| {
                        let target = !this.snap.data_blocker_active;
                        let st = this.state.clone();
                        st.rt.clone().spawn(async move {
                            match actions::set_local_data_block(&st, target).await {
                                Ok(()) => st.emit_ui(UiEvent::Toast {
                                    message: if target {
                                        "Internet Data BLOCKED — LAN traffic stays 100% open."
                                            .to_string()
                                    } else {
                                        "Full Internet Restored.".to_string()
                                    },
                                    is_error: false,
                                }),
                                Err(e) => st.emit_ui(UiEvent::Toast {
                                    message: format!("WFP error: {}", e),
                                    is_error: true,
                                }),
                            }
                        });
                        cx.notify();
                    }))
                    .child(if blocking {
                        "Internet BLOCKED (Click to Restore)"
                    } else {
                        "Block Internet Data"
                    }),
            )
    }

    fn render_sidebar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let nav_items: [(NavTab, &'static str, &'static str, usize); 5] = [
            (NavTab::Lobby, "nav-lobby", "Lobby & Peers", self.snap.peers.len()),
            (
                NavTab::SmartAuth,
                "nav-auth",
                "Smart Auth & Games",
                self.snap.blocked_apps.len(),
            ),
            (
                NavTab::LanFixer,
                "nav-fixer",
                "LAN Fixer & Hotspot",
                self.health.as_ref().map(|h| h.warnings.len()).unwrap_or(0),
            ),
            (
                NavTab::FileDrop,
                "nav-drop",
                "File & Game Drop",
                self.snap.pending_incoming.len()
                    + self
                        .transfers
                        .iter()
                        .filter(|t| t.status == "sending" || t.status == "receiving")
                        .count(),
            ),
            (NavTab::Settings, "nav-settings", "Settings", 0),
        ];

        let mut nav_col = div().flex().flex_col().gap_1();
        for (tab, id, label, badge) in nav_items {
            let active = self.tab == tab;
            nav_col = nav_col.child(
                div()
                    .id(id)
                    .px_3()
                    .py_2()
                    .rounded_lg()
                    .bg(if active {
                        theme::emerald_bg()
                    } else {
                        theme::bg_sidebar()
                    })
                    .border_1()
                    .border_color(if active {
                        theme::emerald()
                    } else {
                        theme::bg_sidebar()
                    })
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.tab = tab;
                        this.active_input = ActiveInput::None;
                        cx.notify();
                    }))
                    .child(
                        div()
                            .text_xs()
                            .font_weight(if active {
                                FontWeight::SEMIBOLD
                            } else {
                                FontWeight::MEDIUM
                            })
                            .text_color(if active {
                                theme::emerald_bright()
                            } else {
                                theme::text_muted()
                            })
                            .child(label),
                    )
                    .when(badge > 0, |el| {
                        el.child(
                            div()
                                .px_2()
                                .py(px(1.0))
                                .rounded_full()
                                .bg(theme::bg_elevated())
                                .text_xs()
                                .text_color(theme::text_primary())
                                .child(badge.to_string()),
                        )
                    }),
            );
        }

        div()
            .w(px(220.0))
            .h_full()
            .bg(theme::bg_sidebar())
            .border_r_1()
            .border_color(theme::border_subtle())
            .p_3()
            .flex()
            .flex_col()
            .justify_between()
            .child(nav_col)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(
                        div()
                            .id("quick-fix-lan")
                            .w_full()
                            .py_2()
                            .rounded_lg()
                            .bg(theme::emerald_bg())
                            .border_1()
                            .border_color(theme::emerald())
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme::emerald_bright())
                            .flex()
                            .justify_center()
                            .cursor_pointer()
                            .on_click(cx.listener(|this, _, window, cx| {
                                let st = this.state.clone();
                                cx.spawn_in(window, async move |this, cx| {
                                    let st_bg = st.clone();
                                    let res = st_bg
                                        .rt.clone()
                                        .spawn(async move { lan_fixer::fix_all_lan_issues(&st_bg).await })
                                        .await;
                                    let _ = this.update_in(cx, |this, _, cx| match res {
                                        Ok(Ok(report)) => {
                                            this.health = Some(report);
                                            this.show_toast(
                                                "LAN optimized: Private profile, Metric 1, Ping + Drop ports open!",
                                                false,
                                                cx,
                                            );
                                        }
                                        Ok(Err(e)) => this.show_toast(format!("LAN Fixer error: {}", e), true, cx),
                                        Err(e) => this.show_toast(format!("Task error: {}", e), true, cx),
                                    });
                                })
                                .detach();
                            }))
                            .child("Quick Fix LAN & Ping"),
                    )
                    .child(
                        div()
                            .id("quick-restore-net")
                            .w_full()
                            .py_2()
                            .rounded_lg()
                            .bg(theme::bg_card())
                            .border_1()
                            .border_color(theme::border_subtle())
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme::text_primary())
                            .flex()
                            .justify_center()
                            .cursor_pointer()
                            .on_click(cx.listener(|this, _, _, cx| {
                                let st = this.state.clone();
                                st.rt.clone().spawn(async move {
                                    let _ = actions::emergency_restore_internet(&st).await;
                                    st.emit_ui(UiEvent::Toast {
                                        message: "Full Internet & original network settings restored.".to_string(),
                                        is_error: false,
                                    });
                                });
                                cx.notify();
                            }))
                            .child("Restore Internet"),
                    ),
            )
    }

    fn render_pending_banner(&self, cx: &mut Context<Self>) -> impl IntoElement {
        if self.snap.pending_incoming.is_empty() {
            return div();
        }
        let mut cards = Vec::new();
        for p in &self.snap.pending_incoming {
            let id_a = p.transfer_id.clone();
            let id_t = p.transfer_id.clone();
            let id_r = p.transfer_id.clone();
            cards.push(
                div()
                    .w_full()
                    .p_3()
                    .rounded_xl()
                    .bg(theme::emerald_bg())
                    .border_1()
                    .border_color(theme::emerald())
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .gap_3()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(theme::emerald_bright())
                                    .child(format!(
                                        "Incoming Drop from {} ({})",
                                        p.sender_name, p.sender_ip
                                    )),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(theme::text_primary())
                                    .child(format!(
                                        "{} • {} ({} file{})",
                                        p.filename,
                                        theme::format_bytes(p.total_bytes),
                                        p.file_count,
                                        if p.file_count == 1 { "" } else { "s" }
                                    )),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .gap_2()
                            .child(
                                div()
                                    .id(SharedString::from(format!("allow-{}", p.transfer_id)))
                                    .px_3()
                                    .py(px(6.0))
                                    .rounded_lg()
                                    .bg(theme::emerald())
                                    .text_xs()
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(theme::bg_app())
                                    .cursor_pointer()
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        let st = this.state.clone();
                                        let id = id_a.clone();
                                        st.rt.clone().spawn(async move {
                                            actions::respond_incoming_transfer(&st, id, true, false).await;
                                        });
                                        cx.notify();
                                    }))
                                    .child("Allow"),
                            )
                            .child(
                                div()
                                    .id(SharedString::from(format!("trust-{}", p.transfer_id)))
                                    .px_3()
                                    .py(px(6.0))
                                    .rounded_lg()
                                    .bg(theme::cyan_bg())
                                    .border_1()
                                    .border_color(theme::cyan())
                                    .text_xs()
                                    .text_color(theme::text_primary())
                                    .cursor_pointer()
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        let st = this.state.clone();
                                        let id = id_t.clone();
                                        st.rt.clone().spawn(async move {
                                            actions::respond_incoming_transfer(&st, id, true, true).await;
                                        });
                                        cx.notify();
                                    }))
                                    .child("Allow 5m"),
                            )
                            .child(
                                div()
                                    .id(SharedString::from(format!("reject-{}", p.transfer_id)))
                                    .px_3()
                                    .py(px(6.0))
                                    .rounded_lg()
                                    .bg(theme::rose_bg())
                                    .border_1()
                                    .border_color(theme::rose())
                                    .text_xs()
                                    .text_color(theme::rose())
                                    .cursor_pointer()
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        let st = this.state.clone();
                                        let id = id_r.clone();
                                        st.rt.clone().spawn(async move {
                                            actions::respond_incoming_transfer(&st, id, false, false).await;
                                        });
                                        cx.notify();
                                    }))
                                    .child("Reject"),
                            ),
                    ),
            );
        }
        div().flex().flex_col().gap_2().mb_3().children(cards)
    }

    fn render_lobby_tab(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let mut peer_rows = Vec::new();
        for peer in &self.snap.peers {
            let ip_ping = peer.ip.clone();
            let ip_send = peer.ip.clone();
            let ping_txt = peer
                .ping_ms
                .map(|m| format!("{:.1} ms", m))
                .unwrap_or_else(|| "—".to_string());
            peer_rows.push(
                div()
                    .w_full()
                    .p_3()
                    .rounded_xl()
                    .bg(theme::bg_elevated())
                    .border_1()
                    .border_color(theme::border_subtle())
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(theme::text_primary())
                                    .child(format!("{} ({})", peer.username, peer.hostname)),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(theme::text_muted())
                                    .child(format!(
                                        "{} • Ping: {} • Loss: {:.0}%{}",
                                        peer.ip,
                                        ping_txt,
                                        peer.packet_loss_pct,
                                        if peer.data_blocked { " • Data Blocked" } else { "" }
                                    )),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .gap_2()
                            .child(
                                div()
                                    .id(SharedString::from(format!("ping-{}", peer.peer_id)))
                                    .px_3()
                                    .py(px(6.0))
                                    .rounded_lg()
                                    .bg(theme::bg_card())
                                    .border_1()
                                    .border_color(theme::border_subtle())
                                    .text_xs()
                                    .text_color(theme::text_primary())
                                    .cursor_pointer()
                                    .on_click(cx.listener(move |_, _, _, _| {
                                        actions::open_ping_cmd(&ip_ping);
                                    }))
                                    .child("Ping CMD"),
                            )
                            .child(
                                div()
                                    .id(SharedString::from(format!("send-to-{}", peer.peer_id)))
                                    .px_3()
                                    .py(px(6.0))
                                    .rounded_lg()
                                    .bg(theme::emerald())
                                    .text_xs()
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(theme::bg_app())
                                    .cursor_pointer()
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.selected_peer_ip = Some(ip_send.clone());
                                        this.tab = NavTab::FileDrop;
                                        cx.notify();
                                    }))
                                    .child("Send Files"),
                            ),
                    ),
            );
        }

        div()
            .w_full()
            .p_4()
            .rounded_xl()
            .bg(theme::bg_card())
            .border_1()
            .border_color(theme::border_subtle())
            .flex()
            .flex_col()
            .gap_3()
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::BOLD)
                                    .child("LAN Lobby & Discovered Peers"),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(theme::text_muted())
                                    .child("Real-time UDP 45454 discovery + 45455 ping across Windows & Android LanGuard Drop."),
                            ),
                    )
                    .child(
                        div()
                            .id("refresh-peers-btn")
                            .px_3()
                            .py(px(6.0))
                            .rounded_lg()
                            .bg(theme::emerald())
                            .text_xs()
                            .font_weight(FontWeight::BOLD)
                            .text_color(theme::bg_app())
                            .cursor_pointer()
                            .on_click(cx.listener(|this, _, _, cx| {
                                let st = this.state.clone();
                                st.rt.clone().spawn(async move {
                                    lan_discovery::refresh_lobby_now(&st).await;
                                    st.emit_ui(UiEvent::Toast {
                                        message: "Refreshed LAN lobby peers.".to_string(),
                                        is_error: false,
                                    });
                                });
                                cx.notify();
                            }))
                            .child("Refresh Peers"),
                    ),
            )
            .when(peer_rows.is_empty(), |el| {
                el.child(
                    div()
                        .p_4()
                        .rounded_lg()
                        .bg(theme::bg_input())
                        .border_1()
                        .border_color(theme::border_subtle())
                        .text_xs()
                        .text_color(theme::text_muted())
                        .child("No other LanGuard peers detected yet. Make sure both devices are on the same Wi-Fi/Hotspot and click 'Quick Fix LAN & Ping' if needed."),
                )
            })
            .children(peer_rows)
    }

    fn render_smart_auth_tab(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let mut blocked_rows = Vec::new();
        for ev in &self.snap.blocked_apps {
            let path = ev.app_path.clone();
            blocked_rows.push(
                div()
                    .w_full()
                    .p_3()
                    .rounded_lg()
                    .bg(theme::bg_elevated())
                    .border_1()
                    .border_color(theme::border_subtle())
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(format!(
                                        "{} ({})",
                                        ev.app_name,
                                        ev.launcher_label.as_deref().unwrap_or("Blocked App")
                                    )),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(theme::text_faint())
                                    .child(ev.app_path.clone()),
                            ),
                    )
                    .child(
                        div()
                            .id(SharedString::from(format!("unblock-{}", ev.id)))
                            .px_3()
                            .py(px(5.0))
                            .rounded_lg()
                            .bg(theme::emerald_bg())
                            .border_1()
                            .border_color(theme::emerald())
                            .text_xs()
                            .text_color(theme::emerald_bright())
                            .cursor_pointer()
                            .on_click(cx.listener(move |this, _, _, cx| {
                                let st = this.state.clone();
                                let p = path.clone();
                                st.rt.clone().spawn(async move {
                                    match actions::unblock_game_exe(&st, p).await {
                                        Ok(()) => st.emit_ui(UiEvent::Toast {
                                            message: "Unblocked .exe for this session.".to_string(),
                                            is_error: false,
                                        }),
                                        Err(e) => st.emit_ui(UiEvent::Toast {
                                            message: format!("Unblock failed: {}", e),
                                            is_error: true,
                                        }),
                                    }
                                });
                                cx.notify();
                            }))
                            .child("Unblock .exe"),
                    ),
            );
        }

        let mut profile_rows = Vec::new();
        for prof in &self.profiles {
            let exe = prof.exe_path.clone();
            let del_id = prof.id.clone();
            profile_rows.push(
                div()
                    .w_full()
                    .p_3()
                    .rounded_lg()
                    .bg(theme::bg_elevated())
                    .border_1()
                    .border_color(theme::border_subtle())
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(prof.name.clone()),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(theme::text_faint())
                                    .child(prof.exe_path.clone()),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .gap_2()
                            .child(
                                div()
                                    .id(SharedString::from(format!("prof-unblock-{}", prof.id)))
                                    .px_3()
                                    .py(px(5.0))
                                    .rounded_lg()
                                    .bg(theme::emerald_bg())
                                    .border_1()
                                    .border_color(theme::emerald())
                                    .text_xs()
                                    .text_color(theme::emerald_bright())
                                    .cursor_pointer()
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        let st = this.state.clone();
                                        let p = exe.clone();
                                        st.rt.clone().spawn(async move {
                                            let _ = actions::unblock_game_exe(&st, p).await;
                                            st.emit_ui(UiEvent::Toast {
                                                message: "Game .exe unblocked in WFP.".to_string(),
                                                is_error: false,
                                            });
                                        });
                                        cx.notify();
                                    }))
                                    .child(if prof.unblocked_in_session {
                                        "Unblocked ✓"
                                    } else {
                                        "Unblock"
                                    }),
                            )
                            .child(
                                div()
                                    .id(SharedString::from(format!("prof-del-{}", prof.id)))
                                    .px_2()
                                    .py(px(5.0))
                                    .rounded_lg()
                                    .bg(theme::rose_bg())
                                    .border_1()
                                    .border_color(theme::rose())
                                    .text_xs()
                                    .text_color(theme::rose())
                                    .cursor_pointer()
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        let st = this.state.clone();
                                        let id = del_id.clone();
                                        st.rt.clone().spawn(async move {
                                            actions::delete_game_profile(&st, &id).await;
                                        });
                                        cx.notify();
                                    }))
                                    .child("Delete"),
                            ),
                    ),
            );
        }

        div()
            .flex()
            .flex_col()
            .gap_4()
            .child(
                div()
                    .w_full()
                    .p_4()
                    .rounded_xl()
                    .bg(theme::bg_card())
                    .border_1()
                    .border_color(theme::border_subtle())
                    .flex()
                    .flex_col()
                    .gap_3()
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::BOLD)
                            .child("Smart Auth Peek (Temporary Internet Window)"),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(theme::text_muted())
                            .child("Temporarily pauses the WFP Data Blocker so Steam, Epic, or Ubisoft can authenticate, then auto-re-blocks."),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .gap_2()
                            .children([(15u64, "Peek 15s"), (30, "Peek 30s"), (60, "Peek 60s")].into_iter().map(|(secs, lbl)| {
                                div()
                                    .id(SharedString::from(format!("peek-{}", secs)))
                                    .px_3()
                                    .py_2()
                                    .rounded_lg()
                                    .bg(theme::cyan_bg())
                                    .border_1()
                                    .border_color(theme::cyan())
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(theme::text_primary())
                                    .cursor_pointer()
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        let st = this.state.clone();
                                        st.rt.clone().spawn(async move {
                                            match actions::trigger_local_auth_peek(&st, secs).await {
                                                Ok(()) => st.emit_ui(UiEvent::Toast {
                                                    message: format!("Smart Auth Peek active for {}s...", secs),
                                                    is_error: false,
                                                }),
                                                Err(e) => st.emit_ui(UiEvent::Toast {
                                                    message: format!("Peek error: {}", e),
                                                    is_error: true,
                                                }),
                                            }
                                        });
                                        cx.notify();
                                    }))
                                    .child(lbl)
                            })),
                    ),
            )
            .child(
                div()
                    .w_full()
                    .p_4()
                    .rounded_xl()
                    .bg(theme::bg_card())
                    .border_1()
                    .border_color(theme::border_subtle())
                    .flex()
                    .flex_col()
                    .gap_3()
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::BOLD)
                                    .child("Saved Game Profiles"),
                            )
                            .child(
                                div()
                                    .id("add-game-prof-btn")
                                    .px_3()
                                    .py(px(6.0))
                                    .rounded_lg()
                                    .bg(theme::emerald())
                                    .text_xs()
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(theme::bg_app())
                                    .cursor_pointer()
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        let st = this.state.clone();
                                        let custom_name = this.new_profile_name.trim().to_string();
                                        st.rt.clone().spawn_blocking(move || {
                                            if let Some(path) = rfd::FileDialog::new()
                                                .add_filter("Executable", &["exe"])
                                                .pick_file()
                                            {
                                                let path_str = path.to_string_lossy().to_string();
                                                let name = if custom_name.is_empty() {
                                                    theme::path_leaf(&path_str)
                                                } else {
                                                    custom_name
                                                };
                                                let st2 = st.clone();
                                                st.rt.clone().spawn(async move {
                                                    let _ = actions::save_game_profile(&st2, name, path_str).await;
                                                });
                                            }
                                        });
                                        this.new_profile_name.clear();
                                        cx.notify();
                                    }))
                                    .child("+ Add Game .exe"),
                            ),
                    )
                    .child(self.render_input_box(
                        "new-profile-name-in",
                        ActiveInput::NewProfileName,
                        &self.new_profile_name,
                        "Optional game name (or leave blank to use .exe name)",
                        cx,
                    ))
                    .children(profile_rows),
            )
            .when(!blocked_rows.is_empty(), |el| {
                el.child(
                    div()
                        .w_full()
                        .p_4()
                        .rounded_xl()
                        .bg(theme::bg_card())
                        .border_1()
                        .border_color(theme::border_subtle())
                        .flex()
                        .flex_col()
                        .gap_2()
                        .child(
                            div()
                                .text_sm()
                                .font_weight(FontWeight::BOLD)
                                .child("Detected Launchers / Blocked Apps"),
                        )
                        .children(blocked_rows),
                )
            })
    }

    fn render_lan_fixer_tab(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let adapter_name = self
            .health
            .as_ref()
            .and_then(|h| h.adapter.as_ref())
            .map(|a| a.name.clone())
            .unwrap_or_else(|| "Wi-Fi".to_string());
        let adapter_ip = self
            .health
            .as_ref()
            .and_then(|h| h.adapter.as_ref())
            .map(|a| a.ip.clone())
            .unwrap_or_else(|| self.snap.local_ip.clone());
        let profile_cat = self
            .health
            .as_ref()
            .and_then(|h| h.adapter.as_ref())
            .map(|a| a.network_category.clone())
            .unwrap_or_else(|| "Unknown".to_string());
        let is_priv = self.health.as_ref().map(|h| h.is_private_network).unwrap_or(false);
        let metric_val = self
            .health
            .as_ref()
            .and_then(|h| h.adapter.as_ref())
            .map(|a| a.interface_metric)
            .unwrap_or(25);
        let metric_ok = self.health.as_ref().map(|h| h.metric_optimized).unwrap_or(false);

        let mut warning_cards = Vec::new();
        if let Some(h) = &self.health {
            for w in &h.warnings {
                warning_cards.push(
                    div()
                        .w_full()
                        .px_3()
                        .py_2()
                        .rounded_lg()
                        .bg(theme::amber_bg())
                        .border_1()
                        .border_color(theme::amber())
                        .text_xs()
                        .text_color(theme::amber())
                        .child(format!("⚠ {}", w)),
                );
            }
        }

        let hotspot_active = self.snap.hotspot.active;
        let relay_on = self.snap.broadcast_relay_active;

        div()
            .flex()
            .flex_col()
            .gap_4()
            .child(
                div()
                    .w_full()
                    .p_4()
                    .rounded_xl()
                    .bg(theme::bg_card())
                    .border_1()
                    .border_color(theme::border_subtle())
                    .flex()
                    .flex_col()
                    .gap_3()
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .child(
                                        div()
                                            .text_sm()
                                            .font_weight(FontWeight::BOLD)
                                            .child("Auto LAN Connection Fixer (100% Native Win32)"),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(theme::text_muted())
                                            .child("Switches Public Wi-Fi to Private, sets Metric to 1, and opens Ping + LAN Drop + Self-Share ports."),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .gap_2()
                                    .child(
                                        div()
                                            .id("rescan-lan-btn")
                                            .px_3()
                                            .py_2()
                                            .rounded_lg()
                                            .bg(theme::bg_elevated())
                                            .border_1()
                                            .border_color(theme::border_subtle())
                                            .text_xs()
                                            .text_color(theme::text_primary())
                                            .cursor_pointer()
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                let st = this.state.clone();
                                                cx.spawn_in(window, async move |this, cx| {
                                                    let st_bg = st.clone();
                                                    let r = st_bg
                                                        .rt.clone()
                                                        .spawn(async move { lan_fixer::run_health_check(&st_bg).await })
                                                        .await
                                                        .ok();
                                                    let _ = this.update_in(cx, |this, _, cx| {
                                                        if let Some(rep) = r {
                                                            this.health = Some(rep);
                                                            this.show_toast("LAN health re-scanned.", false, cx);
                                                        }
                                                    });
                                                })
                                                .detach();
                                            }))
                                            .child("Re-Scan"),
                                    )
                                    .child(
                                        div()
                                            .id("fix-all-lan-btn")
                                            .px_4()
                                            .py_2()
                                            .rounded_lg()
                                            .bg(theme::emerald())
                                            .text_xs()
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(theme::bg_app())
                                            .cursor_pointer()
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                let st = this.state.clone();
                                                cx.spawn_in(window, async move |this, cx| {
                                                    let st_bg = st.clone();
                                                    let res = st_bg
                                                        .rt.clone()
                                                        .spawn(async move { lan_fixer::fix_all_lan_issues(&st_bg).await })
                                                        .await;
                                                    let _ = this.update_in(cx, |this, _, cx| match res {
                                                        Ok(Ok(rep)) => {
                                                            this.health = Some(rep);
                                                            this.show_toast("All LAN issues fixed natively!", false, cx);
                                                        }
                                                        Ok(Err(e)) => this.show_toast(format!("Error: {}", e), true, cx),
                                                        Err(e) => this.show_toast(format!("Task error: {}", e), true, cx),
                                                    });
                                                })
                                                .detach();
                                            }))
                                            .child("Fix All LAN Issues"),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .gap_3()
                            .child(
                                div()
                                    .flex_1()
                                    .p_3()
                                    .rounded_lg()
                                    .bg(theme::bg_input())
                                    .border_1()
                                    .border_color(theme::border_subtle())
                                    .flex()
                                    .flex_col()
                                    .gap(px(2.0))
                                    .child(div().text_xs().text_color(theme::text_faint()).child("Selected Adapter"))
                                    .child(div().text_sm().font_weight(FontWeight::SEMIBOLD).child(adapter_name))
                                    .child(div().text_xs().text_color(theme::emerald_bright()).child(adapter_ip)),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .p_3()
                                    .rounded_lg()
                                    .bg(theme::bg_input())
                                    .border_1()
                                    .border_color(theme::border_subtle())
                                    .flex()
                                    .flex_col()
                                    .gap(px(2.0))
                                    .child(div().text_xs().text_color(theme::text_faint()).child("Network Profile"))
                                    .child(
                                        div()
                                            .text_sm()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(if is_priv { theme::emerald_bright() } else { theme::amber() })
                                            .child(profile_cat),
                                    )
                                    .child(div().text_xs().text_color(theme::text_faint()).child("Needs Private for 2-way LAN")),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .p_3()
                                    .rounded_lg()
                                    .bg(theme::bg_input())
                                    .border_1()
                                    .border_color(theme::border_subtle())
                                    .flex()
                                    .flex_col()
                                    .gap(px(2.0))
                                    .child(div().text_xs().text_color(theme::text_faint()).child("Adapter Priority Metric"))
                                    .child(
                                        div()
                                            .text_sm()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(if metric_ok { theme::emerald_bright() } else { theme::amber() })
                                            .child(format!("Metric: {}", metric_val)),
                                    )
                                    .child(div().text_xs().text_color(theme::text_faint()).child("Target: 1 (Beats VPN/WSL)")),
                            ),
                    )
                    .children(warning_cards)
                    .child(
                        div()
                            .pt_2()
                            .border_t_1()
                            .border_color(theme::border_subtle())
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .child(div().text_xs().font_weight(FontWeight::SEMIBOLD).child("LAN Broadcast Relay (Stubborn Game Fixer)"))
                                    .child(div().text_xs().text_color(theme::text_faint()).child("Rebroadcasts Minecraft & older LAN game discovery packets onto your Wi-Fi subnet.")),
                            )
                            .child(
                                div()
                                    .id("relay-toggle-btn")
                                    .px_3()
                                    .py(px(6.0))
                                    .rounded_lg()
                                    .bg(if relay_on { theme::emerald_bg() } else { theme::bg_elevated() })
                                    .border_1()
                                    .border_color(if relay_on { theme::emerald() } else { theme::border_subtle() })
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(if relay_on { theme::emerald_bright() } else { theme::text_muted() })
                                    .cursor_pointer()
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        let next = !this.snap.broadcast_relay_active;
                                        let st = this.state.clone();
                                        st.rt.clone().spawn(async move {
                                            actions::toggle_broadcast_relay(&st, next).await;
                                        });
                                        cx.notify();
                                    }))
                                    .child(if relay_on { "Relay ON" } else { "Relay OFF" }),
                            ),
                    ),
            )
            .child(
                div()
                    .w_full()
                    .p_4()
                    .rounded_xl()
                    .bg(theme::bg_card())
                    .border_1()
                    .border_color(theme::border_subtle())
                    .flex()
                    .flex_col()
                    .gap_3()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::BOLD)
                                    .child("Laptop PC Hotspot (100% Native Rust WinRT — 0 PowerShell)"),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(theme::text_muted())
                                    .child("Windows Mobile Hotspot gives a clean SSID & 5 GHz band; Offline Wi-Fi Direct works with zero internet."),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .gap_2()
                            .child(
                                div()
                                    .id("mode-win-hotspot")
                                    .flex_1()
                                    .py_2()
                                    .rounded_lg()
                                    .bg(if self.hotspot_mode == "windows_hotspot" { theme::cyan_bg() } else { theme::bg_input() })
                                    .border_1()
                                    .border_color(if self.hotspot_mode == "windows_hotspot" { theme::cyan() } else { theme::border_subtle() })
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .flex()
                                    .justify_center()
                                    .cursor_pointer()
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.hotspot_mode = "windows_hotspot".to_string();
                                        cx.notify();
                                    }))
                                    .child("Windows Mobile Hotspot (2.4 / 5 GHz)"),
                            )
                            .child(
                                div()
                                    .id("mode-wifi-direct")
                                    .flex_1()
                                    .py_2()
                                    .rounded_lg()
                                    .bg(if self.hotspot_mode == "offline_direct" { theme::cyan_bg() } else { theme::bg_input() })
                                    .border_1()
                                    .border_color(if self.hotspot_mode == "offline_direct" { theme::cyan() } else { theme::border_subtle() })
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .flex()
                                    .justify_center()
                                    .cursor_pointer()
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.hotspot_mode = "offline_direct".to_string();
                                        cx.notify();
                                    }))
                                    .child("Offline Wi-Fi Direct AP (Zero Internet)"),
                            ),
                    )
                    .when(self.hotspot_mode == "windows_hotspot", |el| {
                        el.child(
                            div().flex().flex_row().gap_2().children(
                                [("auto", "Auto Band"), ("2.4ghz", "2.4 GHz"), ("5ghz", "5 GHz")]
                                    .into_iter()
                                    .map(|(val, lbl)| {
                                        let active = self.hotspot_band == val;
                                        div()
                                            .id(SharedString::from(format!("band-{}", val)))
                                            .px_3()
                                            .py(px(5.0))
                                            .rounded_lg()
                                            .bg(if active { theme::emerald_bg() } else { theme::bg_input() })
                                            .border_1()
                                            .border_color(if active { theme::emerald() } else { theme::border_subtle() })
                                            .text_xs()
                                            .cursor_pointer()
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.hotspot_band = val.to_string();
                                                cx.notify();
                                            }))
                                            .child(lbl)
                                    }),
                            ),
                        )
                    })
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .gap_2()
                            .items_center()
                            .child(div().flex_1().child(self.render_input_box(
                                "hotspot-ssid-in",
                                ActiveInput::HotspotSsid,
                                &self.hotspot_ssid,
                                "Wi-Fi Name (SSID)",
                                cx,
                            )))
                            .child(div().flex_1().child(self.render_input_box(
                                "hotspot-pass-in",
                                ActiveInput::HotspotPass,
                                &self.hotspot_pass,
                                "WPA2 Password (min 8 chars)",
                                cx,
                            )))
                            .child(
                                div()
                                    .id("hotspot-toggle-btn")
                                    .px_5()
                                    .py_2()
                                    .rounded_lg()
                                    .bg(if hotspot_active { theme::rose() } else { theme::cyan() })
                                    .text_xs()
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(theme::bg_app())
                                    .cursor_pointer()
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        if this.hotspot_busy {
                                            return;
                                        }
                                        this.hotspot_busy = true;
                                        cx.notify();
                                        let st = this.state.clone();
                                        let active = this.snap.hotspot.active;
                                        let ssid = this.hotspot_ssid.clone();
                                        let pass = this.hotspot_pass.clone();
                                        let mode = this.hotspot_mode.clone();
                                        let band = this.hotspot_band.clone();
                                        cx.spawn_in(window, async move |this, cx| {
                                            let st_bg = st.clone();
                                            let res = st_bg
                                                .rt.clone()
                                                .spawn(async move {
                                                    if active {
                                                        actions::stop_hotspot(&st_bg).await
                                                    } else {
                                                        actions::start_hotspot(&st_bg, ssid, pass, mode, band).await
                                                    }
                                                })
                                                .await;
                                            let _ = this.update_in(cx, |this, _, cx| {
                                                this.hotspot_busy = false;
                                                match res {
                                                    Ok(Ok(status)) => this.show_toast(status.message, false, cx),
                                                    Ok(Err(e)) => this.show_toast(format!("{}", e), true, cx),
                                                    Err(e) => this.show_toast(format!("Task error: {}", e), true, cx),
                                                }
                                            });
                                        })
                                        .detach();
                                    }))
                                    .child(if self.hotspot_busy {
                                        "Working..."
                                    } else if hotspot_active {
                                        "Stop Hotspot"
                                    } else {
                                        "Start Hotspot"
                                    }),
                            ),
                    )
                    .when(hotspot_active, |el| {
                        let live_pass = self.snap.hotspot.password.clone();
                        el.child(
                            div()
                                .p_3()
                                .rounded_lg()
                                .bg(theme::emerald_bg())
                                .border_1()
                                .border_color(theme::emerald())
                                .flex()
                                .flex_row()
                                .items_center()
                                .justify_between()
                                .child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .child(
                                            div()
                                                .text_xs()
                                                .font_weight(FontWeight::BOLD)
                                                .text_color(theme::emerald_bright())
                                                .child(format!(
                                                    "ACTIVE: {}  |  Password: {}",
                                                    self.snap.hotspot.ssid, self.snap.hotspot.password
                                                )),
                                        )
                                        .child(
                                            div()
                                                .text_xs()
                                                .text_color(theme::text_muted())
                                                .child(self.snap.hotspot.message.clone()),
                                        ),
                                )
                                .child(
                                    div()
                                        .id("copy-hotspot-pass")
                                        .px_3()
                                        .py(px(5.0))
                                        .rounded_lg()
                                        .bg(theme::bg_card())
                                        .border_1()
                                        .border_color(theme::emerald())
                                        .text_xs()
                                        .text_color(theme::emerald_bright())
                                        .cursor_pointer()
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            cx.write_to_clipboard(ClipboardItem::new_string(live_pass.clone()));
                                            this.show_toast("Hotspot password copied!", false, cx);
                                        }))
                                        .child("Copy Password"),
                                ),
                        )
                    }),
            )
    }

    fn render_file_drop_tab(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let mut peer_pills = Vec::new();
        for p in &self.snap.peers {
            let ip = p.ip.clone();
            let active = self.selected_peer_ip.as_deref() == Some(ip.as_str());
            peer_pills.push(
                div()
                    .id(SharedString::from(format!("drop-peer-{}", p.peer_id)))
                    .px_3()
                    .py(px(6.0))
                    .rounded_lg()
                    .bg(if active { theme::emerald_bg() } else { theme::bg_input() })
                    .border_1()
                    .border_color(if active { theme::emerald() } else { theme::border_subtle() })
                    .text_xs()
                    .text_color(if active { theme::emerald_bright() } else { theme::text_muted() })
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.selected_peer_ip = Some(ip.clone());
                        cx.notify();
                    }))
                    .child(format!("{} ({})", p.username, p.ip)),
            );
        }

        // Filter transfers
        let filtered: Vec<&FileTransferProgress> = self
            .transfers
            .iter()
            .filter(|t| match self.transfer_filter {
                TransferFilter::All => !t.is_text,
                TransferFilter::Recv => !t.is_text && (t.direction == "receiving" || t.direction == "receive"),
                TransferFilter::Sent => !t.is_text && (t.direction == "sending" || t.direction == "send"),
                TransferFilter::Texts => t.is_text,
            })
            .collect();

        // Group multi-file batches into collapsible accordion rows
        let mut seen_batches: HashSet<String> = HashSet::new();
        let mut batch_map: HashMap<String, Vec<&FileTransferProgress>> = HashMap::new();
        for t in &filtered {
            if let Some(ref bid) = t.batch_id {
                batch_map.entry(bid.clone()).or_default().push(t);
            }
        }

        let mut transfer_rows = Vec::new();
        for t in &filtered {
            if let Some(ref bid) = t.batch_id {
                if let Some(group) = batch_map.get(bid) {
                    if group.len() > 1 {
                        if !seen_batches.insert(bid.clone()) {
                            continue;
                        }
                        let expanded = self.expanded_batches.contains(bid);
                        let total_sz: u64 = group.iter().map(|x| x.total_bytes).sum();
                        let done_sz: u64 = group.iter().map(|x| x.bytes_transferred).sum();
                        let done_cnt = group.iter().filter(|x| x.status == "completed").count();
                        let bid_toggle = bid.clone();

                        let mut sub_rows = Vec::new();
                        if expanded {
                            for item in group {
                                let open_p = item.saved_path.clone();
                                sub_rows.push(
                                    div()
                                        .w_full()
                                        .px_3()
                                        .py_2()
                                        .rounded_md()
                                        .bg(theme::bg_input())
                                        .flex()
                                        .flex_row()
                                        .items_center()
                                        .justify_between()
                                        .child(
                                            div()
                                                .text_xs()
                                                .text_color(theme::text_primary())
                                                .child(format!(
                                                    "{} • {} • {}",
                                                    item.filename,
                                                    theme::format_bytes(item.total_bytes),
                                                    item.status
                                                )),
                                        )
                                        .when_some(open_p, |el, p| {
                                            el.child(
                                                div()
                                                    .id(SharedString::from(format!("open-sub-{}", item.transfer_id)))
                                                    .px_2()
                                                    .py(px(3.0))
                                                    .rounded_md()
                                                    .bg(theme::emerald_bg())
                                                    .text_xs()
                                                    .text_color(theme::emerald_bright())
                                                    .cursor_pointer()
                                                    .on_click(cx.listener(move |_, _, _, _| {
                                                        actions::open_path_in_shell(&p);
                                                    }))
                                                    .child("Open"),
                                            )
                                        }),
                                );
                            }
                        }

                        transfer_rows.push(
                            div()
                                .w_full()
                                .p_3()
                                .rounded_xl()
                                .bg(theme::bg_elevated())
                                .border_1()
                                .border_color(theme::border_subtle())
                                .flex()
                                .flex_col()
                                .gap_2()
                                .child(
                                    div()
                                        .id(SharedString::from(format!("batch-{}", bid)))
                                        .flex()
                                        .flex_row()
                                        .items_center()
                                        .justify_between()
                                        .cursor_pointer()
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            if !this.expanded_batches.remove(&bid_toggle) {
                                                this.expanded_batches.insert(bid_toggle.clone());
                                            }
                                            cx.notify();
                                        }))
                                        .child(
                                            div()
                                                .flex()
                                                .flex_col()
                                                .child(
                                                    div()
                                                        .text_xs()
                                                        .font_weight(FontWeight::BOLD)
                                                        .child(format!(
                                                            "{} Batch ({} items • {}/{} done)",
                                                            if expanded { "▾" } else { "▸" },
                                                            group.len(),
                                                            done_cnt,
                                                            group.len()
                                                        )),
                                                )
                                                .child(
                                                    div()
                                                        .text_xs()
                                                        .text_color(theme::text_muted())
                                                        .child(format!(
                                                            "{} • {} / {}",
                                                            t.peer_name,
                                                            theme::format_bytes(done_sz),
                                                            theme::format_bytes(total_sz)
                                                        )),
                                                ),
                                        )
                                        .child(
                                            div()
                                                .text_xs()
                                                .text_color(theme::emerald_bright())
                                                .child(if expanded { "Collapse" } else { "Expand files" }),
                                        ),
                                )
                                .children(sub_rows),
                        );
                        continue;
                    }
                }
            }

            let tid_cancel = t.transfer_id.clone();
            let tid_pause = t.transfer_id.clone();
            let tid_retry = t.transfer_id.clone();
            let saved_opt = t.saved_path.clone();
            let text_opt = t.text_content.clone();
            let is_paused = t.paused || t.status == "paused";
            let active_xfer = t.status == "sending" || t.status == "receiving" || t.status == "paused" || t.status.starts_with("waiting");
            let can_retry = t.can_retry && (t.direction == "sending" || t.direction == "send");
            let sha_ok = t.sha256_verified == Some(true);

            transfer_rows.push(
                div()
                    .w_full()
                    .p_3()
                    .rounded_xl()
                    .bg(theme::bg_elevated())
                    .border_1()
                    .border_color(theme::border_subtle())
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(if t.is_text {
                                        text_opt.clone().unwrap_or_else(|| t.filename.clone())
                                    } else {
                                        t.filename.clone()
                                    }),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(theme::text_muted())
                                    .child(format!(
                                        "{} {} • {} / {} • {} {} {}",
                                        if t.direction == "sending" || t.direction == "send" { "To" } else { "From" },
                                        t.peer_name,
                                        theme::format_bytes(t.bytes_transferred),
                                        theme::format_bytes(t.total_bytes),
                                        t.status,
                                        if t.speed_bps > 0 { theme::format_speed(t.speed_bps) } else { String::new() },
                                        theme::format_eta(t.eta_secs)
                                    )),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .gap_2()
                            .when_some(text_opt, |el, txt| {
                                el.child(
                                    div()
                                        .id(SharedString::from(format!("copy-txt-{}", t.transfer_id)))
                                        .px_3()
                                        .py(px(5.0))
                                        .rounded_lg()
                                        .bg(theme::cyan_bg())
                                        .border_1()
                                        .border_color(theme::cyan())
                                        .text_xs()
                                        .text_color(theme::text_primary())
                                        .cursor_pointer()
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            cx.write_to_clipboard(ClipboardItem::new_string(txt.clone()));
                                            this.show_toast("Text copied to clipboard!", false, cx);
                                        }))
                                        .child("Copy"),
                                )
                            })
                            .when_some(saved_opt, |el, p| {
                                el.child(
                                    div()
                                        .id(SharedString::from(format!("open-{}", t.transfer_id)))
                                        .px_3()
                                        .py(px(5.0))
                                        .rounded_lg()
                                        .bg(theme::emerald_bg())
                                        .border_1()
                                        .border_color(theme::emerald())
                                        .text_xs()
                                        .text_color(theme::emerald_bright())
                                        .cursor_pointer()
                                        .on_click(cx.listener(move |_, _, _, _| {
                                            actions::open_path_in_shell(&p);
                                        }))
                                        .child("Open"),
                                )
                            })
                            .when(sha_ok, |el| {
                                el.child(
                                    div()
                                        .px_2()
                                        .py(px(4.0))
                                        .rounded_md()
                                        .bg(theme::emerald_bg())
                                        .text_xs()
                                        .text_color(theme::emerald_bright())
                                        .child("SHA-256 ✓"),
                                )
                            })
                            .when(active_xfer, |el| {
                                el.child(
                                    div()
                                        .id(SharedString::from(format!("pause-{}", t.transfer_id)))
                                        .px_3()
                                        .py(px(5.0))
                                        .rounded_lg()
                                        .bg(theme::amber_bg())
                                        .border_1()
                                        .border_color(theme::amber())
                                        .text_xs()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(theme::amber())
                                        .cursor_pointer()
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            let st = this.state.clone();
                                            let id = tid_pause.clone();
                                            st.rt.clone().spawn(async move {
                                                let paused = actions::toggle_pause_transfer(&st, id).await;
                                                st.emit_ui(UiEvent::Toast {
                                                    message: if paused {
                                                        "Transfer paused.".to_string()
                                                    } else {
                                                        "Transfer resumed.".to_string()
                                                    },
                                                    is_error: false,
                                                });
                                            });
                                            cx.notify();
                                        }))
                                        .child(if is_paused { "Resume" } else { "Pause" }),
                                )
                                .child(
                                    div()
                                        .id(SharedString::from(format!("cancel-{}", t.transfer_id)))
                                        .px_3()
                                        .py(px(5.0))
                                        .rounded_lg()
                                        .bg(theme::rose_bg())
                                        .border_1()
                                        .border_color(theme::rose())
                                        .text_xs()
                                        .text_color(theme::rose())
                                        .cursor_pointer()
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            let st = this.state.clone();
                                            let id = tid_cancel.clone();
                                            st.rt.clone().spawn(async move {
                                                actions::cancel_transfer(&st, &id).await;
                                            });
                                            cx.notify();
                                        }))
                                        .child("Cancel"),
                                )
                            })
                            .when(can_retry, |el| {
                                el.child(
                                    div()
                                        .id(SharedString::from(format!("retry-{}", t.transfer_id)))
                                        .px_3()
                                        .py(px(5.0))
                                        .rounded_lg()
                                        .bg(theme::cyan_bg())
                                        .border_1()
                                        .border_color(theme::cyan())
                                        .text_xs()
                                        .font_weight(FontWeight::BOLD)
                                        .text_color(theme::text_primary())
                                        .cursor_pointer()
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            let st = this.state.clone();
                                            let id = tid_retry.clone();
                                            st.rt.clone().spawn(async move {
                                                if let Err(e) = actions::retry_transfer(&st, id).await {
                                                    st.emit_ui(UiEvent::Toast {
                                                        message: format!("Retry failed: {}", e),
                                                        is_error: true,
                                                    });
                                                }
                                            });
                                            this.show_toast("Resuming transfer from last saved byte...", false, cx);
                                        }))
                                        .child("Retry / Resume"),
                                )
                            }),
                    ),
            );
        }

        div()
            .flex()
            .flex_col()
            .gap_4()
            .child(
                div()
                    .w_full()
                    .p_4()
                    .rounded_xl()
                    .bg(theme::bg_card())
                    .border_1()
                    .border_color(theme::border_subtle())
                    .flex()
                    .flex_col()
                    .gap_3()
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .child(div().text_sm().font_weight(FontWeight::BOLD).child("Send Files, Folders & Texts (0 B Internet)"))
                            .child(
                                div()
                                    .id("open-drops-dir-btn")
                                    .px_3()
                                    .py(px(5.0))
                                    .rounded_lg()
                                    .bg(theme::bg_elevated())
                                    .border_1()
                                    .border_color(theme::border_subtle())
                                    .text_xs()
                                    .text_color(theme::text_primary())
                                    .cursor_pointer()
                                    .on_click(cx.listener(|this, _, _, _| {
                                        actions::open_path_in_shell(&this.snap.effective_drops_folder);
                                    }))
                                    .child("Open Drops Folder"),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .flex_wrap()
                            .gap_2()
                            .when(peer_pills.is_empty(), |el| {
                                el.child(div().text_xs().text_color(theme::text_faint()).child("No LAN peers online yet."))
                            })
                            .children(peer_pills),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .gap_2()
                            .child(
                                div()
                                    .id("pick-files-btn")
                                    .px_3()
                                    .py_2()
                                    .rounded_lg()
                                    .bg(theme::bg_elevated())
                                    .border_1()
                                    .border_color(theme::border_subtle())
                                    .text_xs()
                                    .text_color(theme::text_primary())
                                    .cursor_pointer()
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        let st = this.state.clone();
                                        cx.spawn_in(window, async move |this, cx| {
                                            let picked = st
                                                .rt
                                                .spawn_blocking(|| rfd::FileDialog::new().pick_files())
                                                .await
                                                .ok()
                                                .flatten();
                                            if let Some(files) = picked {
                                                let paths: Vec<String> = files
                                                    .into_iter()
                                                    .map(|p| p.to_string_lossy().to_string())
                                                    .collect();
                                                let _ = this.update_in(cx, |this, _, cx| {
                                                    this.add_to_queue(paths, false, cx);
                                                });
                                            }
                                        })
                                        .detach();
                                    }))
                                    .child("+ Add Files"),
                            )
                            .child(
                                div()
                                    .id("pick-folder-btn")
                                    .px_3()
                                    .py_2()
                                    .rounded_lg()
                                    .bg(theme::bg_elevated())
                                    .border_1()
                                    .border_color(theme::border_subtle())
                                    .text_xs()
                                    .text_color(theme::text_primary())
                                    .cursor_pointer()
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        let st = this.state.clone();
                                        cx.spawn_in(window, async move |this, cx| {
                                            let picked = st
                                                .rt
                                                .spawn_blocking(|| rfd::FileDialog::new().pick_folder())
                                                .await
                                                .ok()
                                                .flatten();
                                            if let Some(dir) = picked {
                                                let p = dir.to_string_lossy().to_string();
                                                let _ = this.update_in(cx, |this, _, cx| {
                                                    this.add_to_queue(vec![p], false, cx);
                                                });
                                            }
                                        })
                                        .detach();
                                    }))
                                    .child("+ Add Folder"),
                            )
                            .child(
                                div()
                                    .id("paste-clip-btn")
                                    .px_3()
                                    .py_2()
                                    .rounded_lg()
                                    .bg(theme::cyan_bg())
                                    .border_1()
                                    .border_color(theme::cyan())
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(theme::text_primary())
                                    .cursor_pointer()
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.paste_files_from_clipboard(cx);
                                    }))
                                    .child("Paste (Ctrl+V)"),
                            )
                            .when(!self.queued_paths.is_empty(), |el| {
                                el.child(
                                    div()
                                        .id("send-queued-btn")
                                        .px_4()
                                        .py_2()
                                        .rounded_lg()
                                        .bg(theme::emerald())
                                        .text_xs()
                                        .font_weight(FontWeight::BOLD)
                                        .text_color(theme::bg_app())
                                        .cursor_pointer()
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            let Some(ip) = this.selected_peer_ip.clone() else {
                                                this.show_toast("Select a target peer first.", true, cx);
                                                return;
                                            };
                                            let name = this
                                                .snap
                                                .peers
                                                .iter()
                                                .find(|p| p.ip == ip)
                                                .map(|p| p.username.clone())
                                                .unwrap_or_else(|| ip.clone());
                                            let paths = std::mem::take(&mut this.queued_paths);
                                            let st = this.state.clone();
                                            st.rt.clone().spawn(async move {
                                                if let Err(e) = actions::send_files_batch(&st, ip, name, paths).await {
                                                    st.emit_ui(UiEvent::Toast {
                                                        message: format!("Send failed: {}", e),
                                                        is_error: true,
                                                    });
                                                }
                                            });
                                            this.show_toast("Sending queued items...", false, cx);
                                        }))
                                        .child(format!("Send {} item(s)", self.queued_paths.len())),
                                )
                            }),
                    )
                    .when(self.queued_paths.is_empty(), |el| {
                        el.child(
                            div()
                                .px_3()
                                .py_2()
                                .rounded_lg()
                                .bg(theme::bg_input())
                                .border_1()
                                .border_color(theme::border_subtle())
                                .text_xs()
                                .text_color(theme::text_faint())
                                .child("Multi-folder Send Queue: Drag & drop files/folders onto this window, or use + Add Files / + Add Folder / Ctrl+V from multiple folders before hitting Send."),
                        )
                    })
                    .when(!self.queued_paths.is_empty(), |el| {
                        let items_ui: Vec<_> = self
                            .queued_paths
                            .iter()
                            .enumerate()
                            .map(|(idx, p)| {
                                let leaf = theme::path_leaf(p);
                                let parent = std::path::Path::new(p)
                                    .parent()
                                    .and_then(|d| d.file_name())
                                    .map(|n| n.to_string_lossy().to_string())
                                    .unwrap_or_default();
                                let label = if parent.is_empty() {
                                    leaf
                                } else {
                                    format!("{}/{}", parent, leaf)
                                };
                                div()
                                    .px_2()
                                    .py(px(4.0))
                                    .rounded_md()
                                    .bg(theme::emerald_bg())
                                    .border_1()
                                    .border_color(theme::emerald())
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap_2()
                                    .text_xs()
                                    .text_color(theme::emerald_bright())
                                    .child(label)
                                    .child(
                                        div()
                                            .id(SharedString::from(format!("rm-q-{}", idx)))
                                            .px_1()
                                            .text_color(theme::rose())
                                            .font_weight(FontWeight::BOLD)
                                            .cursor_pointer()
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                if idx < this.queued_paths.len() {
                                                    this.queued_paths.remove(idx);
                                                    cx.notify();
                                                }
                                            }))
                                            .child("×"),
                                    )
                            })
                            .collect();
                        el.child(
                            div()
                                .flex()
                                .flex_col()
                                .gap_2()
                                .p_2()
                                .rounded_lg()
                                .bg(theme::bg_input())
                                .border_1()
                                .border_color(theme::border_subtle())
                                .child(
                                    div()
                                        .flex()
                                        .flex_row()
                                        .items_center()
                                        .justify_between()
                                        .child(
                                            div()
                                                .text_xs()
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_color(theme::emerald_bright())
                                                .child(format!(
                                                    "Staged Queue ({} item{}) — add from more folders or click Send",
                                                    self.queued_paths.len(),
                                                    if self.queued_paths.len() == 1 { "" } else { "s" }
                                                )),
                                        )
                                        .child(
                                            div()
                                                .id("clear-queue-btn")
                                                .px_2()
                                                .py(px(2.0))
                                                .rounded_md()
                                                .bg(theme::rose_bg())
                                                .text_xs()
                                                .text_color(theme::rose())
                                                .cursor_pointer()
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    this.queued_paths.clear();
                                                    cx.notify();
                                                }))
                                                .child("Clear Queue"),
                                        ),
                                )
                                .child(div().flex().flex_row().flex_wrap().gap_2().children(items_ui)),
                        )
                    })
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .gap_2()
                            .child(div().flex_1().child(self.render_input_box(
                                "quick-text-in",
                                ActiveInput::QuickText,
                                &self.quick_text,
                                "Send a quick text message or link to selected peer...",
                                cx,
                            )))
                            .child(
                                div()
                                    .id("send-text-btn")
                                    .px_4()
                                    .py_2()
                                    .rounded_lg()
                                    .bg(theme::cyan())
                                    .text_xs()
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(theme::bg_app())
                                    .cursor_pointer()
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        let Some(ip) = this.selected_peer_ip.clone() else {
                                            this.show_toast("Select a target peer first.", true, cx);
                                            return;
                                        };
                                        let msg = this.quick_text.trim().to_string();
                                        if msg.is_empty() {
                                            return;
                                        }
                                        let name = this
                                            .snap
                                            .peers
                                            .iter()
                                            .find(|p| p.ip == ip)
                                            .map(|p| p.username.clone())
                                            .unwrap_or_else(|| ip.clone());
                                        this.quick_text.clear();
                                        let st = this.state.clone();
                                        st.rt.clone().spawn(async move {
                                            match actions::send_text_msg(&st, ip, name, msg).await {
                                                Ok(()) => st.emit_ui(UiEvent::Toast {
                                                    message: "Text sent!".to_string(),
                                                    is_error: false,
                                                }),
                                                Err(e) => st.emit_ui(UiEvent::Toast {
                                                    message: format!("Text failed: {}", e),
                                                    is_error: true,
                                                }),
                                            }
                                        });
                                        cx.notify();
                                    }))
                                    .child("Send Text"),
                            ),
                    ),
            )
            .child(
                div()
                    .w_full()
                    .p_4()
                    .rounded_xl()
                    .bg(theme::bg_card())
                    .border_1()
                    .border_color(theme::border_subtle())
                    .flex()
                    .flex_col()
                    .gap_3()
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .child(
                                div().flex().flex_row().gap_2().children(
                                    [
                                        (TransferFilter::All, "All"),
                                        (TransferFilter::Recv, "Recv"),
                                        (TransferFilter::Sent, "Sent"),
                                        (TransferFilter::Texts, "Texts"),
                                    ]
                                    .into_iter()
                                    .map(|(f, lbl)| {
                                        let active = self.transfer_filter == f;
                                        div()
                                            .id(SharedString::from(format!("f-tab-{}", lbl)))
                                            .px_3()
                                            .py(px(5.0))
                                            .rounded_lg()
                                            .bg(if active { theme::emerald_bg() } else { theme::bg_input() })
                                            .border_1()
                                            .border_color(if active { theme::emerald() } else { theme::border_subtle() })
                                            .text_xs()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(if active { theme::emerald_bright() } else { theme::text_muted() })
                                            .cursor_pointer()
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.transfer_filter = f;
                                                cx.notify();
                                            }))
                                            .child(lbl)
                                    }),
                                ),
                            )
                            .child(
                                div()
                                    .id("clear-history-btn")
                                    .px_3()
                                    .py(px(5.0))
                                    .rounded_lg()
                                    .bg(theme::bg_elevated())
                                    .text_xs()
                                    .text_color(theme::text_muted())
                                    .cursor_pointer()
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        let st = this.state.clone();
                                        st.rt.clone().spawn(async move {
                                            actions::clear_transfer_history(&st).await;
                                        });
                                        cx.notify();
                                    }))
                                    .child("Clear History"),
                            ),
                    )
                    .when(transfer_rows.is_empty(), |el| {
                        el.child(
                            div()
                                .text_xs()
                                .text_color(theme::text_faint())
                                .child("No items in this tab yet."),
                        )
                    })
                    .children(transfer_rows),
            )
    }

    fn render_settings_tab(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let s = self.snap.settings.clone();
        let ss_active = self.snap.self_share.active;
        let ss_url = self.snap.self_share.url.clone();

        div()
            .flex()
            .flex_col()
            .gap_4()
            .child(
                div()
                    .w_full()
                    .p_4()
                    .rounded_xl()
                    .bg(theme::bg_card())
                    .border_1()
                    .border_color(theme::border_subtle())
                    .flex()
                    .flex_col()
                    .gap_3()
                    .child(div().text_sm().font_weight(FontWeight::BOLD).child("Device Identity & File Drop Settings"))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .gap_2()
                            .child(div().flex_1().child(self.render_input_box(
                                "device-name-in",
                                ActiveInput::DeviceName,
                                &self.device_name_draft,
                                "Device Name",
                                cx,
                            )))
                            .child(
                                div()
                                    .id("save-device-name")
                                    .px_4()
                                    .py_2()
                                    .rounded_lg()
                                    .bg(theme::emerald())
                                    .text_xs()
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(theme::bg_app())
                                    .cursor_pointer()
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        let mut updated = this.snap.settings.clone();
                                        updated.device_name = this.device_name_draft.trim().to_string();
                                        let st = this.state.clone();
                                        st.rt.clone().spawn(async move {
                                            let _ = actions::update_settings(&st, updated).await;
                                            st.emit_ui(UiEvent::Toast {
                                                message: "Device name saved!".to_string(),
                                                is_error: false,
                                            });
                                        });
                                        cx.notify();
                                    }))
                                    .child("Save Name"),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(theme::text_muted())
                                    .child(format!("Receive Folder: {}", self.snap.effective_drops_folder)),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .gap_2()
                                    .child(
                                        div()
                                            .id("choose-recv-dir")
                                            .px_3()
                                            .py(px(5.0))
                                            .rounded_lg()
                                            .bg(theme::bg_elevated())
                                            .border_1()
                                            .border_color(theme::border_subtle())
                                            .text_xs()
                                            .cursor_pointer()
                                            .on_click(cx.listener(|this, _, _, _| {
                                                let st = this.state.clone();
                                                let mut updated = this.snap.settings.clone();
                                                st.rt.clone().spawn_blocking(move || {
                                                    if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                                                        updated.receive_folder = Some(dir.to_string_lossy().to_string());
                                                        let st2 = st.clone();
                                                        st.rt.clone().spawn(async move {
                                                            let _ = actions::update_settings(&st2, updated).await;
                                                        });
                                                    }
                                                });
                                            }))
                                            .child("Change Folder"),
                                    )
                                    .child(
                                        div()
                                            .id("reset-recv-dir")
                                            .px_3()
                                            .py(px(5.0))
                                            .rounded_lg()
                                            .bg(theme::bg_elevated())
                                            .text_xs()
                                            .text_color(theme::text_muted())
                                            .cursor_pointer()
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                let mut updated = this.snap.settings.clone();
                                                updated.receive_folder = None;
                                                let st = this.state.clone();
                                                st.rt.clone().spawn(async move {
                                                    let _ = actions::update_settings(&st, updated).await;
                                                });
                                                this.show_toast("Reset receive folder to default.", false, cx);
                                            }))
                                            .child("Reset Default"),
                                    ),
                            ),
                    )
                    .child(
                        div().flex().flex_row().gap_2().items_center().child(
                            div().text_xs().text_color(theme::text_muted()).child("Receive Policy:"),
                        ).children(
                            [
                                ("always_ask", "Always Ask"),
                                ("auto_trusted", "Auto Trusted"),
                                ("auto_all", "Auto Accept All"),
                            ]
                            .into_iter()
                            .map(|(val, lbl)| {
                                let active = s.receive_policy == val;
                                let mut upd = s.clone();
                                upd.receive_policy = val.to_string();
                                div()
                                    .id(SharedString::from(format!("pol-{}", val)))
                                    .px_3()
                                    .py(px(5.0))
                                    .rounded_lg()
                                    .bg(if active { theme::emerald_bg() } else { theme::bg_input() })
                                    .border_1()
                                    .border_color(if active { theme::emerald() } else { theme::border_subtle() })
                                    .text_xs()
                                    .cursor_pointer()
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        let st = this.state.clone();
                                        let u: AppSettings = upd.clone();
                                        st.rt.clone().spawn(async move {
                                            let _ = actions::update_settings(&st, u).await;
                                        });
                                        cx.notify();
                                    }))
                                    .child(lbl)
                            }),
                        ),
                    ),
            )
            .child(
                div()
                    .w_full()
                    .p_4()
                    .rounded_xl()
                    .bg(theme::bg_card())
                    .border_1()
                    .border_color(theme::border_subtle())
                    .flex()
                    .flex_col()
                    .gap_3()
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .child(div().text_sm().font_weight(FontWeight::BOLD).child("Send App to Nearby Devices (0 B Internet)"))
                                    .child(div().text_xs().text_color(theme::text_muted()).child("Starts a local HTTP download server (auto-opens Windows Firewall TCP 45458 even as a Wi-Fi client).")),
                            )
                            .child(
                                div()
                                    .id("self-share-toggle")
                                    .px_4()
                                    .py_2()
                                    .rounded_lg()
                                    .bg(if ss_active { theme::rose() } else { theme::emerald() })
                                    .text_xs()
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(theme::bg_app())
                                    .cursor_pointer()
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        let active = this.snap.self_share.active;
                                        let st = this.state.clone();
                                        st.rt.clone().spawn(async move {
                                            let res = if active {
                                                actions::stop_self_share(&st).await
                                            } else {
                                                actions::start_self_share(&st).await
                                            };
                                            match res {
                                                Ok(st_out) => st.emit_ui(UiEvent::Toast {
                                                    message: if st_out.active {
                                                        format!("Self-Share live at {} (Firewall port 45458 opened)", st_out.url)
                                                    } else {
                                                        "Self-Share server stopped.".to_string()
                                                    },
                                                    is_error: false,
                                                }),
                                                Err(e) => st.emit_ui(UiEvent::Toast {
                                                    message: format!("Self-Share error: {}", e),
                                                    is_error: true,
                                                }),
                                            }
                                        });
                                        cx.notify();
                                    }))
                                    .child(if ss_active { "Stop Server" } else { "Start Self-Share QR" }),
                            ),
                    )
                    .when(ss_active, |el| {
                        let url_copy = ss_url.clone();
                        el.child(
                            div()
                                .p_3()
                                .rounded_xl()
                                .bg(theme::bg_input())
                                .border_1()
                                .border_color(theme::emerald())
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap_4()
                                .child(qr::render_qr_code(&ss_url))
                                .child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .gap_2()
                                        .child(
                                            div()
                                                .text_sm()
                                                .font_weight(FontWeight::BOLD)
                                                .text_color(theme::emerald_bright())
                                                .child(ss_url.clone()),
                                        )
                                        .child(
                                            div()
                                                .text_xs()
                                                .text_color(theme::text_muted())
                                                .child("Scan this QR code or type the address on any PC/phone on the same Wi-Fi to download LanGuard.exe."),
                                        )
                                        .child(
                                            div()
                                                .id("copy-ss-url")
                                                .px_3()
                                                .py(px(6.0))
                                                .rounded_lg()
                                                .bg(theme::emerald_bg())
                                                .border_1()
                                                .border_color(theme::emerald())
                                                .text_xs()
                                                .text_color(theme::emerald_bright())
                                                .cursor_pointer()
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    cx.write_to_clipboard(ClipboardItem::new_string(url_copy.clone()));
                                                    this.show_toast("Self-Share URL copied!", false, cx);
                                                }))
                                                .child("Copy URL"),
                                        ),
                                ),
                        )
                    }),
            )
            .child(
                div()
                    .w_full()
                    .p_4()
                    .rounded_xl()
                    .bg(theme::bg_card())
                    .border_1()
                    .border_color(theme::border_subtle())
                    .flex()
                    .flex_col()
                    .gap_3()
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(2.0))
                                    .child(
                                        div()
                                            .text_sm()
                                            .font_weight(FontWeight::BOLD)
                                            .child(format!(
                                                "App Version & GitHub Auto-Updater (v{})",
                                                crate::updater::APP_VERSION
                                            )),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(theme::text_muted())
                                            .child(
                                                self.snap
                                                    .update
                                                    .error
                                                    .clone()
                                                    .or_else(|| self.snap.update.status_msg.clone())
                                                    .unwrap_or_else(|| {
                                                        "Checks GitHub Releases (tammam2/LanGuard) and auto-installs updates."
                                                            .to_string()
                                                    }),
                                            ),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .gap_2()
                                    .child(
                                        div()
                                            .id("check-updates-btn")
                                            .px_3()
                                            .py_2()
                                            .rounded_lg()
                                            .bg(theme::bg_elevated())
                                            .border_1()
                                            .border_color(theme::border_subtle())
                                            .text_xs()
                                            .text_color(theme::text_primary())
                                            .cursor_pointer()
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                let st = this.state.clone();
                                                st.rt.clone().spawn(async move {
                                                    let _ = actions::check_for_updates(&st, false).await;
                                                });
                                                this.show_toast("Checking GitHub for updates...", false, cx);
                                            }))
                                            .child(if self.snap.update.checking {
                                                "Checking..."
                                            } else {
                                                "Check for Updates"
                                            }),
                                    )
                                    .when_some(self.snap.update.available.clone(), |el, info| {
                                        let downloading = self.snap.update.downloading;
                                        let pct = self.snap.update.progress_pct;
                                        el.child(
                                            div()
                                                .id("settings-install-update-btn")
                                                .px_3()
                                                .py_2()
                                                .rounded_lg()
                                                .bg(theme::emerald())
                                                .text_xs()
                                                .font_weight(FontWeight::BOLD)
                                                .text_color(theme::bg_app())
                                                .cursor_pointer()
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    if this.snap.update.downloading {
                                                        return;
                                                    }
                                                    let st = this.state.clone();
                                                    st.rt.clone().spawn(async move {
                                                        if let Err(e) = actions::download_and_install_update(&st).await {
                                                            st.emit_ui(UiEvent::Toast {
                                                                message: format!("Update failed: {}", e),
                                                                is_error: true,
                                                            });
                                                        }
                                                    });
                                                    this.show_toast("Downloading update...", false, cx);
                                                }))
                                                .child(if downloading {
                                                    format!("Downloading {}%...", pct)
                                                } else {
                                                    format!("Update to v{}", info.version)
                                                }),
                                        )
                                    }),
                            ),
                    ),
            )
    }

    fn render_update_banner(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(info) = self.snap.update.available.clone() else {
            return div();
        };
        let downloading = self.snap.update.downloading;
        let pct = self.snap.update.progress_pct;
        div()
            .w_full()
            .mb_3()
            .p_3()
            .rounded_xl()
            .bg(theme::cyan_bg())
            .border_1()
            .border_color(theme::cyan())
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::BOLD)
                            .text_color(theme::text_primary())
                            .child(format!(
                                "New LanGuard Update Available: v{} (current v{})",
                                info.version,
                                crate::updater::APP_VERSION
                            )),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(theme::text_muted())
                            .child(format!("Asset: {}", info.asset_name)),
                    ),
            )
            .child(
                div()
                    .id("banner-install-update-btn")
                    .px_4()
                    .py_2()
                    .rounded_lg()
                    .bg(theme::emerald())
                    .text_xs()
                    .font_weight(FontWeight::BOLD)
                    .text_color(theme::bg_app())
                    .cursor_pointer()
                    .on_click(cx.listener(|this, _, _, cx| {
                        if this.snap.update.downloading {
                            return;
                        }
                        let st = this.state.clone();
                        st.rt.clone().spawn(async move {
                            if let Err(e) = actions::download_and_install_update(&st).await {
                                st.emit_ui(UiEvent::Toast {
                                    message: format!("Update failed: {}", e),
                                    is_error: true,
                                });
                            }
                        });
                        this.show_toast("Downloading update from GitHub...", false, cx);
                    }))
                    .child(if downloading {
                        format!("Updating {}%...", pct)
                    } else {
                        "Download & Update Now".to_string()
                    }),
            )
    }

    fn render_footer(&self) -> impl IntoElement {
        div()
            .w_full()
            .px_4()
            .py_2()
            .bg(theme::bg_sidebar())
            .border_t_1()
            .border_color(theme::border_subtle())
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .text_xs()
            .child(
                div()
                    .flex()
                    .flex_row()
                    .gap_4()
                    .child(
                        div()
                            .text_color(theme::emerald_bright())
                            .child(format!(
                                "{} ↓ {}",
                                self.snap
                                    .traffic
                                    .monitored_adapter
                                    .as_deref()
                                    .unwrap_or("NIC"),
                                theme::format_speed(self.snap.traffic.rx_bytes_per_sec)
                            )),
                    )
                    .child(
                        div()
                            .text_color(theme::cyan())
                            .child(format!(
                                "↑ {}",
                                theme::format_speed(self.snap.traffic.tx_bytes_per_sec)
                            )),
                    )
                    .when(self.snap.traffic.active_transfer_bps > 0, |el| {
                        el.child(
                            div()
                                .text_color(theme::amber())
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(format!(
                                    "Drop: {}",
                                    theme::format_speed(self.snap.traffic.active_transfer_bps)
                                )),
                        )
                    })
                    .child(
                        div()
                            .text_color(theme::rose())
                            .child(format!("Blocked Leaks: {}", self.snap.traffic.total_blocked_attempts)),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .gap_3()
                    .items_center()
                    .child(
                        div()
                            .text_color(theme::emerald_bright())
                            .child("● Dead-Man's Switch: Armed"),
                    )
                    .child(
                        div()
                            .text_color(theme::text_faint())
                            .child("by Tammam Jahjah"),
                    )
                    .child(
                        div()
                            .text_color(theme::text_muted())
                            .child(format!("v{} GPUI", crate::updater::APP_VERSION)),
                    ),
            )
    }
}

impl Render for LanGuardView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let body = match self.tab {
            NavTab::Lobby => self.render_lobby_tab(cx).into_any_element(),
            NavTab::SmartAuth => self.render_smart_auth_tab(cx).into_any_element(),
            NavTab::LanFixer => self.render_lan_fixer_tab(cx).into_any_element(),
            NavTab::FileDrop => self.render_file_drop_tab(cx).into_any_element(),
            NavTab::Settings => self.render_settings_tab(cx).into_any_element(),
        };

        div()
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(Self::handle_key_down))
            .on_drop(cx.listener(|this, dropped: &ExternalPaths, _window, cx| {
                let paths: Vec<String> = dropped
                    .paths()
                    .iter()
                    .map(|p| p.to_string_lossy().to_string())
                    .collect();
                this.add_to_queue(paths, true, cx);
            }))
            .drag_over::<ExternalPaths>(|style, _, _, _| {
                style.border_2().border_color(theme::emerald())
            })
            .size_full()
            .bg(theme::bg_app())
            .text_color(theme::text_primary())
            .flex()
            .flex_col()
            .relative()
            .child(self.render_header(cx))
            .child(
                div()
                    .flex_1()
                    .min_h(px(0.0))
                    .flex()
                    .flex_row()
                    .child(self.render_sidebar(cx))
                    .child(
                        div()
                            .id("main-content-scroll")
                            .flex_1()
                            .h_full()
                            .overflow_y_scroll()
                            .p_5()
                            .flex()
                            .flex_col()
                            .child(self.render_update_banner(cx))
                            .child(self.render_pending_banner(cx))
                            .child(body),
                    ),
            )
            .child(self.render_footer())
            .when_some(self.toast.clone(), |el, (msg, is_err, _)| {
                el.child(
                    div()
                        .absolute()
                        .bottom(px(44.0))
                        .right(px(20.0))
                        .max_w(px(520.0))
                        .px_4()
                        .py_2()
                        .rounded_xl()
                        .bg(if is_err { theme::rose_bg() } else { theme::emerald_bg() })
                        .border_1()
                        .border_color(if is_err { theme::rose() } else { theme::emerald() })
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(if is_err { theme::rose() } else { theme::emerald_bright() })
                        .child(msg),
                )
            })
    }
}
