//! Theme system: color palettes for the light, dark and gray schemes plus
//! the selectable accent colors.
//!
//! Colors follow a Windows 11-inspired neutral palette. All colors are plain
//! `Hsla` values so they can be handed straight to GPUI.

use crate::settings::ThemeMode;
use gpui::{Hsla, rgb};

/// Selectable accent colors (name, 0xRRGGBB).
pub const ACCENTS: [(&str, u32); 6] = [
    ("Blue", 0x0078d4),
    ("Purple", 0x8b5cf6),
    ("Teal", 0x0d9488),
    ("Rose", 0xe11d48),
    ("Amber", 0xd97706),
    ("Green", 0x16a34a),
];

/// A complete color palette for one theme mode + accent combination.
#[derive(Clone, Debug)]
pub struct Theme {
    pub mode: ThemeMode,
    /// Main window / file list background.
    pub content_bg: Hsla,
    /// Sidebar background.
    pub sidebar_bg: Hsla,
    /// Toolbar and tab strip background.
    pub chrome_bg: Hsla,
    /// Raised surfaces: active tab, cards.
    pub surface: Hsla,
    /// Text fields.
    pub input_bg: Hsla,
    /// Borders and separators.
    pub border: Hsla,
    /// Primary text.
    pub text: Hsla,
    /// Secondary text.
    pub text_secondary: Hsla,
    /// Muted / placeholder text.
    pub text_muted: Hsla,
    /// Subtle hover overlay.
    pub hover: Hsla,
    /// Accent color.
    pub accent: Hsla,
    /// Accent color on hover (slightly brighter/darker).
    pub accent_hover: Hsla,
    /// Text drawn on solid accent fills.
    pub on_accent: Hsla,
    /// Translucent accent used for selected rows.
    pub accent_soft: Hsla,
    /// Focus ring color.
    pub focus_ring: Hsla,
}

fn c(hex: u32) -> Hsla {
    rgb(hex).into()
}

fn lighten(color: Hsla, amount: f32) -> Hsla {
    Hsla {
        l: (color.l + amount).clamp(0.0, 1.0),
        ..color
    }
}

fn darken(color: Hsla, amount: f32) -> Hsla {
    Hsla {
        l: (color.l - amount).clamp(0.0, 1.0),
        ..color
    }
}

impl Theme {
    pub fn new(mode: ThemeMode, accent_index: usize) -> Self {
        let accent = c(ACCENTS[accent_index.min(ACCENTS.len() - 1)].1);

        match mode {
            ThemeMode::Dark => Self {
                mode,
                content_bg: c(0x1f1f1f),
                sidebar_bg: c(0x272727),
                chrome_bg: c(0x2b2b2b),
                surface: c(0x2f2f2f),
                input_bg: c(0x383838),
                border: c(0x3f3f3f),
                text: c(0xffffff),
                text_secondary: c(0xc9c9c9),
                text_muted: c(0x8f8f8f),
                hover: Hsla {
                    a: 0.07,
                    ..c(0xffffff)
                },
                accent,
                accent_hover: lighten(accent, 0.10),
                on_accent: c(0xffffff),
                accent_soft: Hsla {
                    a: 0.22,
                    ..accent
                },
                focus_ring: Hsla {
                    a: 0.75,
                    ..accent
                },
            },
            ThemeMode::Light => Self {
                mode,
                content_bg: c(0xffffff),
                sidebar_bg: c(0xf9f9f9),
                chrome_bg: c(0xf3f3f3),
                surface: c(0xffffff),
                input_bg: c(0xffffff),
                border: c(0xe4e4e4),
                text: c(0x1b1b1b),
                text_secondary: c(0x5c5c5c),
                text_muted: c(0x8c8c8c),
                hover: Hsla {
                    a: 0.05,
                    ..c(0x000000)
                },
                accent,
                accent_hover: darken(accent, 0.08),
                on_accent: c(0xffffff),
                accent_soft: Hsla {
                    a: 0.14,
                    ..accent
                },
                focus_ring: Hsla {
                    a: 0.65,
                    ..accent
                },
            },
            ThemeMode::Gray => Self {
                mode,
                content_bg: c(0x2a2a2a),
                sidebar_bg: c(0x323232),
                chrome_bg: c(0x323232),
                surface: c(0x383838),
                input_bg: c(0x3d3d3d),
                border: c(0x474747),
                text: c(0xececec),
                text_secondary: c(0xb4b4b4),
                text_muted: c(0x8a8a8a),
                hover: Hsla {
                    a: 0.08,
                    ..c(0xffffff)
                },
                accent,
                accent_hover: lighten(accent, 0.08),
                on_accent: c(0xffffff),
                accent_soft: Hsla {
                    a: 0.24,
                    ..accent
                },
                focus_ring: Hsla {
                    a: 0.75,
                    ..accent
                },
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_mode_builds_with_every_accent() {
        for mode in [ThemeMode::Light, ThemeMode::Dark, ThemeMode::Gray] {
            for i in 0..ACCENTS.len() {
                let theme = Theme::new(mode, i);
                assert_eq!(theme.mode, mode);
            }
        }
    }

    #[test]
    fn out_of_range_accent_falls_back() {
        let theme = Theme::new(ThemeMode::Dark, 999);
        // Falls back to the last accent rather than panicking.
        let expected: Hsla = rgb(ACCENTS[ACCENTS.len() - 1].1).into();
        assert_eq!(theme.accent, expected);
    }
}
