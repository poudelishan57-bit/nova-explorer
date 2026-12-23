//! Browser-style tab strip: open, close, switch — plus Phase 4 behaviour:
//! middle-click close, pinned (icon-only) tabs, drag-to-reorder and a
//! right-click tab menu (pin / close / close others).
//!
//! Tabs use fixed widths (140px normal, 46px pinned) so the drag-reorder
//! math can map the cursor to a tab index without measuring text.

use crate::{
    app::NovaApp,
    ui::{icons::icon, theme::Theme},
};
use gpui::{
    Context, Div, DragMoveEvent, FontWeight, Stateful, div, prelude::*, px,
};
const TAB_W: f32 = 140.;
const PINNED_W: f32 = 46.;
/// Left padding of the strip (`px_2`) — first tab starts here.
const STRIP_PAD: f32 = 8.;
/// Gap between tabs (`gap_1`).
const TAB_GAP: f32 = 4.;

/// Data dragged when reordering tabs.
struct TabDrag {
    title: String,
    bg: gpui::Hsla,
    fg: gpui::Hsla,
    border: gpui::Hsla,
}

/// Ghost element shown under the cursor while a tab is dragged.
struct TabGhost {
    title: String,
    x: f32,
    y: f32,
    bg: gpui::Hsla,
    fg: gpui::Hsla,
    border: gpui::Hsla,
}

impl gpui::Render for TabGhost {
    fn render(&mut self, _window: &mut gpui::Window, _cx: &mut gpui::Context<Self>) -> impl IntoElement {
        div()
            .id("tab-ghost")
            .absolute()
            .left(px(self.x))
            .top(px(self.y))
            .px_2()
            .py_1()
            .rounded(px(6.))
            .bg(self.bg)
            .border_1()
            .border_color(self.border)
            .text_size(px(12.))
            .text_color(self.fg)
            .child(self.title.clone())
    }
}

pub fn render(app: &mut NovaApp, cx: &mut Context<NovaApp>) -> Stateful<Div> {
    let theme = app.theme();
    let active_id = app.state.active_tab().id;
    let hovered_id = app.state.hovered_tab_id;

    let tabs = app
        .state
        .active_pane_tabs()
        .iter()
        .map(|tab| {
            tab_row(
                tab.id,
                &tab.title,
                tab.pinned,
                tab.id == active_id,
                hovered_id,
                &theme,
                cx,
            )
        })
        .collect::<Vec<_>>();

    div()
        .id("tabstrip")
        .h(px(40.))
        .flex()
        .items_center()
        .px_2()
        .gap_1()
        .flex_shrink_0()
        .overflow_hidden()
        .bg(theme.chrome_bg)
        .border_b_1()
        .border_color(theme.border)
        .children(tabs)
        .child(
            div()
                .id("tabstrip-new")
                .w(px(26.))
                .h(px(26.))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(6.))
                .flex_shrink_0()
                .text_color(theme.text_secondary)
                .cursor(gpui::CursorStyle::PointingHand)
                .hover({
                    let hover_bg = theme.hover;
                    move |style| style.bg(hover_bg)
                })
                .child(icon("plus", 14., theme.text_secondary))
                .on_click(cx.listener(|this, _event, window, cx| {
                    this.new_tab(window, cx)
                })),
        )
}

#[allow(clippy::too_many_arguments)]
fn tab_row(
    id: usize,
    title: &str,
    pinned: bool,
    is_active: bool,
    hovered_id: Option<usize>,
    theme: &Theme,
    cx: &mut Context<NovaApp>,
) -> Stateful<Div> {
    let show_close = (is_active || hovered_id == Some(id)) && !pinned;
    let hover_bg = theme.hover;
    let width = tab_width(pinned);

    let mut tab = div()
        .id(format!("tab-{id}"))
        .h(px(30.))
        .w(px(width))
        .px_2()
        .gap_2()
        .flex()
        .items_center()
        .rounded(px(6.))
        .flex_shrink_0()
        .text_size(px(13.));

    if is_active {
        tab = tab
            .bg(theme.surface)
            .text_color(theme.text)
            .font_weight(FontWeight::MEDIUM);
    } else {
        tab = tab
            .text_color(theme.text_secondary)
            .hover(move |style| style.bg(hover_bg));
    }

    tab = tab.child(icon(
        "folder",
        14.,
        if is_active { theme.accent } else { theme.text_secondary },
    ));

    if !pinned {
        tab = tab.child(
            div()
                .flex_1()
                .min_w(px(0.))
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .child(title.to_string()),
        );
    }

    if show_close {
        let close_bg = theme.hover;
        tab = tab.child(
            div()
                .id(format!("tab-close-{id}"))
                .w(px(16.))
                .h(px(16.))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(4.))
                .flex_shrink_0()
                .text_color(theme.text_muted)
                .cursor(gpui::CursorStyle::PointingHand)
                .hover(move |style| style.bg(close_bg))
                .child(icon("close", 10., theme.text_muted))
                .on_click(cx.listener(move |this, _event, window, cx| {
                    this.close_tab(id, window, cx)
                })),
        );
    }

    // Middle-click closes the tab (browser convention).
    tab = tab.on_mouse_down(
        gpui::MouseButton::Middle,
        cx.listener(move |this, _, window, cx| {
            this.close_tab(id, window, cx);
        }),
    );

    // Right-click opens the tab menu (pin / close / close others).
    tab = tab.on_mouse_down(
        gpui::MouseButton::Right,
        cx.listener(move |this, event: &gpui::MouseDownEvent, _, cx| {
            cx.stop_propagation();
            let x = event.position.x.into();
            let y = event.position.y.into();
            this.open_tab_menu(id, x, y, cx);
        }),
    );

    // Drag to reorder within the strip.
    let drag_title = title.to_string();
    let drag_bg = theme.surface;
    let drag_fg = theme.text;
    let drag_border = theme.border;
    tab = tab.on_drag(
        TabDrag {
            title: drag_title,
            bg: drag_bg,
            fg: drag_fg,
            border: drag_border,
        },
        move |data, offset, _, cx| {
            cx.new(|_| TabGhost {
                title: data.title.clone(),
                x: offset.x.into(),
                y: offset.y.into(),
                bg: data.bg,
                fg: data.fg,
                border: data.border,
            })
        },
    );
    tab = tab.on_drag_move(cx.listener(
        move |this, event: &DragMoveEvent<TabDrag>, _, cx| {
            let x: f32 = event.event.position.x.into();
            let target = tab_index_for(this, x);
            this.state.move_tab(id, target);
            cx.notify();
        },
    ));

    tab.on_click(cx.listener(move |this, _event, window, cx| {
        this.activate_tab(id, window, cx)
    }))
    .on_hover(cx.listener(move |this, is_hovered: &bool, window, cx| {
        this.hover_tab(if *is_hovered { Some(id) } else { None }, window, cx)
    }))
}

/// Map a window-local x coordinate to the tab index it sits on, using the
/// fixed tab widths (returns the last tab when past the end).
/// Fixed rendered width of a tab.
pub fn tab_width(pinned: bool) -> f32 {
    if pinned { PINNED_W } else { TAB_W }
}

/// Pure hit test: which tab owns `x`, given per-tab widths and start
/// positions? A tab owns everything up to its midpoint; positions past the
/// last midpoint return `None`.
pub fn tab_index_at(widths: &[f32], starts: &[f32], x: f32) -> Option<usize> {
    for (i, (&w, &s)) in widths.iter().zip(starts.iter()).enumerate() {
        if x < s + w * 0.5 {
            return Some(i);
        }
    }
    None
}

/// Hit test against the active pane's tabs (clamps to the last tab).
fn tab_index_for(this: &NovaApp, x: f32) -> usize {
    let tabs = this.state.active_pane_tabs();
    let mut widths = Vec::with_capacity(tabs.len());
    let mut starts = Vec::with_capacity(tabs.len());
    let mut cur = STRIP_PAD;
    for tab in tabs.iter() {
        let w = tab_width(tab.pinned);
        starts.push(cur);
        widths.push(w);
        cur += w + TAB_GAP;
    }
    tab_index_at(&widths, &starts, x).unwrap_or(tabs.len().saturating_sub(1))
}
