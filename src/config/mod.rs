//! Tiny sectioned config file — settings, recent files and favorites —
//! hand-rolled so NOVA Explorer stays dependency-free (no serde).
//!
//! Format (UTF-8 text, written atomically via a temp file + rename):
//!
//! ```text
//! [settings]
//! theme=dark
//! show_hidden=false
//! [recent]
//! /home/user/notes.txt
//! [favorites]
//! /home/user/Documents
//! ```
//!
//! Unknown keys and malformed lines are ignored, so a newer config never
//! breaks an older build. All functions take an explicit path for tests;
//! `default_path()` returns the per-user location.

use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};

/// Maximum recent entries kept (most-recent first).
pub const RECENT_CAP: usize = 20;

/// Parsed config: flat `[settings]` key/values plus ordered path lists.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Config {
    pub settings: BTreeMap<String, String>,
    pub recent: Vec<PathBuf>,
    pub favorites: Vec<PathBuf>,
}

impl Config {
    pub fn get_bool(&self, key: &str, default: bool) -> bool {
        match self.settings.get(key).map(String::as_str) {
            Some("true") => true,
            Some("false") => false,
            _ => default,
        }
    }

    pub fn get_f32(&self, key: &str, default: f32) -> f32 {
        self.settings
            .get(key)
            .and_then(|v| v.parse::<f32>().ok())
            .filter(|v| v.is_finite())
            .unwrap_or(default)
    }

    pub fn get_usize(&self, key: &str, default: usize) -> usize {
        self.settings
            .get(key)
            .and_then(|v| v.parse::<usize>().ok())
            .unwrap_or(default)
    }

    pub fn set(&mut self, key: &str, value: impl Into<String>) {
        self.settings.insert(key.to_string(), value.into());
    }

    /// Record a file in the MRU list: moves it to the front, dedupes and
    /// caps at [`RECENT_CAP`]. Folders are ignored (Recent = files).
    pub fn push_recent(&mut self, path: &Path) {
        if !path.is_file() {
            return;
        }
        self.recent.retain(|p| p != path);
        self.recent.insert(0, path.to_path_buf());
        self.recent.truncate(RECENT_CAP);
    }

    pub fn is_favorite(&self, path: &Path) -> bool {
        self.favorites.iter().any(|p| p == path)
    }

    /// Add the path to favorites; returns true when it was added
    /// (false = it was already there and got removed).
    pub fn toggle_favorite(&mut self, path: &Path) -> bool {
        if let Some(ix) = self.favorites.iter().position(|p| p == path) {
            self.favorites.remove(ix);
            false
        } else {
            self.favorites.push(path.to_path_buf());
            true
        }
    }

    /// Serialize to the on-disk format.
    pub fn to_text(&self) -> String {
        let mut out = String::from("[settings]\n");
        for (key, value) in &self.settings {
            out.push_str(&format!("{key}={value}\n"));
        }
        out.push_str("[recent]\n");
        for path in &self.recent {
            out.push_str(&path.to_string_lossy());
            out.push('\n');
        }
        out.push_str("[favorites]\n");
        for path in &self.favorites {
            out.push_str(&path.to_string_lossy());
            out.push('\n');
        }
        out
    }

    /// Parse the on-disk format. Lines before any section header are
    /// ignored; malformed `key=value` lines in `[settings]` are skipped.
    pub fn from_text(text: &str) -> Config {
        let mut cfg = Config::default();
        let mut section = String::new();
        for raw in text.lines() {
            let line = raw.trim_end();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if let Some(name) = line.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
                section = name.to_string();
                continue;
            }
            match section.as_str() {
                "settings" => {
                    if let Some((key, value)) = line.split_once('=') {
                        cfg.settings
                            .insert(key.trim().to_string(), value.trim().to_string());
                    }
                }
                "recent" => cfg.recent.push(PathBuf::from(line)),
                "favorites" => cfg.favorites.push(PathBuf::from(line)),
                _ => {}
            }
        }
        cfg.recent.truncate(RECENT_CAP);
        cfg
    }
}

/// Per-user config location: `$XDG_CONFIG_HOME/nova-explorer/config` or
/// `~/.config/nova-explorer/config` on Unix, `%APPDATA%\NOVA\config` on
/// Windows. Falls back to `~/.nova-explorer-config` when home is unknown.
pub fn default_path() -> PathBuf {
    // Portable mode: a NOVA-Explorer.portable marker beside the executable
    // keeps configuration next to it (see README "Portable" section).
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
        && dir.join("NOVA-Explorer.portable").is_file()
    {
        return dir.join("NOVA-Explorer.config");
    }
    if cfg!(windows) {
        if let Some(appdata) = std::env::var_os("APPDATA") {
            return PathBuf::from(appdata).join("NOVA").join("config");
        }
    } else if let Some(xdg) = std::env::var_os("XDG_CONFIG_HOME")
        && !xdg.is_empty()
    {
        return PathBuf::from(xdg).join("nova-explorer").join("config");
    }
    crate::filesystem::home_dir()
        .join(".config")
        .join("nova-explorer")
        .join("config")
}

/// Load the config; missing file or I/O errors yield defaults (a fresh
/// install must never fail to start).
pub fn load(path: &Path) -> Config {
    match std::fs::read_to_string(path) {
        Ok(text) => Config::from_text(&text),
        Err(_) => Config::default(),
    }
}

/// Save the config atomically (temp file + rename) so a crash mid-write
/// cannot corrupt the previous state.
pub fn save(path: &Path, cfg: &Config) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, cfg.to_text())?;
    std::fs::rename(&tmp, path)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_cfg(tag: &str) -> PathBuf {
        std::env::temp_dir().join(format!("nova-cfg-{tag}-{}.conf", std::process::id()))
    }

    #[test]
    fn round_trip_preserves_everything() {
        let mut cfg = Config::default();
        cfg.set("theme", "gray");
        cfg.set("show_hidden", "true");
        cfg.set("sidebar_width", "300");
        cfg.recent.push(PathBuf::from("/a/one.txt"));
        cfg.recent.push(PathBuf::from("/a/two.txt"));
        cfg.favorites.push(PathBuf::from("/home/user/Documents"));

        let parsed = Config::from_text(&cfg.to_text());
        assert_eq!(parsed, cfg);
        assert_eq!(parsed.get_bool("show_hidden", false), true);
        assert_eq!(parsed.get_f32("sidebar_width", 0.0), 300.0);
        assert_eq!(parsed.get_bool("missing", false), false);
        assert_eq!(parsed.get_f32("bad", 240.0), 240.0);
    }

    #[test]
    fn parser_ignores_garbage_and_unknown_sections() {
        let text = "\nnot a section\n[settings]\ntheme=dark\nbroken line\n\
                    [future]\nwhatever=1\n[recent]\n/x/y.txt\n";
        let cfg = Config::from_text(text);
        assert_eq!(cfg.settings.get("theme").map(String::as_str), Some("dark"));
        assert_eq!(cfg.settings.len(), 1);
        assert_eq!(cfg.recent, vec![PathBuf::from("/x/y.txt")]);
    }

    #[test]
    fn recent_is_mru_capped_and_files_only() {
        let dir = std::env::temp_dir().join(format!("nova-mru-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let f1 = dir.join("one.txt");
        let f2 = dir.join("two.txt");
        std::fs::write(&f1, b"1").unwrap();
        std::fs::write(&f2, b"2").unwrap();

        let mut cfg = Config::default();
        cfg.push_recent(&f1);
        cfg.push_recent(&f2);
        cfg.push_recent(&f1); // re-open moves it back to the front
        assert_eq!(cfg.recent, vec![f1.clone(), f2.clone()]);

        cfg.push_recent(&dir); // folders are ignored
        assert_eq!(cfg.recent.len(), 2);

        for i in 0..RECENT_CAP + 5 {
            let p = dir.join(format!("f{i}.txt"));
            std::fs::write(&p, b"x").unwrap();
            cfg.push_recent(&p);
        }
        assert_eq!(cfg.recent.len(), RECENT_CAP);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn favorites_toggle() {
        let path = PathBuf::from("/home/user/Documents");
        let mut cfg = Config::default();
        assert!(cfg.toggle_favorite(&path));
        assert!(cfg.is_favorite(&path));
        assert!(!cfg.toggle_favorite(&path), "second toggle removes");
        assert!(!cfg.is_favorite(&path));
    }

    #[test]
    fn save_and_load_through_the_filesystem() {
        let path = temp_cfg("round");
        let _ = std::fs::remove_file(&path);
        assert_eq!(load(&path), Config::default(), "missing file = defaults");

        let mut cfg = Config::default();
        cfg.set("theme", "light");
        cfg.favorites.push(PathBuf::from("/z"));
        save(&path, &cfg).unwrap();
        assert_eq!(load(&path), cfg);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn portable_marker_moves_config_beside_the_exe() {
        let exe = std::env::current_exe().expect("current exe");
        let dir = exe.parent().expect("exe dir").to_path_buf();
        let marker = dir.join("NOVA-Explorer.portable");
        let portable_cfg = dir.join("NOVA-Explorer.config");
        let _ = std::fs::remove_file(&marker); // clean slate
        assert_ne!(default_path(), portable_cfg, "normal path without marker");

        std::fs::write(&marker, b"portable").expect("write marker");
        assert_eq!(default_path(), portable_cfg, "marker redirects config");

        let _ = std::fs::remove_file(&marker);
        assert_ne!(default_path(), portable_cfg, "removing marker restores path");
    }
}
