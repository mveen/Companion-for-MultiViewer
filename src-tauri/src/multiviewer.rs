//! De vragen aan MultiViewer over Live Timing, en wat er aan het antwoord ontbreekt.

use crate::common::http_client;
use crate::contract::{self, Issue};
use crate::graphql::{self, CLOCK, OLD_CLOCK};
use serde_json::{json, Value};
use std::time::{Duration, Instant};

/// Werkt alleen een kalere vraag, dan proberen we na deze tijd weer de volledige: misschien
/// haperde MultiViewer maar even.
const RECHECK: Duration = Duration::from_secs(60);
const REQUEST_TIMEOUT: Duration = Duration::from_secs(3);
/// Wat we van MultiViewer vragen. `TimingStats` (beste sectortijden, voor het
/// kwalificatie-afvalbord) en de spelerklok zijn extra: geeft een vraag fouten,
/// dan proberen we de volgende, zodat de rest gewoon blijft werken.
const TOPICS: &str = "TrackStatus SessionStatus SessionInfo \
     RaceControlMessages DriverList TimingData TimingAppData LapCount ExtrapolatedClock";
/// Snelheden van alle auto's: groot, en alleen nodig voor de crashdetectie.
/// Zonder zichtbare overlay vragen we het niet.
const CAR_DATA: &str = " CarData";
const CLOCK_FIELDS: &str = "{ paused systemTime trackTime }";

/// Vanaf deze vraag ontbreken de beste sectortijden, en vanaf deze ook de klok.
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

/// Het adres van MultiViewer en de verbinding ernaartoe. Goedkoop te kopiëren, voor een vraag
/// op de achtergrond.
#[derive(Clone)]
pub struct Link {
    http: reqwest::Client,
    url: String,
}

impl Link {
    /// Stelt één vraag.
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

/// De verbinding met MultiViewer.
pub struct MultiViewer {
    link: Link,
    /// De eerste vraag die MultiViewer zonder fouten beantwoordde; daar beginnen we de
    /// volgende keer.
    working: usize,
    /// Wanneer we voor het laatst met de volledige vraag begonnen.
    full_try: Instant,
    recheck: Duration,
}

impl MultiViewer {
    pub fn new(url: String) -> Self {
        MultiViewer { link: Link { http: http_client(REQUEST_TIMEOUT), url }, working: 0, full_try: Instant::now(), recheck: RECHECK }
    }

    /// Met een kortere wachttijd (voor tests).
    pub fn with_recheck(url: String, recheck: Duration) -> Self {
        MultiViewer { recheck, ..MultiViewer::new(url) }
    }

    /// Haalt `f1LiveTimingState` op, met `liveTimingClock` erin gevoegd.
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
            // Volgende keer weer alles proberen: misschien was het een tijdelijke fout.
            self.working = 0;
            return Err(format!("GraphQL: {errors}"));
        }
        // Eruit halen, niet kopiëren: het antwoord is groot en komt vier keer per seconde.
        let mut state = body.pointer_mut("/data/f1LiveTimingState").map(Value::take).unwrap_or(Value::Null);
        if let (Some(object), Some(clock)) = (state.as_object_mut(), body.pointer_mut("/data/liveTimingClock")) {
            object.insert("liveTimingClock".to_string(), clock.take());
        }
        Ok(state)
    }

    /// Stelt één vraag.
    pub async fn ask(&self, query: &str) -> Result<Value, String> {
        self.link.ask(query).await
    }

    /// Voor een vraag waar de volgende meting niet op hoeft te wachten.
    pub fn link(&self) -> Link {
        self.link.clone()
    }

    /// Wat er in deze meting ontbreekt, inclusief vragen die MultiViewer weigerde.
    /// `active`: zonder zichtbare overlay vragen we geen `CarData`, dus ontbreekt die terecht.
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
        // Alleen de oude naam van de klok: er ontbreekt niets.
        let old_clock = missing(&state, 1, true);
        assert!(!old_clock.contains(&Issue::TimingStats) && !old_clock.contains(&Issue::Clock));
        let issues = missing(&state, WITHOUT_CLOCK, true);
        assert!(issues.contains(&Issue::TimingStats) && issues.contains(&Issue::Clock));
        assert!(missing(&Value::Null, WITHOUT_CLOCK, true).is_empty());
    }
}
