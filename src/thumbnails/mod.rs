//! Asynchronous thumbnail generation and caching.
//!
//! Planned for Phases 4/7: decode off the UI thread, cache on disk, and
//! cancel requests that scroll out of view.

#![allow(dead_code)] // Foundation module: UI wiring arrives in Phase 4.

