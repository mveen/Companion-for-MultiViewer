//! The queries to MultiViewer about Live Timing, and what is missing from the answer.

use crate::common::http_client;
use crate::contract::{self, Issue};
use crate::graphql::{self, CLOCK, OLD_CLOCK};
use serde_json::{json, Value};
use std::time::{Duration, Instant};

/// If only a more basic query works, we try the full one again after this time: perhaps
/// MultiViewer only faltered briefly.
const RECHECK: Duration = Duration::from_secs(60);
const REQUEST_TIMEOUT: Duration = Duration::from_secs(3);
/// What we ask of MultiViewer. `TimingStats` (best sector times, for the qualifying knockout
/// board) and the player clock are extras: if a query gives errors, we try the next one, so
/// that the rest simply keeps working.
const TOPICS: &str = "TrackStatus SessionStatus SessionInfo \
     RaceControlMessages DriverList TimingData TimingAppData LapCount ExtrapolatedClock";
/// Speeds of all cars: large, and only needed for the crash detection. Without a visible
/// overlay we do not ask for it.
const CAR_DATA: &str = " CarData";
const CLOCK_FIELDS: &str = "{ paused systemTime trackTime }";

/// From this query on the best sector times are missing, and from this one on the clock too.
const WITHOUT_STATS: usize = 2;
const WITHOUT_CLOCK: usize = 4;

fn queries(active: bool) -> [String; 5] {
    let cars = if active { CAR_DATA } else { "" };
    [
        format!("{{ f1LiveTimingState {{ {TOPICS}{cars} TimingStats }} {CLOCK} {CLOCK_FIELDS} }}"),
        format!("{{ f1LiveTimingState {{ {TOPICS}{cars} TimingStats }} {OLD_CLOCK} {CLOCK_FIELDS} }}"),
        format!("{{ f1LiveTimingState {{ {TOPICS}{cars} }} {CLOCK} {CLOCK_FIELDS} }}"),
        format!("{{ f1LiveTimingState {{ {TOPICS}{cars} }} {OLD_CLOCK} {CLOCK_FIELDS} }}"),
        format!("{{ f1LiveTimingState {{ {TOPICS}{cars} }} }}"),
    ]
}

/// The address of MultiViewer and the connection to it. Cheap to copy, for a query in the
/// background.
#[derive(Clone)]
pub struct Link {
    http: reqwest::Client,
    url: String,
}

impl Link {
    /// Asks one query.
    pub async fn ask(&self, query: &str) -> Result<Value, String> {
        let response = self
            .http
            .post(&self.url)
            .json(&json!({ "query": query }))
            .send()
            .await
            .map_err(|e| e.to_string())?;
        graphql::read(response).await
    }
}

/// The connection to MultiViewer.
pub struct MultiViewer {
    link: Link,
    /// The first query that MultiViewer answered without errors; that is where we start next
    /// time.
    working: usize,
    /// When we last started with the full query.
    full_try: Instant,
    recheck: Duration,
}

impl MultiViewer {
    pub fn new(url: String) -> Self {
        MultiViewer { link: Link { http: http_client(REQUEST_TIMEOUT), url }, working: 0, full_try: Instant::now(), recheck: RECHECK }
    }

    /// With a shorter waiting time (for tests).
    pub fn with_recheck(url: String, recheck: Duration) -> Self {
        MultiViewer { recheck, ..MultiViewer::new(url) }
    }

    /// Fetches `f1LiveTimingState`, with `liveTimingClock` merged into it.
    pub async fn fetch(&mut self, active: bool) -> Result<Value, String> {
        let queries = queries(active);
        let full = self.working == 0 || self.full_try.elapsed() >= self.recheck;
        let start = if full { 0 } else { self.working };
        if full {
            self.full_try = Instant::now();
        }
        let mut body = Value::Null;
        for (i, query) in queries.iter().enumerate().skip(start) {
            body = self.ask(query).await?;
            if body.get("errors").is_none() {
                self.working = i;
                break;
            }
        }
        if let Some(errors) = body.get("errors") {
            // Try everything again next time: perhaps it was a temporary error.
            self.working = 0;
            return Err(format!("GraphQL: {errors}"));
        }
        // Take it out, do not copy it: the answer is large and comes four times a second.
        let mut state = body.pointer_mut("/data/f1LiveTimingState").map(Value::take).unwrap_or(Value::Null);
        if let (Some(object), Some(clock)) = (state.as_object_mut(), body.pointer_mut("/data/liveTimingClock")) {
            object.insert("liveTimingClock".to_string(), clock.take());
        }
        Ok(state)
    }

    /// Asks one query.
    pub async fn ask(&self, query: &str) -> Result<Value, String> {
        self.link.ask(query).await
    }

    /// For a query that the next measurement does not have to wait for.
    pub fn link(&self) -> Link {
        self.link.clone()
    }

    /// What is missing in this measurement, including queries that MultiViewer refused.
    /// `active`: without a visible overlay we do not ask for `CarData`, so it is rightly
    /// missing.
    pub fn missing(&self, state: &Value, active: bool) -> Vec<Issue> {
        if !contract::has_session(state) {
            return Vec::new();
        }
        let mut issues = contract::check(state);
        if !active {
            issues.retain(|i| *i != Issue::CarData);
        }
        if self.working >= WITHOUT_STATS {
            issues.push(Issue::TimingStats);
        }
        if self.working >= WITHOUT_CLOCK {
            issues.push(Issue::Clock);
        }
        issues
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn missing(state: &Value, working: usize, active: bool) -> Vec<Issue> {
        MultiViewer { working, ..MultiViewer::new(String::new()) }.missing(state, active)
    }

    #[test]
    fn car_data_is_not_missed_while_no_overlay_asks_for_it() {
        let state = json!({ "TrackStatus": { "Status": "1" }, "SessionStatus": { "Status": "Started" } });
        assert!(missing(&state, 0, true).contains(&Issue::CarData));
        assert!(!missing(&state, 0, false).contains(&Issue::CarData));
        assert!(missing(&state, 0, false).contains(&Issue::Drivers));
    }

    #[test]
    fn refused_extras_are_named() {
        let state = json!({ "TrackStatus": { "Status": "1" } });
        // Only the old name of the clock: nothing is missing.
        let old_clock = missing(&state, 1, true);
        assert!(!old_clock.contains(&Issue::TimingStats) && !old_clock.contains(&Issue::Clock));
        let issues = missing(&state, WITHOUT_CLOCK, true);
        assert!(issues.contains(&Issue::TimingStats) && issues.contains(&Issue::Clock));
        assert!(missing(&Value::Null, WITHOUT_CLOCK, true).is_empty());
    }
}
