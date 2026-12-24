//! What every query to MultiViewer needs: reading the answer, and the name of the clock.

use serde_json::Value;

/// The Live Timing clock. MultiViewer 2.18 calls `liveTimingClock` deprecated; the
/// replacement is `f1LiveTimingClock`, with the same content. Thanks to the alias, the answer
/// is under `liveTimingClock` for both.
pub const CLOCK: &str = "liveTimingClock: f1LiveTimingClock";
/// For a MultiViewer that does not know the new name yet.
pub const OLD_CLOCK: &str = "liveTimingClock";

/// Reads an answer. To a query with an unknown part MultiViewer answers with HTTP 400 and an
/// ordinary GraphQL error: we pass that on, so that another query can follow.
pub async fn read(response: reqwest::Response) -> Result<Value, String> {
    let status = response.status();
    if status.is_success() {
        return response.json().await.map_err(|e| e.to_string());
    }
    if status == reqwest::StatusCode::BAD_REQUEST
        && let Ok(body) = response.json::<Value>().await
        && body.get("errors").is_some()
    {
        return Ok(body);
    }
    Err(format!("HTTP {status}"))
}
