//! Embedded SVG icon set and the GPUI asset source that serves it.
//!
//! Icons are feather-style outlines using `currentColor`, so calling
//! `.text_color(..)` on the rendered element tints them to the theme.

use anyhow::Result;
use gpui::{AssetSource, Hsla, SharedString, IntoElement, Styled, px, svg};
use std::borrow::Cow;

/// Serves files from `assets/` via `include_bytes!` — no external files are
/// needed at runtime, which keeps portable builds self-contained.
pub struct NovaAssets;

impl AssetSource for NovaAssets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        let bytes: &'static [u8] = match path {
            "icons/chevron-left.svg" => include_bytes!("../../assets/icons/chevron-left.svg"),
            "icons/chevron-right.svg" => include_bytes!("../../assets/icons/chevron-right.svg"),
            "icons/chevron-up.svg" => include_bytes!("../../assets/icons/chevron-up.svg"),
            "icons/refresh.svg" => include_bytes!("../../assets/icons/refresh.svg"),
            "icons/search.svg" => include_bytes!("../../assets/icons/search.svg"),
            "icons/plus.svg" => include_bytes!("../../assets/icons/plus.svg"),
            "icons/close.svg" => include_bytes!("../../assets/icons/close.svg"),
            "icons/menu.svg" => include_bytes!("../../assets/icons/menu.svg"),
            "icons/home.svg" => include_bytes!("../../assets/icons/home.svg"),
            "icons/monitor.svg" => include_bytes!("../../assets/icons/monitor.svg"),
            "icons/download.svg" => include_bytes!("../../assets/icons/download.svg"),
            "icons/file-text.svg" => include_bytes!("../../assets/icons/file-text.svg"),
            "icons/image.svg" => include_bytes!("../../assets/icons/image.svg"),
            "icons/music.svg" => include_bytes!("../../assets/icons/music.svg"),
            "icons/video.svg" => include_bytes!("../../assets/icons/video.svg"),
            "icons/hard-drive.svg" => include_bytes!("../../assets/icons/hard-drive.svg"),
            "icons/star.svg" => include_bytes!("../../assets/icons/star.svg"),
            "icons/trash.svg" => include_bytes!("../../assets/icons/trash.svg"),
            "icons/folder.svg" => include_bytes!("../../assets/icons/folder.svg"),
            "icons/clock.svg" => include_bytes!("../../assets/icons/clock.svg"),
            "icons/globe.svg" => include_bytes!("../../assets/icons/globe.svg"),
            "icons/sun.svg" => include_bytes!("../../assets/icons/sun.svg"),
            "icons/moon.svg" => include_bytes!("../../assets/icons/moon.svg"),
            "icons/nova-mark.svg" => include_bytes!("../../assets/icons/nova-mark.svg"),
            "icons/edit.svg" => include_bytes!("../../assets/icons/edit.svg"),
            "icons/grid.svg" => include_bytes!("../../assets/icons/grid.svg"),
            "icons/list.svg" => include_bytes!("../../assets/icons/list.svg"),
            "icons/eye.svg" => include_bytes!("../../assets/icons/eye.svg"),
            "icons/split.svg" => include_bytes!("../../assets/icons/split.svg"),
            "icons/archive.svg" => include_bytes!("../../assets/icons/archive.svg"),
            _ => return Ok(None),
        };
        Ok(Some(Cow::Borrowed(bytes)))
    }

    fn list(&self, _path: &str) -> Result<Vec<SharedString>> {
        Ok(Vec::new())
    }
}

/// Build an icon element from the embedded set, e.g. `icon("home", 16., color)`.
pub fn icon(name: &str, size: f32, color: impl Into<Hsla>) -> impl IntoElement {
    svg()
        .path(format!("icons/{name}.svg"))
        .size(px(size))
        .text_color(color)
}
