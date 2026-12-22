//! Kleine hulpjes die meerdere onderdelen gebruiken.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// De klok van deze computer, in ms sinds 1970.
pub fn epoch_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

/// Een verbinding die na `timeout` opgeeft.
pub fn http_client(timeout: Duration) -> reqwest::Client {
    reqwest::Client::builder().timeout(timeout).build().expect("http-client kon niet worden aangemaakt")
}
