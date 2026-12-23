//! Shared toolbar/sidebar button with hover, pressed, active and disabled
//! states.

use crate::{
    app::NovaApp,
    ui::{icons::icon, theme::Theme},
};
use gpui::{Stateful, Div, div, Context, CursorStyle, Window, prelude::*, px};

/// Build a square icon button (32×32 by default).
///
/// * `disabled` — muted color, no hover, no click handling.
/// * `active`   — accent-tinted background (e.g. the sidebar toggle).
pub fn tool_button(
    cx: &mut Context<NovaApp>,
    id: &'static str,
    icon_name: &str,
    theme: &Theme,
    disabled: bool,
    active: bool,
    on_click: impl Fn(&mut NovaApp, &mut Window, &mut Context<NovaApp>) + 'static,
) -> Stateful<Div> {
    let color = if disabled {
        theme.text_muted
    } else if active {
        theme.accent
    } else {
        theme.text_secondary
    };
    let hover_bg = theme.hover;
    let active_bg = theme.accent_soft;

    let mut button = div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .w(px(32.))
        .h(px(32.))
        .rounded(px(6.))
        .flex_shrink_0()
        .text_color(color)
        .child(icon(icon_name, 16., color));

    if active {
        button = button.bg(active_bg);
    }

    if disabled {
        button = button.cursor(CursorStyle::Arrow);
    } else {
        button = button
            .cursor(CursorStyle::PointingHand)
            .hover(move |style| style.bg(hover_bg))
            .on_click(cx.listener(move |this, _event, window, cx| {
                on_click(this, window, cx)
            }));
    }

    button
}
