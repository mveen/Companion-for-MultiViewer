//! Wat elke vraag aan MultiViewer nodig heeft: het antwoord lezen, en de naam van de klok.

use serde_json::Value;

/// De klok van Live Timing. MultiViewer 2.18 noemt `liveTimingClock` verouderd; de
/// vervanger is `f1LiveTimingClock`, met dezelfde inhoud. Door de alias staat het
/// antwoord bij beide onder `liveTimingClock`.
pub const CLOCK: &str = "liveTimingClock: f1LiveTimingClock";
/// Voor een MultiViewer die de nieuwe naam nog niet kent.
pub const OLD_CLOCK: &str = "liveTimingClock";

/// Leest een antwoord. Op een vraag met een onbekend onderdeel antwoordt MultiViewer met
/// HTTP 400 en een gewone GraphQL-fout: die geven we door, zodat een andere vraag kan volgen.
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
