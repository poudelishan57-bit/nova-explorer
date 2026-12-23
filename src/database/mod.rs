//! SQLite-backed persistence (settings, window state, favorites, index).
//!
//! Planned for Phase 6. The database lives in the per-user application data
//! directory and is created lazily; the app must run fine without it.

#![allow(dead_code)] // Foundation module: persistence arrives in Phase 6.

