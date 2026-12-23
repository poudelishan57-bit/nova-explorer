//! Left navigation sidebar: quick-access places, system locations, library
//! entries, plus a footer with theme accents. Since Phase 2 places with a
//! real folder behind them navigate the active tab on click; the width is
//! resizable with a drag handle (see `ui::shell`) and collapsible.

use crate::{
    app::NovaApp,
    filesystem,
    ui::{button::tool_button, icons::icon, theme::ACCENTS, theme::Theme},
};
use gpui::{Stateful, div, Context, Div, FontWeight, Hsla, prelude::*, px, rgb};

struct Place {
    id: String,
    label: String,
    icon_name: &'static str,
    /// Real folder this place opens — `None` for virtual places that are
    /// not browsable in this build (This PC, Network, Recent, …).
    path: Option<std::path::PathBuf>,
}

impl Place {
    fn new(id: &str, label: &str, icon_name: &'static str) -> Self {
        Self {
            id: id.to_string(),
            label: label.to_string(),
            icon_name,
            path: None,
        }
    }

    fn with_path(mut self, path: std::path::PathBuf) -> Self {
        self.path = Some(path);
        self
    }
}

fn quick_access() -> Vec<Place> {
    let home = filesystem::home_dir();
    vec![
        Place::new("home", "Home", "home").with_path(home.clone()),
        Place::new("desktop", "Desktop", "monitor").with_path(home.join("Desktop")),
        Place::new("downloads", "Downloads", "download").with_path(home.join("Downloads")),
        Place::new("documents", "Documents", "file-text").with_path(home.join("Documents")),
        Place::new("pictures", "Pictures", "image").with_path(home.join("Pictures")),
        Place::new("music", "Music", "music").with_path(home.join("Music")),
        Place::new("videos", "Videos", "video").with_path(home.join("Videos")),
    ]
}

fn system_places() -> Vec<Place> {
    let mut places = vec![Place::new("this-pc", "This PC", "monitor")];
    for drive in filesystem::available_drives() {
        places.push(
            Place::new(&drive.id, &drive.label, "hard-drive")
                .with_path(std::path::PathBuf::from(&drive.path)),
        );
    }
    places.push(Place::new("network", "Network", "globe"));
    places
}

fn library_places() -> Vec<Place> {
    vec![
        Place::new("recent", "Recent files", "clock"),
        Place::new("favorites", "Favorites", "star"),
        Place::new("recycle-bin", "Recycle Bin", "trash"),
    ]
}

/// Which sidebar place (id, label) owns this path, if any — keeps the
/// sidebar highlight in sync after navigation from breadcrumbs/history.
pub fn place_for_path(path: &std::path::Path) -> Option<(String, String)> {
    fn norm(raw: &str) -> String {
        // Unify separators first so 'C:/x' and 'C:\x' compare equal.
        let slashed = raw.replace('\\', "/");
        let trimmed = slashed.trim_end_matches('/');
        let base = if trimmed.is_empty() { slashed.as_str() } else { trimmed };
        if cfg!(windows) {
            base.to_lowercase()
        } else {
            base.to_string()
        }
    }
    let target = norm(&path.to_string_lossy());
    for place in quick_access().into_iter().chain(system_places()) {
        if let Some(place_path) = &place.path
            && norm(&place_path.to_string_lossy()) == target
        {
            return Some((place.id, place.label));
        }
    }
    None
}

pub fn render(app: &mut NovaApp, cx: &mut Context<NovaApp>) -> Stateful<Div> {
    let theme = app.theme();

    if app.state.settings.sidebar_collapsed {
        return div().id("sidebar").w(px(0.)).flex_shrink_0();
    }

    let width = app.state.settings.sidebar_width;
    let selected = app.state.selected_place.clone();

    let mut rows: Vec<Stateful<Div>> = Vec::new();
    for (title, places) in [
        ("Quick access", quick_access()),
        ("System", system_places()),
        ("Library", library_places()),
    ] {
        rows.push(section_header(title, &theme));
        for place in places {
            rows.push(place_row(place, &selected, &theme, cx));
        }
    }

    div()
        .id("sidebar")
        .w(px(width))
        .flex_shrink_0()
        .flex()
        .flex_col()
        .bg(theme.sidebar_bg)
        .border_r_1()
        .border_color(theme.border)
        .child(
            div()
                .id("sidebar-list")
                .flex_1()
                .overflow_y_scroll()
                .track_scroll(&app.sidebar_scroll)
                .pt_1()
                .pb_2()
                .children(rows),
        )
        .child(footer(app, cx, &theme))
}

fn section_header(title: &str, theme: &Theme) -> Stateful<Div> {
    div()
        .id(format!("section-{}", title.to_lowercase()))
        .px_3()
        .pt_4()
        .pb_1()
        .text_size(px(11.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(theme.text_muted)
        .child(title.to_uppercase())
}

fn place_row(place: Place, selected_id: &str, theme: &Theme, cx: &mut Context<NovaApp>) -> Stateful<Div> {
    let is_selected = place.id == selected_id;
    let click_id = place.id.clone();
    let click_label = place.label.clone();
    let click_path = place.path.clone();

    let icon_color = if is_selected { theme.accent } else { theme.text_secondary };
    let text_color = if is_selected { theme.text } else { theme.text_secondary };
    let hover_bg = theme.hover;
    let selected_bg = theme.accent_soft;

    let mut row = div()
        .id(place.id.clone())
        .mx_1()
        .px_2()
        .h(px(30.))
        .flex()
        .items_center()
        .gap_2()
        .rounded(px(6.))
        .text_size(px(13.))
        .text_color(text_color)
        .child(icon(place.icon_name, 16., icon_color))
        .child(
            div()
                .flex_1()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .child(place.label),
        );

    if is_selected {
        row = row.bg(selected_bg);
    } else {
        row = row.hover(move |style| style.bg(hover_bg));
    }

    row.on_click(cx.listener(move |this, _event, window, cx| {
        if let Some(path) = click_path.clone() {
            this.navigate_to(path, true, window, cx);
        } else {
            this.select_place(click_id.clone(), click_label.clone(), window, cx);
        }
    }))
}

fn footer(app: &mut NovaApp, cx: &mut Context<NovaApp>, theme: &Theme) -> Stateful<Div> {
    let accent_index = app.state.settings.accent_index;
    let theme_label = app.state.settings.theme_mode.label().to_string();

    let dots = (0..ACCENTS.len())
        .map(|i| {
            let color: Hsla = rgb(ACCENTS[i].1).into();
            let is_selected = i == accent_index;
            let mut dot = div()
                .id(format!("accent-{i}"))
                .w(px(14.))
                .h(px(14.))
                .rounded(px(7.))
                .flex_shrink_0()
                .bg(color)
                .cursor(gpui::CursorStyle::PointingHand);
            if is_selected {
                dot = dot.border_2().border_color(theme.text);
            } else {
                dot = dot.border_1().border_color(theme.border);
            }
            dot.on_click(cx.listener(move |this, _event, window, cx| {
                this.set_accent(i, window, cx)
            }))
        })
        .collect::<Vec<_>>();

    div()
        .id("sidebar-footer")
        .h(px(44.))
        .flex()
        .items_center()
        .px_3()
        .gap_2()
        .flex_shrink_0()
        .border_t_1()
        .border_color(theme.border)
        .child(tool_button(
            cx,
            "footer-theme",
            if theme_label == "Light" { "sun" } else { "moon" },
            theme,
            false,
            false,
            |this, window, cx| this.cycle_theme(window, cx),
        ))
        .child(
            div()
                .flex_1()
                .text_size(px(11.))
                .text_color(theme.text_muted)
                .child(theme_label),
        )
        .children(dots)
}
