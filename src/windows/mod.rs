//! Windows-specific integration: shell integration, drive letters, file
//! associations, context menus and installer hooks.
//!
//! Everything in this module is gated behind `cfg(windows)` so the crate
//! builds and runs on other platforms for development and CI.

/// Human-readable OS name used in the welcome screen.
pub fn os_label() -> &'static str {
    if cfg!(windows) {
        "Windows"
    } else if cfg!(target_os = "macos") {
        "macOS"
    } else {
        "Linux"
    }
}

/// Whether this build targets Windows (used to gate UI affordances such as
/// the Recycle Bin entry).
pub fn is_windows() -> bool {
    cfg!(windows)
}
