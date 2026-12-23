//! Right-hand preview panel (Alt+P): images, text/source, folder facts and
//! metadata for binary files. Content comes from `crate::preview::load`,
//! which runs on a background thread — this module only renders it.

use crate::{app::NovaApp, preview::PreviewContent, ui::icons::icon, ui::theme::Theme, utils};
use gpui::{Context, Div, Image, ImageSource, ObjectFit, Stateful, div, img, prelude::*, px};
use std::sync::Arc;

const PANEL_W: f32 = 300.;
/// Monospace family installed with the sandbox fonts (Phase 1).
const MONO: &str = "DejaVu Sans Mono";

pub fn render(app: &mut NovaApp, cx: &mut Context<NovaApp>) -> Stateful<Div> {
    let theme = app.theme();
    let loading = app.state.preview.loading;
    let content = app.state.preview.content.clone();

    let body = match &content {
        PreviewContent::None => message(
            &theme,
            if loading {
                "Loading preview…"
            } else {
                "Select a file to preview"
            },
        ),
        PreviewContent::Error(err) => message(&theme, err),
        PreviewContent::Image(image) => image_body(image.clone()),
        PreviewContent::Text { text, truncated } => text_body(&theme, text, *truncated, app, cx),
        PreviewContent::Meta {
            is_dir,
            name,
            path,
            kind,
            size,
            modified,
            items,
            note,
        } => meta_body(
            &theme,
            *is_dir,
            name,
            path,
            kind,
            *size,
            *modified,
            *items,
            note.as_deref(),
        ),
    };

    div()
        .id("preview-pane")
        .w(px(PANEL_W))
        .flex_shrink_0()
        .flex()
        .flex_col()
        .overflow_hidden()
        .bg(theme.content_bg)
        .border_l_1()
        .border_color(theme.border)
        .child(
            div()
                .id("preview-header")
                .h(px(30.))
                .w_full()
                .flex()
                .items_center()
                .justify_between()
                .px_3()
                .flex_shrink_0()
                .bg(theme.chrome_bg)
                .border_b_1()
                .border_color(theme.border)
                .child(
                    div()
                        .text_size(px(11.))
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .text_color(theme.text_secondary)
                        .child("Preview".to_string()),
                )
                .child(
                    div()
                        .id("preview-close")
                        .w(px(18.))
                        .h(px(18.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(px(4.))
                        .cursor(gpui::CursorStyle::PointingHand)
                        .hover({
                            let hover = theme.hover;
                            move |style| style.bg(hover)
                        })
                        .child(icon("close", 10., theme.text_muted))
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.close_preview(window, cx);
                        })),
                ),
        )
        .child(body)
}

fn message(theme: &Theme, text: &str) -> Stateful<Div> {
    div()
        .id("preview-message")
        .flex_1()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .px_6()
        .gap_2()
        .child(
            div()
                .text_size(px(13.))
                .text_color(theme.text_muted)
                .text_center()
                .child(text.to_string()),
        )
}

fn image_body(image: Arc<Image>) -> Stateful<Div> {
    div()
        .id("preview-image-box")
        .flex_1()
        .flex()
        .items_center()
        .justify_center()
        .overflow_hidden()
        .p(px(8.))
        .child(
            img(ImageSource::Image(image))
                .w_full()
                .h_full()
                .object_fit(ObjectFit::Contain),
        )
}

fn text_body(
    theme: &Theme,
    text: &str,
    truncated: bool,
    app: &mut NovaApp,
    cx: &mut Context<NovaApp>,
) -> Stateful<Div> {
    let _ = cx;
    // Render line-by-line: GPUI has no pre-wrap whitespace mode, and each
    // line as its own row preserves indentation without wrapping.
    let mut lines: Vec<String> = text.split('\n').map(|l| l.to_string()).collect();
    if truncated {
        lines.push("… preview truncated …".to_string());
    }
    div()
        .id("preview-text")
        .flex_1()
        .overflow_hidden()
        .child(
            div()
                .id("preview-text-body")
                .size_full()
                .overflow_y_scroll()
                .track_scroll(&app.preview_scroll)
                .p(px(10.))
                .font_family(MONO)
                .text_size(px(11.))
                .line_height(px(16.))
                .text_color(theme.text_secondary)
                .children(lines.into_iter().map(|line| {
                    div()
                        .whitespace_nowrap()
                        .child(if line.is_empty() { " ".to_string() } else { line })
                })),
        )
        .when(truncated, |d| {
            d.child(
                div()
                    .id("preview-text-note")
                    .absolute()
                    .bottom_0()
                    .right_0()
                    .px_2()
                    .py_1()
                    .bg(theme.chrome_bg)
                    .text_size(px(10.))
                    .text_color(theme.text_muted)
                    .child("truncated".to_string()),
            )
        })
}

#[allow(clippy::too_many_arguments)]
fn meta_body(
    theme: &Theme,
    is_dir: bool,
    name: &str,
    path: &str,
    kind: &str,
    size: u64,
    modified: Option<std::time::SystemTime>,
    items: Option<usize>,
    note: Option<&str>,
) -> Stateful<Div> {
    let icon_name = if is_dir { "folder" } else { "file-text" };
    let mut rows: Vec<(&str, String)> = vec![("Type", kind.to_string())];
    if is_dir {
        rows.push((
            "Contents",
            format!(
                "{} items",
                items.map(|n| n.to_string()).unwrap_or_else(|| "?".into())
            ),
        ));
    } else {
        rows.push(("Size", utils::format_size(size)));
    }
    if modified.is_some() {
        rows.push(("Modified", utils::format_modified(modified)));
    }
    rows.push(("Path", path.to_string()));
    if let Some(n) = note {
        rows.push(("Note", n.to_string()));
    }

    let rows_ui = rows
        .into_iter()
        .map(|(label, value)| {
            div()
                .id(format!("preview-row-{label}"))
                .flex()
                .flex_col()
                .gap(px(1.))
                .mb(px(8.))
                .child(
                    div()
                        .text_size(px(10.))
                        .text_color(theme.text_muted)
                        .child(label.to_string()),
                )
                .child(
                    div()
                        .text_size(px(12.))
                        .text_color(theme.text_secondary)
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .child(value),
                )
        })
        .collect::<Vec<_>>();

    div()
        .id("preview-meta")
        .flex_1()
        .overflow_y_scroll()
        .p(px(12.))
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .mb(px(10.))
                .child(icon(icon_name, 20., theme.accent))
                .child(
                    div()
                        .text_size(px(13.))
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .text_color(theme.text)
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .child(name.to_string()),
                ),
        )
        .children(rows_ui)
}
