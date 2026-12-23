//! Main content area: the pane container (single or dual-pane), the
//! column header (clickable sorts), the virtualized details list and the
//! wrapped icon grid. Directory listings are real since Phase 2; grid view
//! and dual panes arrive in Phase 4.

use crate::{
    app::{NovaApp, state::ViewMode},
    filesystem::{self, SortKey},
    tabs::Listing,
    ui::{icons::icon, preview, theme::Theme},
    utils,
};
use gpui::{Context, Div, Stateful, div, prelude::*, px, uniform_list};

const COL_DATE: f32 = 170.;
const COL_SIZE: f32 = 100.;
const COL_TYPE: f32 = 130.;
/// Grid tile geometry (fixed size keeps wrapping predictable).
const TILE_W: f32 = 96.;
const TILE_H: f32 = 92.;

/// Content area: one or two panes plus the optional preview panel.
pub fn render(app: &mut NovaApp, cx: &mut Context<NovaApp>) -> Stateful<Div> {
    let theme = app.theme();
    let split = app.state.split;
    let active = app.state.active_pane;
    let preview_open = app.state.preview.open;

    let panes = if split {
        div()
            .id("panes")
            .flex()
            .flex_1()
            .min_w(px(0.))
            .child(render_pane(app, 0, active == 0, cx))
            .child(pane_divider(app, cx))
            .child(render_pane(app, 1, active == 1, cx))
    } else {
        render_pane(app, active, true, cx)
    };

    div()
        .id("content-area")
        .flex()
        .flex_1()
        .min_w(px(0.))
        .overflow_hidden()
        .bg(theme.content_bg)
        .child(panes)
        .when(preview_open, |row| row.child(preview::render(app, cx)))
}

/// Static divider between the two panes (equal 50/50 split).
fn pane_divider(app: &NovaApp, cx: &mut Context<NovaApp>) -> Stateful<Div> {
    let theme = app.theme();
    let hover = theme.hover;
    div()
        .id("pane-divider")
        .w(px(4.))
        .flex_shrink_0()
        .bg(theme.chrome_bg)
        .hover(move |style| style.bg(hover))
        .on_click(cx.listener(|this, _, window, cx| {
            // Clicking the divider swaps which pane is active.
            let other = 1 - this.state.active_pane;
            this.activate_pane(other, window, cx);
        }))
}

/// One pane: header (details mode) + list/grid body.
fn render_pane(
    app: &mut NovaApp,
    pane: usize,
    is_active: bool,
    cx: &mut Context<NovaApp>,
) -> Stateful<Div> {
    let theme = app.theme();
    let listing = app.state.panes[pane].tab().listing.clone();
    let title = app.state.panes[pane].tab().title.clone();
    let view = app.state.view_mode;

    // The results views (search, recent/favorites) replace the active
    // pane's listing (Phases 5-6).
    let search_active = app.state.search.active && pane == app.state.active_pane;
    let library_active = app.state.library.is_some() && pane == app.state.active_pane;
    let archive_active = app.state.archive.is_some() && pane == app.state.active_pane;
    let body = if search_active {
        search_body(app, pane, cx)
    } else if library_active {
        library_body(app, pane, cx)
    } else if archive_active {
        archive_body(app, pane, cx)
    } else {
        match &listing {
            Listing::Idle => message_body(pane, &theme, "Loading…", "Preparing the file list"),
            Listing::Loading => message_body(pane, &theme, "Loading…", &format!("Reading {title}")),
            Listing::Error(err) => message_body(
                pane,
                &theme,
                "Cannot open this folder",
                &format!("{err} — check that the path exists and you have permission."),
            ),
            Listing::Ready if app.state.panes[pane].tab().entries.is_empty() => {
                message_body(pane, &theme, "This folder is empty", "")
            }
            Listing::Ready if view == ViewMode::Grid => grid_body(app, pane, cx),
            Listing::Ready => list_body(app, pane, cx),
        }
    };

    let mut root = div()
        .id(format!("content-p{pane}"))
        .flex_1()
        .min_w(px(0.))
        .flex()
        .flex_col()
        .overflow_hidden()
        .bg(theme.content_bg)
        .on_click(cx.listener(move |this, _, window, cx| {
            this.activate_pane(pane, window, cx);
        }));

    if search_active {
        root = root.child(search_header(app, &theme));
    } else if library_active {
        root = root.child(library_header(app, &theme));
    } else if archive_active {
        root = root.child(archive_header(app, &theme));
    } else if view == ViewMode::Details {
        root = root.child(header(app, pane, cx, &theme));
    }
    root = root.child(body);

    if is_active {
        root = root.track_focus(&app.content_focus).key_context("ContentList");
    }
    root
}

/// Centered message (loading / error / empty).
fn message_body(
    pane: usize,
    theme: &Theme,
    headline: &str,
    detail: &str,
) -> Stateful<Div> {
    div()
        .id(format!("content-message-p{pane}"))
        .flex_1()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap_2()
        .px_6()
        .child(
            div()
                .text_size(px(16.))
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(theme.text)
                .child(headline.to_string()),
        )
        .when(!detail.is_empty(), |d| {
            d.child(
                div()
                    .text_size(px(12.))
                    .text_color(theme.text_muted)
                    .text_ellipsis()
                    .overflow_hidden()
                    .child(detail.to_string()),
            )
        })
}

/// Column header: click to sort, arrow marks the active column/direction.
fn header(
    app: &mut NovaApp,
    pane: usize,
    cx: &mut Context<NovaApp>,
    theme: &Theme,
) -> Stateful<Div> {
    let (active_key, active_order) = app.state.panes[pane].tab().sort;

    let name_cell = header_cell(
        pane,
        "Name",
        None,
        SortKey::Name,
        active_key,
        active_order,
        theme,
        cx,
    );
    let date_cell = header_cell(
        pane,
        "Date modified",
        Some(COL_DATE),
        SortKey::Modified,
        active_key,
        active_order,
        theme,
        cx,
    );
    let size_cell = header_cell(
        pane,
        "Size",
        Some(COL_SIZE),
        SortKey::Size,
        active_key,
        active_order,
        theme,
        cx,
    );
    let type_cell = header_cell(
        pane,
        "Type",
        Some(COL_TYPE),
        SortKey::Kind,
        active_key,
        active_order,
        theme,
        cx,
    );

    div()
        .id(format!("content-header-p{pane}"))
        .h(px(30.))
        .w_full()
        .flex()
        .items_center()
        .gap_2()
        .px_3()
        .flex_shrink_0()
        .bg(theme.chrome_bg)
        .border_b_1()
        .border_color(theme.border)
        .child(name_cell)
        .child(date_cell)
        .child(size_cell)
        .child(type_cell)
}

#[allow(clippy::too_many_arguments)]
fn header_cell(
    pane: usize,
    label: &str,
    width: Option<f32>,
    key: SortKey,
    active_key: SortKey,
    active_order: crate::filesystem::SortOrder,
    theme: &Theme,
    cx: &mut Context<NovaApp>,
) -> Stateful<Div> {
    let active = key == active_key;
    let color = if active { theme.accent } else { theme.text_secondary };
    let hover_bg = theme.hover;
    let text = if active {
        format!("{} {}", label, active_order.arrow())
    } else {
        label.to_string()
    };
    let id = format!(
        "head-{}-p{pane}",
        key.label().to_lowercase().replace(' ', "-")
    );

    let mut cell = div()
        .id(id)
        .flex_shrink_0()
        .flex()
        .items_center()
        .text_size(px(11.))
        .font_weight(gpui::FontWeight::MEDIUM)
        .text_color(color)
        .cursor(gpui::CursorStyle::PointingHand)
        .hover(move |style| style.bg(hover_bg))
        .child(text);
    if let Some(w) = width {
        cell = cell.w(px(w));
    } else {
        // Shrinkable so the header fits inside a narrow split pane.
        cell = cell.flex_1().min_w(px(0.));
    }
    cell.on_click(cx.listener(move |this, _, window, cx| {
        this.set_sort(pane, key, window, cx);
    }))
}

/// The virtualized details list itself.
fn list_body(app: &mut NovaApp, pane: usize, cx: &mut Context<NovaApp>) -> Stateful<Div> {
    let count = app.state.panes[pane].tab().entries.len();
    let list_id = format!("entry-list-p{pane}");

    div()
        .id(format!("content-list-wrap-p{pane}"))
        .flex_1()
        .overflow_hidden()
        .on_mouse_down(
            gpui::MouseButton::Right,
            cx.listener(move |this, event: &gpui::MouseDownEvent, _, cx| {
                cx.stop_propagation();
                let x = event.position.x.into();
                let y = event.position.y.into();
                this.open_background_menu(pane, x, y, cx);
            }),
        )
        .child(
            uniform_list(
                list_id,
                count,
                cx.processor(move |this, range: std::ops::Range<usize>, _window, cx| {
                    let theme = this.theme();
                    let selected = this.state.panes[pane].tab().selected;
                    let clipboard = this.state.clipboard.clone();
                    range
                        .filter_map(|i| {
                            this.state
                                .panes[pane]
                                .tab()
                                .entries
                                .get(i)
                                .map(|entry| (i, entry.clone()))
                        })
                        .map(|(i, entry)| {
                            let dimmed = clipboard.as_ref().is_some_and(|clip| {
                                clip.op == crate::operations::ClipOp::Cut
                                    && clip.paths.contains(&entry.path)
                            });
                            entry_row(pane, i, &entry, selected == Some(i), dimmed, &theme, cx)
                        })
                        .collect::<Vec<_>>()
                }),
            )
            .size_full()
            .track_scroll(&app.content_scroll[pane]),
        )
}

/// Info bar above the results: query, counts, keyboard hints.
fn search_header(app: &NovaApp, theme: &Theme) -> Stateful<Div> {
    let s = &app.state.search;
    let title = if s.loading {
        format!("Searching “{}”…", s.query)
    } else if s.total > s.results.len() {
        format!(
            "{}+ matches for “{}” (showing top {})",
            s.total,
            s.query,
            s.results.len()
        )
    } else {
        format!(
            "{} match{} for “{}”",
            s.results.len(),
            if s.results.len() == 1 { "" } else { "es" },
            s.query
        )
    };
    div()
        .id("search-header")
        .h(px(30.))
        .w_full()
        .flex()
        .items_center()
        .gap_2()
        .px_3()
        .bg(theme.chrome_bg)
        .border_b_1()
        .border_color(theme.border)
        .child(icon("search", 14., theme.accent))
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .text_size(px(12.))
                .text_color(theme.text)
                .child(title),
        )
        .child(
            div()
                .text_size(px(11.))
                .text_color(theme.text_muted)
                .whitespace_nowrap()
                .child("Enter opens · Esc returns"),
        )
}

/// Results list (or loading/empty message) replacing the folder listing.
fn search_body(app: &mut NovaApp, pane: usize, cx: &mut Context<NovaApp>) -> Stateful<Div> {
    let s = &app.state.search;
    if s.loading && s.results.is_empty() {
        return message_body(pane, &app.theme(), "Searching…", "Filtering the filename index");
    }
    if s.results.is_empty() {
        return message_body(
            pane,
            &app.theme(),
            "No matches",
            "Try fewer words, or filters like ext:pdf, size:>1mb, after:2026-01-01",
        );
    }
    let count = s.results.len();
    div()
        .id(format!("search-wrap-p{pane}"))
        .flex_1()
        .overflow_hidden()
        .child(
            uniform_list(
                format!("search-list-p{pane}"),
                count,
                cx.processor(move |this, range: std::ops::Range<usize>, _window, cx| {
                    let theme = this.theme();
                    let selected = this.state.search.selection;
                    range
                        .filter_map(|i| this.state.search.results.get(i).map(|e| (i, e.clone())))
                        .map(|(i, entry)| {
                            search_row(i, &entry, selected == Some(i), &theme, cx, RowTarget::Search)
                        })
                        .collect::<Vec<_>>()
                }),
            )
            .size_full()
            .track_scroll(&app.content_scroll[pane]),
        )
}

/// One result row: icon, filename, parent folder, size, modified date.
/// Which results view a row belongs to (decides the click handler).
#[derive(Clone, Copy, PartialEq)]
enum RowTarget {
    Search,
    Library,
    Archive,
}

fn search_row(
    row: usize,
    entry: &filesystem::EntryMeta,
    selected: bool,
    theme: &Theme,
    cx: &mut Context<NovaApp>,
    target: RowTarget,
) -> Stateful<Div> {
    let hover_bg = theme.hover;
    let icon_name = filesystem::icon_for(&entry.name, entry.is_dir);
    let date = utils::format_modified(entry.modified);
    let size = if entry.is_dir {
        String::new()
    } else {
        utils::format_size(entry.size)
    };
    let parent = entry
        .path
        .parent()
        .map(|p| p.display().to_string())
        .unwrap_or_default();

    let text_color = if selected { theme.text } else { theme.text_secondary };
    let secondary = theme.text_secondary;
    let icon_color = if selected { theme.accent } else { secondary };

    let cell_text = |text: String, width: f32, align_end: bool, color: gpui::Hsla| {
        let mut c = div()
            .w(px(width))
            .flex_shrink_0()
            .overflow_hidden()
            .whitespace_nowrap()
            .text_ellipsis()
            .text_size(px(12.))
            .text_color(color);
        if align_end {
            c = c.flex().justify_end();
        }
        c.child(text)
    };

    let mut row_el = div()
        .id(format!("search-row-{row}"))
        .h(px(28.))
        .w_full()
        .flex()
        .items_center()
        .gap_2()
        .px_3()
        .rounded(px(4.))
        .cursor(gpui::CursorStyle::PointingHand)
        .text_size(px(13.))
        .text_color(text_color);

    if selected {
        row_el = row_el.bg(theme.accent_soft);
    } else {
        row_el = row_el.hover(move |style| style.bg(hover_bg));
    }

    row_el
        .child(icon(icon_name, 15., icon_color))
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .child(entry.name.clone()),
        )
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .text_size(px(11.))
                .text_color(theme.text_muted)
                .child(parent),
        )
        .child(cell_text(date, 92., false, secondary))
        .child(cell_text(size, 72., true, secondary))
        .on_click(cx.listener(move |this, event, window, cx| {
            match target {
                RowTarget::Library => this.on_library_click(row, event, window, cx),
                RowTarget::Archive => this.on_archive_click(row, event, window, cx),
                RowTarget::Search => this.on_search_click(row, event, window, cx),
            }
        }))
}

/// Info bar above the Recent/Favorites list.
fn library_header(app: &NovaApp, theme: &Theme) -> Stateful<Div> {
    let lib = match &app.state.library {
        Some(lib) => lib,
        None => return div().id("library-header"),
    };
    let title = format!("{} — {} items", lib.kind.title(), lib.items.len());
    div()
        .id("library-header")
        .h(px(30.))
        .w_full()
        .flex()
        .items_center()
        .gap_2()
        .px_3()
        .bg(theme.chrome_bg)
        .border_b_1()
        .border_color(theme.border)
        .child(icon(if lib.kind == crate::app::state::LibraryKind::Recent {
            "clock"
        } else {
            "star"
        }, 14., theme.accent))
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .text_size(px(12.))
                .text_color(theme.text)
                .child(title),
        )
        .child(
            div()
                .text_size(px(11.))
                .text_color(theme.text_muted)
                .whitespace_nowrap()
                .child("Enter opens · Esc returns"),
        )
}

/// Recent/Favorites rows (or an honest empty state).
fn library_body(app: &mut NovaApp, pane: usize, cx: &mut Context<NovaApp>) -> Stateful<Div> {
    let (kind_title, count) = match &app.state.library {
        Some(lib) => (lib.kind.title(), lib.items.len()),
        None => return div().id("library-wrap"),
    };
    if count == 0 {
        let detail = if kind_title == "Favorites" {
            "Right-click a file or folder and choose “Add to favorites”."
        } else {
            "Files you open will appear here."
        };
        return message_body(pane, &app.theme(), "Nothing here yet", detail);
    }
    div()
        .id(format!("library-wrap-p{pane}"))
        .flex_1()
        .overflow_hidden()
        .child(
            uniform_list(
                format!("library-list-p{pane}"),
                count,
                cx.processor(move |this, range: std::ops::Range<usize>, _window, cx| {
                    let theme = this.theme();
                    let selected = this.state.library.as_ref().and_then(|l| l.selection);
                    range
                        .filter_map(|i| {
                            this.state
                                .library
                                .as_ref()
                                .and_then(|l| l.items.get(i).map(|e| (i, e.clone())))
                        })
                        .map(|(i, entry)| {
                            search_row(
                                i,
                                &entry,
                                selected == Some(i),
                                &theme,
                                cx,
                                RowTarget::Library,
                            )
                        })
                        .collect::<Vec<_>>()
                }),
            )
            .size_full()
            .track_scroll(&app.content_scroll[pane]),
        )
}

/// Info bar above the archive listing: breadcrumb + hints.
fn archive_header(app: &NovaApp, theme: &Theme) -> Stateful<Div> {
    let archive = match &app.state.archive {
        Some(a) => a,
        None => return div().id("archive-header"),
    };
    let title = format!(
        "{} — {} items",
        archive.breadcrumb(),
        archive.visible.len()
    );
    div()
        .id("archive-header")
        .h(px(30.))
        .w_full()
        .flex()
        .items_center()
        .gap_2()
        .px_3()
        .bg(theme.chrome_bg)
        .border_b_1()
        .border_color(theme.border)
        .child(icon("archive", 14., theme.accent))
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .text_size(px(12.))
                .text_color(theme.text)
                .child(title),
        )
        .child(
            div()
                .text_size(px(11.))
                .text_color(theme.text_muted)
                .whitespace_nowrap()
                .child("Ctrl+E extracts · Esc returns"),
        )
}

/// Archive member rows (or the empty state).
fn archive_body(app: &mut NovaApp, pane: usize, cx: &mut Context<NovaApp>) -> Stateful<Div> {
    let count = match &app.state.archive {
        Some(a) => a.visible.len(),
        None => return div().id("archive-wrap"),
    };
    if count == 0 {
        return message_body(pane, &app.theme(), "This folder is empty", "");
    }
    div()
        .id(format!("archive-wrap-p{pane}"))
        .flex_1()
        .overflow_hidden()
        .on_mouse_down(
            gpui::MouseButton::Right,
            cx.listener(move |this, event: &gpui::MouseDownEvent, _, cx| {
                cx.stop_propagation();
                let x = event.position.x.into();
                let y = event.position.y.into();
                this.open_background_menu(pane, x, y, cx);
            }),
        )
        .child(
            uniform_list(
                format!("archive-list-p{pane}"),
                count,
                cx.processor(move |this, range: std::ops::Range<usize>, _window, cx| {
                    let theme = this.theme();
                    let selected = this.state.archive.as_ref().and_then(|a| a.selection);
                    range
                        .filter_map(|i| {
                            this.state
                                .archive
                                .as_ref()
                                .and_then(|a| a.visible.get(i).map(|e| (i, e.clone())))
                        })
                        .map(|(i, member)| {
                            // Reuse the row layout: adapt the member to EntryMeta.
                            let pseudo = filesystem::EntryMeta {
                                name: member.name.clone(),
                                path: std::path::PathBuf::from(&member.path),
                                is_dir: member.is_dir,
                                size: member.size,
                                modified: member.modified,
                            };
                            search_row(
                                i,
                                &pseudo,
                                selected == Some(i),
                                &theme,
                                cx,
                                RowTarget::Archive,
                            )
                        })
                        .collect::<Vec<_>>()
                }),
            )
            .size_full()
            .track_scroll(&app.content_scroll[pane]),
        )
}

/// Wrapped icon grid (no column header, tiles of fixed size).
fn grid_body(app: &mut NovaApp, pane: usize, cx: &mut Context<NovaApp>) -> Stateful<Div> {
    let count = app.state.panes[pane].tab().entries.len();
    let grid_id = format!("grid-p{pane}");

    div()
        .id(format!("grid-wrap-p{pane}"))
        .flex_1()
        .overflow_hidden()
        .on_mouse_down(
            gpui::MouseButton::Right,
            cx.listener(move |this, event: &gpui::MouseDownEvent, _, cx| {
                cx.stop_propagation();
                let x = event.position.x.into();
                let y = event.position.y.into();
                this.open_background_menu(pane, x, y, cx);
            }),
        )
        .child(
            div()
                .id(grid_id)
                .size_full()
                .flex()
                .flex_wrap()
                .content_start()
                .gap_2()
                .p_3()
                .overflow_y_scroll()
                .children((0..count).filter_map(|i| {
                    let entry = this_entries(app, pane, i)?;
                    let selected = app.state.panes[pane].tab().selected == Some(i);
                    let clipboard = app.state.clipboard.clone();
                    let dimmed = clipboard.as_ref().is_some_and(|clip| {
                        clip.op == crate::operations::ClipOp::Cut
                        && clip.paths.contains(&entry.path)
                    });
                    let theme = app.theme();
                    Some(tile(pane, i, &entry, selected, dimmed, &theme, cx))
                })),
        )
}

/// Small helper so the grid builder can borrow entries while mutating `cx`.
fn this_entries(app: &NovaApp, pane: usize, i: usize) -> Option<filesystem::EntryMeta> {
    app.state.panes[pane].tab().entries.get(i).cloned()
}

fn entry_row(
    pane: usize,
    index: usize,
    entry: &filesystem::EntryMeta,
    selected: bool,
    dimmed: bool,
    theme: &Theme,
    cx: &mut Context<NovaApp>,
) -> Stateful<Div> {
    let hover_bg = theme.hover;
    let icon_name = filesystem::icon_for(&entry.name, entry.is_dir);
    let kind = filesystem::kind_label(&entry.name, entry.is_dir);
    let date = utils::format_modified(entry.modified);
    let size = if entry.is_dir {
        String::new()
    } else {
        utils::format_size(entry.size)
    };

    let text_color = if selected { theme.text } else { theme.text_secondary };
    let secondary = theme.text_secondary;
    let icon_color = if selected { theme.accent } else { secondary };

    let cell_text = |text: String, width: f32, align_end: bool, color: gpui::Hsla| {
        let mut c = div()
            .w(px(width))
            .flex_shrink_0()
            .overflow_hidden()
            .whitespace_nowrap()
            .text_ellipsis()
            .text_size(px(12.))
            .text_color(color);
        if align_end {
            c = c.flex().justify_end();
        }
        c.child(text)
    };

    let mut row = div()
        .id(format!("entry-{pane}-{index}"))
        .h(px(28.))
        .w_full()
        .flex()
        .items_center()
        .gap_2()
        .px_3()
        .rounded(px(4.))
        .cursor(gpui::CursorStyle::PointingHand)
        .text_size(px(13.))
        .text_color(text_color);

    if selected {
        row = row.bg(theme.accent_soft);
    } else {
        row = row.hover(move |style| style.bg(hover_bg));
    }
    if dimmed {
        // Items queued for a cut move are dimmed, like Explorer.
        row = row.opacity(0.5);
    }

    row = row
        .child(icon(icon_name, 15., icon_color))
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .child(entry.name.clone()),
        )
        .child(cell_text(date, COL_DATE, false, secondary))
        .child(cell_text(size, COL_SIZE, true, secondary))
        .child(cell_text(kind, COL_TYPE, false, secondary));

    let menu_path = entry.path.clone();
    row = row.on_mouse_down(
        gpui::MouseButton::Right,
        cx.listener(move |this, event: &gpui::MouseDownEvent, window, cx| {
            cx.stop_propagation();
            let x = event.position.x.into();
            let y = event.position.y.into();
            this.open_entry_menu(pane, menu_path.clone(), x, y, window, cx);
        }),
    );

    row.on_click(cx.listener(move |this, event, window, cx| {
        this.on_entry_click(pane, index, event, window, cx);
    }))
}

/// One grid tile: icon over an ellipsized label.
fn tile(
    pane: usize,
    index: usize,
    entry: &filesystem::EntryMeta,
    selected: bool,
    dimmed: bool,
    theme: &Theme,
    cx: &mut Context<NovaApp>,
) -> Stateful<Div> {
    let hover_bg = theme.hover;
    let icon_name = filesystem::icon_for(&entry.name, entry.is_dir);
    let icon_color = if selected { theme.accent } else { theme.text_secondary };
    let text_color = if selected { theme.text } else { theme.text_secondary };

    let mut t = div()
        .id(format!("tile-{pane}-{index}"))
        .w(px(TILE_W))
        .h(px(TILE_H))
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap_1()
        .px_1()
        .rounded(px(6.))
        .cursor(gpui::CursorStyle::PointingHand)
        .text_size(px(11.))
        .text_color(text_color);

    if selected {
        t = t.bg(theme.accent_soft);
    } else {
        t = t.hover(move |style| style.bg(hover_bg));
    }
    if dimmed {
        t = t.opacity(0.5);
    }

    t = t
        .child(icon(icon_name, 32., icon_color))
        .child(
            div()
                .w(px(TILE_W - 8.))
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .text_center()
                .child(entry.name.clone()),
        );

    let menu_path = entry.path.clone();
    t = t.on_mouse_down(
        gpui::MouseButton::Right,
        cx.listener(move |this, event: &gpui::MouseDownEvent, window, cx| {
            cx.stop_propagation();
            let x = event.position.x.into();
            let y = event.position.y.into();
            this.open_entry_menu(pane, menu_path.clone(), x, y, window, cx);
        }),
    );

    t.on_click(cx.listener(move |this, event, window, cx| {
        this.on_entry_click(pane, index, event, window, cx);
    }))
}
