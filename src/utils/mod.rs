//! Small shared helpers (size formatting, date formatting, string utilities).

#![allow(dead_code)] // Consumers arrive progressively across phases.

use std::time::SystemTime;

/// `YYYY-MM-DD HH:MM` in the machine's local time zone; empty when the
/// modification time is unavailable (e.g. broken symlinks).
pub fn format_modified(time: Option<SystemTime>) -> String {
    let Some(time) = time else {
        return String::new();
    };
    let datetime: chrono::DateTime<chrono::Local> = time.into();
    datetime.format("%Y-%m-%d %H:%M").to_string()
}

/// Format a byte count the way file managers do: `1.2 MB`, `340 KB`, `12 B`.
pub fn format_size(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if value >= 100.0 {
        format!("{value:.0} {}", UNITS[unit])
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modified_dates_format() {
        assert_eq!(format_modified(None), "");
        let now = format_modified(Some(std::time::SystemTime::now()));
        // "YYYY-MM-DD HH:MM" — 16 characters.
        assert_eq!(now.len(), 16, "unexpected date format: {now}");
    }

    #[test]
    fn sizes_format_correctly() {
        assert_eq!(format_size(0), "0 B");
        assert_eq!(format_size(512), "512 B");
        assert_eq!(format_size(1024), "1.0 KB");
        assert_eq!(format_size(1536), "1.5 KB");
        assert_eq!(format_size(1024 * 1024 * 5), "5.0 MB");
        assert_eq!(format_size(1024 * 1024 * 1024 * 3), "3.0 GB");
    }
}
