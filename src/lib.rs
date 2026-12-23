//! NOVA Explorer — a fast, modern file manager.
//!
//! The crate is split into independent modules so that UI code, filesystem
//! access, and background operations stay decoupled (see `docs/architecture`
//! notes in DEVELOPMENT.md). The binary entry point lives in `main.rs`.

pub mod app;
pub mod archive;
pub mod config;
pub mod database;
pub mod filesystem;
pub mod indexing;
pub mod navigation;
pub mod operations;
pub mod preview;
pub mod properties;
pub mod search;
pub mod settings;
pub mod shortcuts;
pub mod tabs;
pub mod thumbnails;
pub mod ui;
pub mod utils;
pub mod windows;
