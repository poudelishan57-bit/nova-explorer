//! Top navigation bar: sidebar toggle, back/forward/up/refresh (live since
//! Phase 2), breadcrumb address bar with edit mode, search field, new tab
//! and theme switch.

use crate::{
    app::{NovaApp, TogglePreview, ToggleSplit, state::ViewMode},
    navigation::breadcrumb_segments,
    ui::{button::tool_button, icons::icon, theme::Theme},
};
use gpui::{Stateful, div, Context, Div, prelude::*, px};
use std::path::PathBuf;

/// Breadcrumbs beyond this many segments collapse into a leading `…`.
const MAX_CRUMBS: usize = 7;

pub fn render(app: &mut NovaApp, cx: &mut Context<NovaApp>) -> Stateful<Div> {
    let theme = app.theme();
    let sidebar_active = !app.state.settings.sidebar_collapsed;
    let theme_icon = match app.state.settings.theme_mode {
        crate::settings::ThemeMode::Light => "sun",
        _ => "moon",
    };

    let history = &app.state.active_tab().history;
    let can_back = history.can_go_back();
    let can_forward = history.can_go_forward();
    let can_up = history
        .current()
        .parent()
        .is_some_and(|p| !p.as_os_str().is_empty());

    div()
        .id("toolbar")
        .h(px(48.))
        .flex()
        .items_center()
        .px_2()
        .gap_1()
        .flex_shrink_0()
        .bg(theme.chrome_bg)
        .border_b_1()
        .border_color(theme.border)
        .child(tool_button(
            cx,
            "toggle-sidebar",
            "menu",
            &theme,
            false,
            sidebar_active,
            |this, window, cx| this.toggle_sidebar(window, cx),
        ))
        .child(tool_button(
            cx,
            "nav-back",
            "chevron-left",
            &theme,
            !can_back,
            false,
            |this, window, cx| this.go_back(window, cx),
        ))
        .child(tool_button(
            cx,
            "nav-forward",
            "chevron-right",
            &theme,
            !can_forward,
            false,
            |this, window, cx| this.go_forward(window, cx),
        ))
        .child(tool_button(
            cx,
            "nav-up",
            "chevron-up",
            &theme,
            !can_up,
            false,
            |this, window, cx| this.go_up(window, cx),
        ))
        .child(tool_button(
            cx,
            "nav-refresh",
            "refresh",
            &theme,
            false,
            false,
            |this, window, cx| this.refresh(window, cx),
        ))
        .child(
            div()
                .id("toolbar-separator")
                .w(px(1.))
                .h(px(22.))
                .bg(theme.border)
                .flex_shrink_0()
                .mx_1(),
        )
        .child(address_field(app, cx, &theme))
        .child(search_field(app, cx, &theme))
        .child(
            div()
                .id("toolbar-separator")
                .w(px(1.))
                .h(px(22.))
                .bg(theme.border)
                .flex_shrink_0()
                .mx_1(),
        )
        // Phase 4: view modes, preview pane, dual pane.
        .child(tool_button(
            cx,
            "view-details",
            "list",
            &theme,
            false,
            app.state.view_mode == ViewMode::Details,
            |this, _window, cx| this.set_view_mode(ViewMode::Details, cx),
        ))
        .child(tool_button(
            cx,
            "view-grid",
            "grid",
            &theme,
            false,
            app.state.view_mode == ViewMode::Grid,
            |this, _window, cx| this.set_view_mode(ViewMode::Grid, cx),
        ))
        .child(tool_button(
            cx,
            "toggle-preview",
            "eye",
            &theme,
            false,
            app.state.preview.open,
            |this, window, cx| this.action_toggle_preview(&TogglePreview, window, cx),
        ))
        .child(tool_button(
            cx,
            "toggle-split",
            "split",
            &theme,
            false,
            app.state.split,
            |this, window, cx| this.action_toggle_split(&ToggleSplit, window, cx),
        ))
        .child(tool_button(
            cx,
            "new-tab",
            "plus",
            &theme,
            false,
            false,
            |this, window, cx| this.new_tab(window, cx),
        ))
        .child(tool_button(
            cx,
            "theme-toggle",
            theme_icon,
            &theme,
            false,
            false,
            |this, window, cx| this.cycle_theme(window, cx),
        ))
}

/// Address bar: breadcrumb segments by default; the editable text field in
/// edit mode (Ctrl+L or the pencil button). The pencil always stays visible
/// so edit mode can be left again.
fn address_field(app: &mut NovaApp, cx: &mut Context<NovaApp>, theme: &Theme) -> Stateful<Div> {
    let editing = app.state.address_editing;

    let mut field = div()
        .id("address-field")
        .flex_1()
        .min_w(px(120.))
        .h(px(30.))
        .flex()
        .items_center()
        .gap_1()
        .px_2()
        .rounded(px(6.))
        .bg(theme.input_bg)
        .border_1()
        .border_color(theme.border)
        .child(icon("folder", 14., theme.text_muted));

    if editing {
        field = field.child(
            div()
                .id("address-input-wrap")
                .flex_1()
                .min_w(px(0.))
                .child(app.address_input.clone()),
        );
    } else {
        field = field.child(breadcrumbs(app, cx, theme));
    }

    field.child(edit_button(app, cx, theme))
}

fn breadcrumbs(app: &mut NovaApp, cx: &mut Context<NovaApp>, theme: &Theme) -> Stateful<Div> {
    let path = PathBuf::from(&app.state.current_path);
    let labels = breadcrumb_segments(&path);
    // Ancestors give the native path for each label: root first.
    let mut targets: Vec<PathBuf> = path.ancestors().map(|p| p.to_path_buf()).collect();
    targets.reverse();
    // Defensive: keep label/target pairs aligned even for odd inputs.
    while targets.len() < labels.len() {
        targets.push(path.clone());
    }

    let elide = labels.len().saturating_sub(MAX_CRUMBS);
    let mut row = div()
        .id("breadcrumbs")
        .flex_1()
        .min_w(px(0.))
        .flex()
        .items_center()
        .overflow_hidden();

    if elide > 0 {
        row = row.child(
            div()
                .id("crumb-elide")
                .flex_shrink_0()
                .px_1()
                .rounded(px(4.))
                .text_size(px(13.))
                .text_color(theme.text_muted)
                .child("…"),
        );
    }

    for (i, (label, target)) in labels
        .iter()
        .enumerate()
        .skip(elide)
        .map(|(i, label)| (i, (label, targets[i].clone())))
    {
        if i > elide {
            row = row.child(
                div()
                    .id(format!("crumb-sep-{i}"))
                    .flex_shrink_0()
                    .px(px(2.))
                    .text_color(theme.text_muted)
                    .child(icon("chevron-right", 11., theme.text_muted)),
            );
        }
        let is_last = i == labels.len() - 1;
        let color = if is_last { theme.text } else { theme.text_secondary };
        let hover_bg = theme.hover;
        let target_for_click = target.clone();
        let label_for_click = label.clone();
        row = row.child(
            div()
                .id(format!("crumb-{i}"))
                .flex_shrink_0()
                .max_w(px(220.))
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .px_1()
                .py(px(2.))
                .rounded(px(4.))
                .text_size(px(13.))
                .text_color(color)
                .cursor(gpui::CursorStyle::PointingHand)
                .hover(move |style| style.bg(hover_bg))
                .child(label_for_click)
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.navigate_to(target_for_click.clone(), true, window, cx);
                })),
        );
    }
    row
}

fn edit_button(app: &mut NovaApp, cx: &mut Context<NovaApp>, theme: &Theme) -> Stateful<Div> {
    let editing = app.state.address_editing;
    let hover_bg = theme.hover;
    let color = if editing { theme.accent } else { theme.text_muted };

    let mut button = div()
        .id("address-edit")
        .w(px(22.))
        .h(px(22.))
        .flex_shrink_0()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(4.))
        .text_color(color)
        .cursor(gpui::CursorStyle::PointingHand)
        .hover(move |style| style.bg(hover_bg))
        .child(icon("edit", 14., color));
    if editing {
        button = button.bg(theme.accent_soft);
    }
    button.on_click(cx.listener(|this, _, window, cx| {
        this.toggle_address_edit(window, cx);
    }))
}

fn search_field(app: &mut NovaApp, _cx: &mut Context<NovaApp>, theme: &Theme) -> Stateful<Div> {
    div()
        .id("search-field")
        .w(px(210.))
        .h(px(30.))
        .flex()
        .flex_shrink_0()
        .items_center()
        .gap_2()
        .px_2()
        .rounded(px(6.))
        .bg(theme.input_bg)
        .border_1()
        .border_color(theme.border)
        .child(icon("search", 14., theme.text_muted))
        .child(app.search_input.clone())
}
