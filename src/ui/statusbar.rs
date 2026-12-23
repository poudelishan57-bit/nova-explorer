//! Bottom status bar: items/selected/size metrics, current folder, version.

use super::theme::Theme;
use crate::app::NovaApp;
use crate::tabs::Listing;
use gpui::prelude::*;
use gpui::{div, px, Context, Div, Stateful, Styled};

const VERSION: &str = env!("CARGO_PKG_VERSION");

pub fn render(app: &mut NovaApp, _cx: &mut Context<NovaApp>) -> Stateful<Div> {
    let theme: Theme = app.theme();
    let tab = app.state.active_tab();

    let (items_label, selected_label, size_label) = match &tab.listing {
        Listing::Ready => {
            let items_label = if tab.entries.len() == 1 {
                "1 item".to_string()
            } else {
                format!("{} items", tab.entries.len())
            };
            let selected = tab.selected.and_then(|i| tab.entries.get(i));
            let selected_label = selected
                .map(|e| format!("Selected: {}", e.name))
                .unwrap_or_default();
            let size_label = selected
                .map(|e| format!("Size: {}", crate::utils::format_size(e.size)))
                .unwrap_or_default();
            (items_label, selected_label, size_label)
        }
        _ => ("…".to_string(), String::new(), String::new()),
    };

    // Live status text (search counts, clipboard feedback, errors…);
    // "Ready" falls back to the sidebar hint like before.
    let status_label = match app.state.status_text.as_str() {
        "Ready" if app.state.settings.sidebar_collapsed => "Sidebar collapsed",
        other => other,
    };

    div()
        .id("statusbar")
        .flex()
        .flex_row()
        .items_center()
        .h(px(24.))
        .px(px(10.))
        .gap(px(14.))
        .bg(theme.surface)
        .text_size(px(12.))
        .text_color(theme.text_muted)
        .child(metric(&items_label))
        .child(metric(if selected_label.is_empty() {
            "No selection"
        } else {
            &selected_label
        }))
        .child(metric(if size_label.is_empty() {
            ""
        } else {
            &size_label
        }))
        .child(div().flex_1())
        .when_some(app.state.op_progress.clone(), |bar, progress| {
            let pct = if progress.total == 0 {
                1.0
            } else {
                (progress.done as f32 / progress.total as f32).clamp(0.0, 1.0)
            };
            bar.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .text_color(theme.text_muted)
                    .child(div().child(format!(
                        "{} {}/{}",
                        progress.label, progress.done, progress.total
                    )))
                    .child(
                        div()
                            .id("op-progress-track")
                            .w(px(120.))
                            .h(px(6.))
                            .rounded(px(3.))
                            .bg(theme.content_bg)
                            .child(
                                div()
                                    .id("op-progress-fill")
                                    .w(px(120. * pct))
                                    .h(px(6.))
                                    .rounded(px(3.))
                                    .bg(theme.accent),
                            ),
                    ),
            )
        })
        .child(div().flex_1())
        .child(metric(&tab.title))
        .child(metric(&format!("NOVA Explorer {VERSION}")))
        .child(div().flex_1())
        .child(
            div()
                .min_w(px(0.))
                .max_w(px(420.))
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .child(status_label.to_string()),
        )
}

fn metric(text: &str) -> Div {
    div().child(text.to_string())
}
