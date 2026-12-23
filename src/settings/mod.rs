//! User preferences — persisted to the sectioned config file (Phase 6)
//! together with the settings UI. `from_config` / `apply_to` translate
//! between the typed [`Settings`] and the flat key/value store.

/// Color scheme of the application.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ThemeMode {
    Light,
    Dark,
    Gray,
}

impl ThemeMode {
    /// Cycle Light -> Dark -> Gray -> Light (used by the toolbar theme button).
    pub fn next(self) -> Self {
        match self {
            ThemeMode::Light => ThemeMode::Dark,
            ThemeMode::Dark => ThemeMode::Gray,
            ThemeMode::Gray => ThemeMode::Light,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            ThemeMode::Light => "Light",
            ThemeMode::Dark => "Dark",
            ThemeMode::Gray => "Gray",
        }
    }

    /// Parse the persisted key (`light` / `dark` / `gray`).
    pub fn from_key(key: &str) -> Option<Self> {
        match key {
            "light" => Some(ThemeMode::Light),
            "dark" => Some(ThemeMode::Dark),
            "gray" => Some(ThemeMode::Gray),
            _ => None,
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            ThemeMode::Light => "light",
            ThemeMode::Dark => "dark",
            ThemeMode::Gray => "gray",
        }
    }
}

/// All persisted-per-session user preferences.
#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub theme_mode: ThemeMode,
    /// Index into `ui::theme::ACCENTS`.
    pub accent_index: usize,
    /// Sidebar width in pixels.
    pub sidebar_width: f32,
    pub sidebar_collapsed: bool,
    /// Show dotfiles in listings and search results.
    pub show_hidden: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme_mode: ThemeMode::Dark,
            accent_index: 0,
            sidebar_width: 240.0,
            sidebar_collapsed: false,
            show_hidden: false,
        }
    }
}

impl Settings {
    pub const SIDEBAR_MIN_WIDTH: f32 = 170.0;
    pub const SIDEBAR_MAX_WIDTH: f32 = 420.0;
    pub const SIDEBAR_DEFAULT_WIDTH: f32 = 240.0;

    pub fn clamp_sidebar_width(&mut self) {
        self.sidebar_width = self
            .sidebar_width
            .clamp(Self::SIDEBAR_MIN_WIDTH, Self::SIDEBAR_MAX_WIDTH);
    }

    /// Load typed settings from the config store (missing keys keep the
    /// defaults, so a fresh or older config always starts clean).
    pub fn from_config(cfg: &crate::config::Config) -> Self {
        let mut s = Self::default();
        if let Some(theme) = cfg.settings.get("theme").and_then(|t| ThemeMode::from_key(t)) {
            s.theme_mode = theme;
        }
        let accent = cfg.get_usize("accent", s.accent_index);
        if accent < crate::ui::theme::ACCENTS.len() {
            s.accent_index = accent;
        }
        s.sidebar_width = cfg.get_f32("sidebar_width", s.sidebar_width);
        s.sidebar_collapsed = cfg.get_bool("sidebar_collapsed", s.sidebar_collapsed);
        s.show_hidden = cfg.get_bool("show_hidden", s.show_hidden);
        s.clamp_sidebar_width();
        s
    }

    /// Write the typed settings into the config store (other sections —
    /// recent, favorites — are left untouched).
    pub fn apply_to(&self, cfg: &mut crate::config::Config) {
        cfg.set("theme", self.theme_mode.key());
        cfg.set("accent", self.accent_index.to_string());
        cfg.set("sidebar_width", format!("{}", self.sidebar_width));
        cfg.set("sidebar_collapsed", self.sidebar_collapsed.to_string());
        cfg.set("show_hidden", self.show_hidden.to_string());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn theme_cycle_covers_all_modes() {
        let mut mode = ThemeMode::Dark;
        mode = mode.next();
        assert_eq!(mode, ThemeMode::Gray);
        mode = mode.next();
        assert_eq!(mode, ThemeMode::Light);
        mode = mode.next();
        assert_eq!(mode, ThemeMode::Dark);
    }

    #[test]
    fn settings_round_trip_through_config() {
        let mut cfg = crate::config::Config::default();
        let mut s = Settings::default();
        s.theme_mode = ThemeMode::Gray;
        s.accent_index = 2;
        s.sidebar_width = 300.0;
        s.show_hidden = true;
        s.apply_to(&mut cfg);

        let loaded = Settings::from_config(&cfg);
        assert_eq!(loaded, s);

        // A fresh config falls back to defaults.
        assert_eq!(Settings::from_config(&crate::config::Config::default()), Settings::default());
        // Garbage values never break loading.
        let mut bad = crate::config::Config::default();
        bad.set("theme", "plaid");
        bad.set("accent", "999");
        bad.set("sidebar_width", "wide");
        assert_eq!(Settings::from_config(&bad), Settings::default());
    }

    #[test]
    fn theme_keys_round_trip() {
        for mode in [ThemeMode::Light, ThemeMode::Dark, ThemeMode::Gray] {
            assert_eq!(ThemeMode::from_key(mode.key()), Some(mode));
        }
        assert_eq!(ThemeMode::from_key("nope"), None);
    }

    #[test]
    fn sidebar_width_is_clamped() {
        let mut s = Settings::default();
        s.sidebar_width = 10.0;
        s.clamp_sidebar_width();
        assert_eq!(s.sidebar_width, Settings::SIDEBAR_MIN_WIDTH);
        s.sidebar_width = 5000.0;
        s.clamp_sidebar_width();
        assert_eq!(s.sidebar_width, Settings::SIDEBAR_MAX_WIDTH);
    }
}
