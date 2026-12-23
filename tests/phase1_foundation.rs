//! Cross-module integration tests for Phase 1 foundations.

use nova_explorer::{
    filesystem::{available_drives, home_dir_string, platform_name},
    navigation::{NavigationHistory, breadcrumb_segments},
    settings::{Settings, ThemeMode},
    ui::theme::{ACCENTS, Theme},
    utils::format_size,
};
use std::path::Path;

#[test]
fn navigation_history_walks_paths() {
    let mut history = NavigationHistory::new("/");
    history.push("/usr");
    history.push("/usr/local");
    assert!(history.back());
    assert_eq!(history.current(), Path::new("/usr"));
    assert!(history.up());
    assert_eq!(history.current(), Path::new("/"));
    assert!(!history.up());
}

#[test]
fn breadcrumbs_match_real_home() {
    let home = home_dir_string();
    let segments = breadcrumb_segments(Path::new(&home));
    assert!(!segments.is_empty());
    assert_eq!(segments[0], "/");
}

#[test]
fn drives_and_platform_are_real() {
    assert!(!available_drives().is_empty());
    assert!(!platform_name().is_empty());
}

#[test]
fn theme_matrix_is_complete() {
    for mode in [ThemeMode::Light, ThemeMode::Dark, ThemeMode::Gray] {
        for index in 0..ACCENTS.len() {
            let theme = Theme::new(mode, index);
            assert_eq!(theme.mode, mode);
        }
    }
}

#[test]
fn settings_clamp_and_cycle() {
    let mut settings = Settings::default();
    settings.sidebar_width = f32::INFINITY;
    settings.clamp_sidebar_width();
    assert_eq!(settings.sidebar_width, Settings::SIDEBAR_MAX_WIDTH);
    assert_ne!(settings.theme_mode.next(), settings.theme_mode);
}

#[test]
fn size_formatting_is_human_readable() {
    assert_eq!(format_size(0), "0 B");
    assert_eq!(format_size(2048), "2.0 KB");
    assert_eq!(format_size(3 * 1024 * 1024), "3.0 MB");
}
