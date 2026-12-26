use gpui::{div, prelude::*, px, rgb, IntoElement};
use qrcode::{Color, QrCode};

/// Renders a crisp native GPU-drawn QR code matrix directly in GPUI.
pub fn render_qr_code(data: &str) -> impl IntoElement {
    let code = match QrCode::new(data.as_bytes()) {
        Ok(c) => c,
        Err(_) => {
            return div()
                .p_3()
                .rounded_lg()
                .bg(rgb(0x111827))
                .text_xs()
                .text_color(rgb(0x94a3b8))
                .child("QR unavailable");
        }
    };

    let width = code.width();
    let colors = code.to_colors();
    let cell = if width > 33 { px(4.0) } else { px(5.0) };

    let mut rows = Vec::with_capacity(width);
    for y in 0..width {
        let mut row = div().flex().flex_row();
        for x in 0..width {
            let dark = colors[y * width + x] == Color::Dark;
            row = row.child(
                div()
                    .w(cell)
                    .h(cell)
                    .bg(if dark { rgb(0x090d16) } else { rgb(0xffffff) }),
            );
        }
        rows.push(row);
    }

    div()
        .p_3()
        .rounded_xl()
        .bg(rgb(0xffffff))
        .flex()
        .flex_col()
        .children(rows)
}
