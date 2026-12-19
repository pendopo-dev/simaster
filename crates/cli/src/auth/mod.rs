//! Local SIMASTER web session authentication.

pub(crate) mod store;
pub mod web;

use std::time::{Duration, SystemTime, UNIX_EPOCH};

fn unix_time() -> Duration {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
}
