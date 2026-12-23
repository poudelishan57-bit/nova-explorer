//! NOVA Explorer binary entry point.
//!
//! All application logic lives in the `nova_explorer` library crate so it can
//! be exercised by integration tests in `tests/`.

use nova_explorer::app::NovaApp;

fn main() {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info"))
        .format_timestamp_millis()
        .init();

    log::info!("NOVA Explorer starting");
    NovaApp::init();
}
