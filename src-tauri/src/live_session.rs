//! Which session is live on F1 TV now, and when MultiViewer is ready to open it. MultiViewer has a link for
//! one particular session, but none for "the session of now". Only asked right after Companion started
//! MultiViewer (`start_multiviewer.rs`). F1 TV publishes no description of this address: anything
//! unexpected means that nothing opens, and you choose the session yourself.
//!
//! What we send: nothing but the question for the start page and the name `companion`, without an account.

use crate::common::http_client;
use crate::desktops::SystemWindow;
use serde_json::Value;
use std::time::Duration;

/// The start page of F1 TV, as someone without an account sees it.
pub const DEFAULT_URL: &str = "https://f1tv.formula1.com/2.0/A/ENG/WEB_DASH/ALL/PAGE/395/F1_TV_Pro_Annual/2";
/// F1 TV refuses a program that does not say what it is.
const USER_AGENT: &str = "companion";
const TIMEOUT: Duration = Duration::from_secs(15);
/// The broadcast starts before the session, and sessions run late.
const MARGIN_MS: i64 = 60 * 60 * 1000;

/// The number of the live Formula 1 session.
pub async fn find(url: &str, now_ms: i64) -> Result<Option<String>, String> {
    let response =
        http_client(TIMEOUT).get(url).header("User-Agent", USER_AGENT).send().await.map_err(|e| e.to_string())?;
    if !response.status().is_success() {
        return Err(format!("HTTP {}", response.status()));
    }
    Ok(live_now(&response.json().await.map_err(|e| e.to_string())?, now_ms))
}

/// Looks through the whole page, because the place of the live session on it changes. If there are more
/// (an extra show), the one that starts nearest to now.
pub fn live_now(page: &Value, now_ms: i64) -> Option<String> {
    let mut found = Vec::new();
    collect(page, now_ms, &mut found);
    found.into_iter().min_by_key(|(away, _)| *away).map(|(_, id)| id)
}

fn collect(value: &Value, now_ms: i64, found: &mut Vec<(i64, String)>) {
    match value {
        Value::Array(list) => list.iter().for_each(|v| collect(v, now_ms, found)),
        Value::Object(map) => {
            found.extend(live_item(value, now_ms));
            map.values().for_each(|v| collect(v, now_ms, found));
        }
        _ => {}
    }
}

fn live_item(item: &Value, now_ms: i64) -> Option<(i64, String)> {
    let meta = item.get("metadata")?;
    let emf = meta.get("emfAttributes")?;
    let series = [emf.get("Series"), item.pointer("/properties/0/series")];
    let f1 = series.into_iter().flatten().filter_map(Value::as_str).any(|s| s.eq_ignore_ascii_case("FORMULA 1"));
    if meta.get("contentSubtype").and_then(Value::as_str) != Some("LIVE") || !f1 {
        return None;
    }
    let (start, end) = (whole(emf.get("sessionStartDate"))?, whole(emf.get("sessionEndDate"))?);
    let id = whole(meta.get("contentId")).or_else(|| whole(item.get("id")))?;
    let on = id > 0 && now_ms >= start.saturating_sub(MARGIN_MS) && now_ms <= end.saturating_add(MARGIN_MS);
    on.then(|| (now_ms.saturating_sub(start).saturating_abs(), id.to_string()))
}

/// F1 TV sends numbers as numbers and as text.
fn whole(value: Option<&Value>) -> Option<i64> {
    match value? {
        Value::Number(n) => n.as_i64(),
        Value::String(s) => s.trim().parse().ok(),
        _ => None,
    }
}

/// MultiViewer answers before it is ready: at its start it first shows a small window while it looks for
/// an update, and starts again if there is one. A link that comes too early is lost. So we
/// wait for the real window, or if that is not recognised, until it has answered for a long time.
#[derive(Default)]
pub struct Readiness {
    answering: Duration,
    showing: Duration,
}

const STEADY: Duration = Duration::from_secs(2);
const LONG: Duration = Duration::from_secs(60);
const MAIN_WINDOW: (f64, f64) = (600.0, 400.0);

impl Readiness {
    /// One look, `since` after the previous one.
    pub fn look(&mut self, since: Duration, answers: bool, windows: &[SystemWindow]) -> bool {
        let main = windows.iter().any(|w| w.on_screen && w.rect.w >= MAIN_WINDOW.0 && w.rect.h >= MAIN_WINDOW.1);
        self.answering = if answers { self.answering + since } else { Duration::ZERO };
        self.showing = if answers && main { self.showing + since } else { Duration::ZERO };
        self.showing >= STEADY || self.answering >= LONG
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::Rect;
    use serde_json::json;

    const HOUR: i64 = 60 * 60 * 1000;
    const NOW: i64 = 1_800_000_000_000;

    fn item(id: &str, subtype: &str, series: &str, start: i64) -> Value {
        json!({ "id": id, "metadata": { "contentId": id.parse::<i64>().unwrap(), "contentSubtype": subtype,
            "emfAttributes": { "Series": series, "sessionStartDate": start, "sessionEndDate": (start + HOUR).to_string() } } })
    }

    fn page(items: &[Value]) -> Value {
        json!({ "resultObj": { "containers": [{ "retrieveItems": { "resultObj": { "containers": items } } }] } })
    }

    #[test]
    fn the_formula_1_session_that_is_on_now_is_found() {
        let items = [
            item("1", "REPLAY", "FORMULA 1", NOW),
            item("2", "LIVE", "FORMULA 2", NOW),
            item("3", "LIVE", "FORMULA 1", NOW + 24 * HOUR),
            item("4", "LIVE", "FORMULA 1", NOW - HOUR / 2),
            item("5", "LIVE", "FORMULA 1", NOW + HOUR / 4 * 3),
        ];
        assert_eq!(live_now(&page(&items), NOW).as_deref(), Some("4"));
        assert_eq!(live_now(&page(&items[..3]), NOW), None);
        // Shortly before the start the broadcast is already on.
        assert_eq!(live_now(&page(&items[4..]), NOW).as_deref(), Some("5"));
    }

    #[tokio::test]
    async fn the_question_says_who_asks_and_a_refusal_is_an_error() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let server = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/", server.local_addr().unwrap());
        let body = page(&[item("4", "LIVE", "FORMULA 1", NOW)]).to_string();
        let asked = tokio::spawn(async move {
            let mut asked = Vec::new();
            for status in ["200 OK", "403 Forbidden"] {
                let (mut socket, _) = server.accept().await.unwrap();
                let mut buffer = [0; 2048];
                let n = socket.read(&mut buffer).await.unwrap();
                asked.push(String::from_utf8_lossy(&buffer[..n]).to_lowercase());
                let head = format!("HTTP/1.1 {status}\r\ncontent-length: {}\r\nconnection: close\r\n\r\n", body.len());
                socket.write_all((head + &body).as_bytes()).await.unwrap();
            }
            asked
        });
        assert_eq!(find(&url, NOW).await, Ok(Some("4".to_string())));
        assert!(find(&url, NOW).await.is_err());
        assert!(asked.await.unwrap()[0].contains("user-agent: companion\r\n"));
    }

    #[test]
    fn an_unexpected_page_gives_nothing() {
        let mut odd = item("1", "LIVE", "FORMULA 1", NOW);
        odd["metadata"]["contentId"] = json!("1/../../settings");
        odd["id"] = json!("x");
        for body in [json!(null), json!([]), json!({ "metadata": 5 }), json!({ "metadata": {} }), page(&[odd])] {
            assert_eq!(live_now(&body, NOW), None, "{body}");
        }
    }

    #[test]
    fn a_link_waits_for_the_real_window_also_after_an_update() {
        let window = |w, h| [SystemWindow { rect: Rect::new(0.0, 0.0, w, h), on_screen: true }];
        let second = Duration::from_secs(1);
        let mut ready = Readiness::default();
        for _ in 0..10 {
            assert!(!ready.look(second, true, &window(300.0, 350.0)), "looks for an update");
        }
        assert!(!ready.look(second, true, &window(1200.0, 800.0)));
        assert!(!ready.look(second, false, &[]), "starts again");
        assert!(!ready.look(second, true, &window(1200.0, 800.0)));
        assert!(ready.look(second, true, &window(1200.0, 800.0)));
    }

    #[test]
    fn without_a_known_window_a_minute_of_answers_is_enough() {
        let mut ready = Readiness::default();
        let looks = (1..=70).find(|_| ready.look(Duration::from_secs(1), true, &[]));
        assert_eq!(looks, Some(60));
    }
}
