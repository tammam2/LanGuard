use crate::actions;
use crate::models::PendingIncomingTransfer;
use crate::state::AppState;
use crate::ui::theme;
use gpui::{div, prelude::*, px, Context, Window};
use std::time::Duration;

/// Compact always-on-top bottom-right GPUI popup window for incoming LAN transfers
/// when the main LanGuard window is unfocused or minimized.
pub struct NotifyPopupView {
    state: AppState,
    pending: Vec<PendingIncomingTransfer>,
}

impl NotifyPopupView {
    pub fn new(state: AppState, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let initial = state.rt.block_on(async {
            state.inner.read().await.pending_incoming.clone()
        });
        let st_poll = state.clone();
        cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(500))
                    .await;
                let list = st_poll.rt.block_on(async {
                    st_poll.inner.read().await.pending_incoming.clone()
                });
                let res = this.update_in(cx, |this, window, cx| {
                    if list.is_empty() {
                        window.remove_window();
                        return;
                    }
                    this.pending = list;
                    cx.notify();
                });
                if res.is_err() {
                    break;
                }
            }
        })
        .detach();

        Self {
            state,
            pending: initial,
        }
    }

    fn respond(&mut self, transfer_id: String, accept: bool, trust_5min: bool, window: &mut Window, cx: &mut Context<Self>) {
        let st = self.state.clone();
        let tid = transfer_id.clone();
        st.rt.clone().spawn(async move {
            actions::respond_incoming_transfer(&st, tid, accept, trust_5min).await;
        });
        self.pending.retain(|p| p.transfer_id != transfer_id);
        if self.pending.is_empty() {
            window.remove_window();
        } else {
            cx.notify();
        }
    }
}

impl Render for NotifyPopupView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(item) = self.pending.first().cloned() else {
            return div().size_full().bg(theme::bg_card());
        };

        let id_allow = item.transfer_id.clone();
        let id_trust = item.transfer_id.clone();
        let id_reject = item.transfer_id.clone();

        let kind_label = if let Some(bt) = item.batch_total {
            if bt > 1 {
                format!("Batch of {} items", bt)
            } else if item.is_folder {
                format!("Folder ({} files)", item.file_count)
            } else {
                "File".to_string()
            }
        } else if item.is_folder {
            format!("Folder ({} files)", item.file_count)
        } else {
            "File".to_string()
        };

        div()
            .size_full()
            .bg(theme::bg_card())
            .border_1()
            .border_color(theme::emerald())
            .rounded_xl()
            .p_3()
            .flex()
            .flex_col()
            .justify_between()
            .text_color(theme::text_primary())
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(gpui::FontWeight::BOLD)
                                    .text_color(theme::emerald_bright())
                                    .child("LanGuard Incoming Drop"),
                            )
                            .child(
                                div()
                                    .px_2()
                                    .py(px(2.0))
                                    .rounded_md()
                                    .bg(theme::emerald_bg())
                                    .text_xs()
                                    .text_color(theme::emerald_bright())
                                    .child(kind_label),
                            ),
                    )
                    .child(
                        div()
                            .text_sm()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .child(format!("{} ({})", item.sender_name, item.sender_ip)),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(theme::text_muted())
                            .child(format!(
                                "{} • {}",
                                item.filename,
                                theme::format_bytes(item.total_bytes)
                            )),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .gap_2()
                    .pt_2()
                    .child(
                        div()
                            .id("popup-allow")
                            .flex_1()
                            .py_2()
                            .rounded_lg()
                            .bg(theme::emerald())
                            .text_color(theme::bg_app())
                            .text_xs()
                            .font_weight(gpui::FontWeight::BOLD)
                            .flex()
                            .justify_center()
                            .cursor_pointer()
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.respond(id_allow.clone(), true, false, window, cx);
                            }))
                            .child("Allow"),
                    )
                    .child(
                        div()
                            .id("popup-trust")
                            .flex_1()
                            .py_2()
                            .rounded_lg()
                            .bg(theme::cyan_bg())
                            .border_1()
                            .border_color(theme::cyan())
                            .text_color(theme::text_primary())
                            .text_xs()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .flex()
                            .justify_center()
                            .cursor_pointer()
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.respond(id_trust.clone(), true, true, window, cx);
                            }))
                            .child("Allow 5m"),
                    )
                    .child(
                        div()
                            .id("popup-reject")
                            .px_3()
                            .py_2()
                            .rounded_lg()
                            .bg(theme::rose_bg())
                            .border_1()
                            .border_color(theme::rose())
                            .text_color(theme::rose())
                            .text_xs()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .flex()
                            .justify_center()
                            .cursor_pointer()
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.respond(id_reject.clone(), false, false, window, cx);
                            }))
                            .child("Reject"),
                    ),
            )
    }
}
