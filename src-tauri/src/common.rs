//! Small helpers that several parts use.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// This computer's clock, in ms since 1970.
pub fn epoch_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

/// A connection that gives up after `timeout`.
pub fn http_client(timeout: Duration) -> reqwest::Client {
    reqwest::Client::builder().timeout(timeout).build().expect("could not create the http client")
}
