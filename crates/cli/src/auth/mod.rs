//! Local SIMASTER web session authentication.

mod browser;
pub mod oauth;
pub mod password;
pub(crate) mod store;
pub mod web;

use std::time::{Duration, SystemTime, UNIX_EPOCH};

fn unix_time() -> Duration {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
}
