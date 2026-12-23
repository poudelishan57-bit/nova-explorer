//! Root layout: toolbar, tab strip, body (sidebar + content) and status bar.

use crate::{
    app::{
        state::{DialogKind, MenuState, MenuTarget},
        NovaApp,
    },
    operations::{self, OverwritePolicy},
    ui::{content, sidebar, statusbar, tabstrip, toolbar, theme::Theme},
};
use gpui::{
    Stateful, Div, div, Context, CursorStyle, DragMoveEvent, Focusable, Point, Pixels,
    Render, Window, prelude::*, px,
};

/// Drag payload for the sidebar resize handle.
struct SidebarResize;

/// Invisible overlay rendered while the sidebar is being dragged.
struct ResizePreview {
    position: Point<Pixels>,
}

impl Render for ResizePreview {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        // Follow the pointer so the col-resize cursor stays active.
        div()
            .pl(self.position.x)
            .pt(self.position.y)
            .child(div().size(px(1.)).cursor(CursorStyle::ResizeColumn))
    }
}

pub fn render(app: &mut NovaApp, window: &mut Window, cx: &mut Context<NovaApp>) -> Stateful<Div> {
    let theme = app.theme();
    let collapsed = app.state.settings.sidebar_collapsed;

    div()
        .id("nova-root")
        .size_full()
        .flex()
        .flex_col()
        .track_focus(&app.focus_handle(cx))
        .key_context("NovaApp")
        .bg(theme.content_bg)
        .text_color(theme.text)
        .on_action(cx.listener(NovaApp::action_new_tab))
        .on_action(cx.listener(NovaApp::action_close_tab))
        .on_action(cx.listener(NovaApp::action_quit))
        // Navigation — received wherever focus sits (text fields consume
        // only the keys they bind themselves).
        .on_action(cx.listener(NovaApp::action_back))
        .on_action(cx.listener(NovaApp::action_forward))
        .on_action(cx.listener(NovaApp::action_up))
        .on_action(cx.listener(NovaApp::action_refresh))
        .on_action(cx.listener(NovaApp::action_edit_address))
        // Address/search Enter (text_input::Submit bubbles up from fields).
        .on_action(cx.listener(NovaApp::action_submit))
        // File list keyboard navigation — also reached from the list's own
        // ContentList context when it has focus.
        .on_action(cx.listener(NovaApp::action_move_selection_up))
        .on_action(cx.listener(NovaApp::action_move_selection_down))
        .on_action(cx.listener(NovaApp::action_open_entry))
        // File operations + Escape (menu/dialog/edit-mode handling).
        .on_action(cx.listener(NovaApp::action_escape))
        .on_action(cx.listener(NovaApp::action_cut))
        .on_action(cx.listener(NovaApp::action_copy))
        .on_action(cx.listener(NovaApp::action_paste))
        .on_action(cx.listener(NovaApp::action_delete))
        .on_action(cx.listener(NovaApp::action_permanent_delete))
        .on_action(cx.listener(NovaApp::action_rename))
        .on_action(cx.listener(NovaApp::action_new_folder))
        .on_action(cx.listener(NovaApp::action_open_context_menu))
        .on_action(cx.listener(NovaApp::action_view_details))
        .on_action(cx.listener(NovaApp::action_view_grid))
        .on_action(cx.listener(NovaApp::action_toggle_preview))
        .on_action(cx.listener(NovaApp::action_toggle_split))
        .on_action(cx.listener(NovaApp::action_properties))
        .on_action(cx.listener(NovaApp::action_settings_ui))
        .on_action(cx.listener(NovaApp::action_create_shortcut))
        .on_action(cx.listener(NovaApp::action_extract_all))
        .child(toolbar::render(app, cx))
        .child(tabstrip::render(app, cx))
        .child(
            div()
                .id("body")
                .flex()
                .flex_1()
                .overflow_hidden()
                .child(sidebar::render(app, cx))
                .when(!collapsed, |body| {
                    body.child(
                        div()
                            .id("sidebar-resize")
                            .w(px(5.))
                            .flex_shrink_0()
                            .cursor(CursorStyle::ResizeColumn)
                            .hover(|style| style.bg(theme.accent.opacity(0.55)))
                            .on_drag(SidebarResize, |_, position, _, cx| {
                                cx.new(|_| ResizePreview { position })
                            })
                            .on_drag_move(
                                cx.listener(|this, event: &DragMoveEvent<SidebarResize>, window, cx| {
                                    let x: f32 = event.event.position.x.into();
                                    this.resize_sidebar(x, window, cx);
                                }),
                            ),
                    )
                })
                .child(content::render(app, cx)),
        )
        .child(statusbar::render(app, cx))
        // Modal layers on top of everything: context menu and dialogs.
        .when_some(app.state.menu.clone(), |root, menu| {
            root.child(render_menu(&menu, app, window, cx))
        })
        .when_some(app.state.dialog.clone(), |root, kind| {
            root.child(render_dialog(&kind, app, window, cx))
        })
}

// ------------------------------------------------------------- context menu

fn render_menu(
    state: &MenuState,
    app: &mut NovaApp,
    window: &mut Window,
    cx: &mut Context<NovaApp>,
) -> Stateful<Div> {
    let theme = app.theme();
    let bounds = window.bounds();
    let win_w: f32 = bounds.size.width.into();
    let win_h: f32 = bounds.size.height.into();
    let x = state.x.min(win_w - 220.).max(0.);
    let y = state.y.min(win_h - 440.).max(0.);
    let clipboard_full = app.state.clipboard.is_some();

    let backdrop = div()
        .id("menu-backdrop")
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .on_click(cx.listener(|this, event, _window, cx| {
            // The menu opens on right-button DOWN; its matching UP-click
            // lands on this backdrop, so only LEFT clicks may dismiss it.
            if matches!(
                event,
                gpui::ClickEvent::Mouse(click) if click.down.button == gpui::MouseButton::Left
            ) {
                this.close_menu(cx);
            }
        }));

    let mut panel = div()
        .id("context-menu")
        .absolute()
        .left(px(x))
        .top(px(y))
        .w(px(210.))
        .flex()
        .flex_col()
        .gap(px(2.))
        .p(px(4.))
        .bg(theme.surface)
        .border_1()
        .border_color(theme.border)
        .rounded(px(6.))
        .text_size(px(13.))
        // Swallow clicks so the backdrop below does not close the menu
        // when the user clicks an item's padding.
        .on_click(cx.listener(|_, _, _, cx| {
            cx.stop_propagation();
        }));

    match &state.target {
        MenuTarget::Entry(path) => {
            let open_path = path.clone();
            panel = panel.child(menu_item("Open", &theme, true, cx, move |this, window, cx| {
                this.menu_open(open_path.clone(), window, cx)
            }));
            let cut_path = path.clone();
            panel = panel.child(menu_item("Cut", &theme, true, cx, move |this, window, cx| {
                this.menu_cut(cut_path.clone(), window, cx)
            }));
            let copy_path = path.clone();
            panel = panel.child(menu_item("Copy", &theme, true, cx, move |this, window, cx| {
                this.menu_copy(copy_path.clone(), window, cx)
            }));
            panel = panel.child(menu_item(
                "Paste",
                &theme,
                clipboard_full,
                cx,
                move |this, window, cx| this.menu_paste(window, cx),
            ));
            panel = panel.child(menu_separator(&theme));
            let rename_path = path.clone();
            panel = panel.child(menu_item(
                "Rename…",
                &theme,
                true,
                cx,
                move |this, window, cx| this.menu_rename(rename_path.clone(), window, cx),
            ));
            let delete_path = path.clone();
            panel = panel.child(menu_item(
                "Delete",
                &theme,
                true,
                cx,
                move |this, window, cx| this.menu_delete(delete_path.clone(), window, cx),
            ));
            panel = panel.child(menu_separator(&theme));
            let fav_path = path.clone();
            let is_fav = app.state.cfg.is_favorite(&path);
            panel = panel.child(menu_item(
                if is_fav { "Remove from favorites" } else { "Add to favorites" },
                &theme,
                true,
                cx,
                move |this, window, cx| this.menu_toggle_favorite(fav_path.clone(), window, cx),
            ));
            let sc_path = path.clone();
            panel = panel.child(menu_item(
                "Create shortcut",
                &theme,
                true,
                cx,
                move |this, window, cx| this.menu_create_shortcut(sc_path.clone(), window, cx),
            ));
            let prop_path = path.clone();
            panel = panel.child(menu_item(
                "Properties",
                &theme,
                true,
                cx,
                move |this, window, cx| this.menu_properties(prop_path.clone(), window, cx),
            ));
        }
        MenuTarget::Background => {
            if app.state.archive.is_some() {
                panel = panel.child(menu_item(
                    "Extract all…",
                    &theme,
                    true,
                    cx,
                    move |this, window, cx| this.menu_extract_all(window, cx),
                ));
                panel = panel.child(menu_separator(&theme));
            }
            panel = panel.child(menu_item(
                "Paste",
                &theme,
                clipboard_full,
                cx,
                move |this, window, cx| this.menu_paste(window, cx),
            ));
            panel = panel.child(menu_separator(&theme));
            panel = panel.child(menu_item(
                "New folder",
                &theme,
                true,
                cx,
                move |this, window, cx| this.menu_new_folder(window, cx),
            ));
        }
        MenuTarget::Tab(id) => {
            let id = *id;
            let pinned = app
                .state
                .active_pane_tabs()
                .iter()
                .find(|t| t.id == id)
                .map(|t| t.pinned)
                .unwrap_or(false);
            let can_close_others = app.state.active_pane_tabs().len() > 1;
            panel = panel.child(menu_item(
                if pinned { "Unpin" } else { "Pin" },
                &theme,
                true,
                cx,
                move |this, window, cx| this.menu_tab_pin(id, window, cx),
            ));
            panel = panel.child(menu_separator(&theme));
            panel = panel.child(menu_item(
                "Close",
                &theme,
                true,
                cx,
                move |this, window, cx| this.menu_tab_close(id, window, cx),
            ));
            panel = panel.child(menu_item(
                "Close others",
                &theme,
                can_close_others,
                cx,
                move |this, window, cx| this.menu_tab_close_others(id, window, cx),
            ));
        }
    }

    div()
        .id("menu-layer")
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .child(backdrop)
        .child(panel)
}

fn menu_separator(theme: &Theme) -> Stateful<Div> {
    div()
        .id("menu-sep")
        .h(px(1.))
        .my(px(3.))
        .mx(px(6.))
        .bg(theme.border)
}

fn menu_item(
    label: &str,
    theme: &Theme,
    enabled: bool,
    cx: &mut Context<NovaApp>,
    handler: impl Fn(&mut NovaApp, &mut Window, &mut Context<NovaApp>) + 'static,
) -> Stateful<Div> {
    let hover_bg = theme.hover;
    let mut item = div()
        .id(format!("menu-item-{label}"))
        .flex()
        .items_center()
        .px(px(10.))
        .py(px(6.))
        .rounded(px(4.))
        .text_size(px(13.))
        .cursor(CursorStyle::PointingHand);
    if enabled {
        item = item
            .text_color(theme.text)
            .hover(move |style| style.bg(hover_bg))
            .on_click(cx.listener(move |this, _, window, cx| handler(this, window, cx)));
    } else {
        item = item.text_color(theme.text_muted).opacity(0.55);
    }
    item.child(label.to_string())
}

// ------------------------------------------------------------------ dialogs

fn render_dialog(
    kind: &DialogKind,
    app: &mut NovaApp,
    _window: &mut Window,
    cx: &mut Context<NovaApp>,
) -> Stateful<Div> {
    let backdrop = div()
        .id("dialog-backdrop")
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .bg(gpui::hsla(0., 0., 0., 0.45))
        .on_click(cx.listener(|this, _, window, cx| this.cancel_dialog(window, cx)));

    let layer = div()
        .id("dialog-layer")
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .flex()
        .items_center()
        .justify_center()
        .child(dialog_panel(kind, app, cx));

    div()
        .id("dialog-root")
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .child(backdrop)
        .child(layer)
}

fn dialog_panel(
    kind: &DialogKind,
    app: &mut NovaApp,
    cx: &mut Context<NovaApp>,
) -> Stateful<Div> {
    let theme = app.theme();
    let mut panel = div()
        .id("dialog-panel")
        .w(px(420.))
        .flex()
        .flex_col()
        .gap(px(12.))
        .p(px(20.))
        .bg(theme.surface)
        .border_1()
        .border_color(theme.border)
        .rounded(px(8.))
        .text_size(px(13.))
        .text_color(theme.text)
        .on_click(cx.listener(|_, _, _, cx| {
            cx.stop_propagation();
        }));

    match kind {
        DialogKind::NewFolder => {
            panel = panel
                .child(dialog_title("New folder"))
                .child(app.dialog_input.clone())
                .child(dialog_buttons(
                    &theme,
                    cx,
                    |this, window, cx| this.confirm_dialog(window, cx),
                    "Create",
                    BtnKind::Primary,
                ));
        }
        DialogKind::Rename { .. } => {
            panel = panel
                .child(dialog_title("Rename"))
                .child(app.dialog_input.clone())
                .child(dialog_buttons(
                    &theme,
                    cx,
                    |this, window, cx| this.confirm_dialog(window, cx),
                    "Rename",
                    BtnKind::Primary,
                ));
        }
        DialogKind::ConfirmDelete { .. } => {
            panel = panel
                .child(dialog_title("Delete permanently?"))
                .child(
                    div()
                        .text_color(theme.text_secondary)
                        .child("Shift+Delete bypasses the Recycle Bin. This cannot be undone.".to_string()),
                )
                .child(dialog_buttons(
                    &theme,
                    cx,
                    |this, _, cx| this.delete_confirmed(cx),
                    "Delete",
                    BtnKind::Danger,
                ));
        }
        DialogKind::Properties { .. } => {
            panel = panel.child(dialog_title("Properties"));
            if let Some(ps) = &app.state.properties {
                let info = &ps.info;
                let size_text = if info.is_dir {
                    if ps.measuring {
                        "Calculating…".to_string()
                    } else {
                        let mut text = crate::utils::format_size(info.size);
                        text.push_str(&format!(
                            " ({} files, {} folders)",
                            info.child_files, info.child_dirs
                        ));
                        if !info.measure_complete {
                            text.push_str(" — capped");
                        }
                        text
                    }
                } else {
                    crate::utils::format_size(info.size)
                };
                let rows: Vec<(String, String)> = vec![
                    ("Name".into(), info.name.clone()),
                    ("Type".into(), info.kind.clone()),
                    ("Location".into(), info.location.clone()),
                    ("Size".into(), size_text),
                    (
                        "Modified".into(),
                        crate::utils::format_modified(info.modified),
                    ),
                    (
                        "Created".into(),
                        crate::utils::format_modified(info.created),
                    ),
                    (
                        "Access".into(),
                        if info.readonly { "Read-only".into() } else { "Read-write".into() },
                    ),
                    (
                        "Permissions".into(),
                        match info.unix_mode {
                            Some(mode) => format!("{mode:#o}"),
                            None => "—".into(),
                        },
                    ),
                ];
                for (label, value) in rows {
                    panel = panel.child(prop_row(&label, &value, &theme));
                }
            } else {
                panel = panel.child(
                    div().text_color(theme.text_secondary).child("Loading…".to_string()),
                );
            }
            panel = panel.child(
                div()
                    .id("dialog-buttons")
                    .flex()
                    .flex_row()
                    .justify_end()
                    .gap(px(8.))
                    .mt(px(4.))
                    .child(dialog_btn(
                        "Close",
                        &theme,
                        BtnKind::Primary,
                        cx,
                        |this, window, cx| this.cancel_dialog(window, cx),
                    )),
                );
        }
        DialogKind::Extract { archive } => {
            let name = archive
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| archive.display().to_string());
            panel = panel
                .child(dialog_title("Extract archive"))
                .child(
                    div()
                        .text_color(theme.text_secondary)
                        .child(format!(
                            "Extract every member of \"{name}\" to the folder below.                              Existing files are never overwritten."
                        )),
                )
                .child(app.dialog_input.clone())
                .child(dialog_buttons(
                    &theme,
                    cx,
                    |this, window, cx| this.confirm_dialog(window, cx),
                    "Extract",
                    BtnKind::Primary,
                ));
        }
        DialogKind::Settings => {
            panel = panel.child(dialog_title("Settings"));
            let theme_label = app.state.settings.theme_mode.label().to_string();
            panel = panel.child(settings_row(
                "Theme",
                &theme_label,
                &theme,
                cx,
                |this, window, cx| this.settings_cycle_theme(window, cx),
            ));
            let accent_name = crate::ui::theme::ACCENTS
                .get(app.state.settings.accent_index)
                .map(|(name, _)| *name)
                .unwrap_or("Custom")
                .to_string();
            panel = panel.child(settings_row(
                "Accent color",
                &accent_name,
                &theme,
                cx,
                |this, window, cx| this.settings_cycle_accent(window, cx),
            ));
            let hidden = if app.state.settings.show_hidden { "On" } else { "Off" }.to_string();
            panel = panel.child(settings_row(
                "Show hidden files",
                &hidden,
                &theme,
                cx,
                |this, window, cx| this.settings_toggle_hidden(window, cx),
            ));
            let width_label = format!(
                "{:.0}px — click to reset",
                app.state.settings.sidebar_width
            );
            panel = panel.child(settings_row(
                "Sidebar width",
                &width_label,
                &theme,
                cx,
                |this, window, cx| this.settings_reset_sidebar(window, cx),
            ));
            panel = panel.child(
                div()
                    .id("dialog-buttons")
                    .flex()
                    .flex_row()
                    .justify_end()
                    .gap(px(8.))
                    .mt(px(4.))
                    .child(dialog_btn(
                        "Close",
                        &theme,
                        BtnKind::Primary,
                        cx,
                        |this, window, cx| this.cancel_dialog(window, cx),
                    )),
                );
        }
        DialogKind::Conflict { items, conflicts } => {
            let name = conflicts
                .first()
                .and_then(|&ix| items.get(ix))
                .and_then(|item| match item {
                    operations::PasteItem::Copy { dst, .. }
                    | operations::PasteItem::Move { dst, .. } => {
                        dst.file_name().map(|n| n.to_string_lossy().into_owned())
                    }
                })
                .unwrap_or_else(|| "item".to_string());
            panel = panel
                .child(dialog_title("Replace existing item?"))
                .child(
                    div()
                        .text_color(theme.text_secondary)
                        .child(format!(
                            "An item named \"{name}\" already exists in this folder. Replace it?"
                        )),
                )
                .child(dialog_conflict_buttons(&theme, cx));
        }
    }
    panel
}

/// Label + value row for the Properties dialog.
fn prop_row(label: &str, value: &str, theme: &Theme) -> Div {
    div()
        .flex()
        .gap(px(10.))
        .items_baseline()
        .child(
            div()
                .w(px(92.))
                .flex_shrink_0()
                .text_size(px(12.))
                .text_color(theme.text_muted)
                .child(label.to_string()),
        )
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .overflow_hidden()
                .text_ellipsis()
                .text_size(px(13.))
                .text_color(theme.text)
                .child(value.to_string()),
        )
}

/// Clickable settings row (label left, live value right).
fn settings_row(
    label: &str,
    value: &str,
    theme: &Theme,
    cx: &mut Context<NovaApp>,
    handler: impl Fn(&mut NovaApp, &mut Window, &mut Context<NovaApp>) + 'static,
) -> Stateful<Div> {
    let hover_bg = theme.hover;
    div()
        .id(format!("settings-row-{label}"))
        .flex()
        .items_center()
        .justify_between()
        .gap(px(10.))
        .px(px(10.))
        .py(px(8.))
        .rounded(px(5.))
        .bg(theme.chrome_bg)
        .border_1()
        .border_color(theme.border)
        .text_size(px(13.))
        .cursor(CursorStyle::PointingHand)
        .hover(move |style| style.bg(hover_bg))
        .on_click(cx.listener(move |this, _, window, cx| handler(this, window, cx)))
        .child(
            div()
                .text_color(theme.text)
                .child(label.to_string()),
        )
        .child(
            div()
                .text_size(px(12.))
                .text_color(theme.text_secondary)
                .child(value.to_string()),
        )
}

fn dialog_title(text: &str) -> Div {
    div()
        .text_size(px(15.))
        .font_weight(gpui::FontWeight::MEDIUM)
        .child(text.to_string())
}

/// Cancel + one primary action.
fn dialog_buttons(
    theme: &Theme,
    cx: &mut Context<NovaApp>,
    on_confirm: impl Fn(&mut NovaApp, &mut Window, &mut Context<NovaApp>) + 'static,
    confirm_label: &str,
    confirm_kind: BtnKind,
) -> Stateful<Div> {
    div()
        .id("dialog-buttons")
        .flex()
        .flex_row()
        .justify_end()
        .gap(px(8.))
        .mt(px(4.))
        .child(dialog_btn(
            "Cancel",
            theme,
            BtnKind::Normal,
            cx,
            |this, window, cx| this.cancel_dialog(window, cx),
        ))
        .child(dialog_btn(confirm_label, theme, confirm_kind, cx, on_confirm))
}

/// Cancel / Skip / Replace for paste conflicts.
fn dialog_conflict_buttons(theme: &Theme, cx: &mut Context<NovaApp>) -> Stateful<Div> {
    div()
        .id("dialog-buttons")
        .flex()
        .flex_row()
        .justify_end()
        .gap(px(8.))
        .mt(px(4.))
        .child(dialog_btn(
            "Cancel",
            theme,
            BtnKind::Normal,
            cx,
            |this, window, cx| this.cancel_dialog(window, cx),
        ))
        .child(dialog_btn(
            "Skip",
            theme,
            BtnKind::Normal,
            cx,
            |this, _, cx| this.conflict_choice(OverwritePolicy::Skip, cx),
        ))
        .child(dialog_btn(
            "Replace",
            theme,
            BtnKind::Primary,
            cx,
            |this, _, cx| this.conflict_choice(OverwritePolicy::Replace, cx),
        ))
}

#[derive(Clone, Copy)]
enum BtnKind {
    Normal,
    Primary,
    Danger,
}

fn dialog_btn(
    label: &str,
    theme: &Theme,
    kind: BtnKind,
    cx: &mut Context<NovaApp>,
    handler: impl Fn(&mut NovaApp, &mut Window, &mut Context<NovaApp>) + 'static,
) -> Stateful<Div> {
    let hover_bg = theme.hover;
    let mut btn = div()
        .id(format!("dialog-btn-{label}"))
        .px(px(14.))
        .py(px(6.))
        .rounded(px(5.))
        .text_size(px(13.))
        .cursor(CursorStyle::PointingHand)
        .hover(move |style| style.bg(hover_bg));
    btn = match kind {
        BtnKind::Normal => btn
            .bg(theme.chrome_bg)
            .border_1()
            .border_color(theme.border)
            .text_color(theme.text),
        BtnKind::Primary => btn
            .bg(theme.accent)
            .text_color(gpui::hsla(0., 0., 1., 1.)),
        BtnKind::Danger => btn
            .bg(gpui::hsla(0.01, 0.72, 0.5, 1.))
            .text_color(gpui::hsla(0., 0., 1., 1.)),
    };
    btn.on_click(cx.listener(move |this, _, window, cx| handler(this, window, cx)))
        .child(label.to_string())
}
