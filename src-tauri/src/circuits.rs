//! Hoeveel marshalsectoren een baan heeft, uit de baandata van MultiViewer.

use crate::common::http_client;
use crate::model::{marshal_sector_count, CircuitRef};
use serde_json::Value;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Baandata van MultiViewer zelf (zelfde bron als FastF1 gebruikt). Eén verzoek per baan.
const DEFAULT_CIRCUIT_URL: &str = "https://api.multiviewer.app/api/v1/circuits";
const CIRCUIT_TIMEOUT: Duration = Duration::from_secs(10);
/// Na een mislukte poging pas na deze tijd opnieuw proberen.
const CIRCUIT_RETRY: Duration = Duration::from_secs(30);

/// Adres van de baandata: `COMPANION_CIRCUIT_URL` of het standaardadres.
pub fn base_url() -> String {
    std::env::var("COMPANION_CIRCUIT_URL").unwrap_or_else(|_| DEFAULT_CIRCUIT_URL.to_string())
}

/// Aantal marshalsectoren per baan, eenmaal opgehaald en daarna onthouden.
#[derive(Default)]
struct Cache {
    known: HashMap<CircuitRef, u32>,
    in_flight: Option<CircuitRef>,
    last_attempt: Option<(CircuitRef, Instant)>,
}

async fn fetch_sector_count(
    http: &reqwest::Client,
    base: &str,
    circuit: CircuitRef,
) -> Result<u32, String> {
    let url = format!("{}/{}/{}", base.trim_end_matches('/'), circuit.key, circuit.year);
    let response = http.get(&url).send().await.map_err(|e| e.to_string())?;
    if !response.status().is_success() {
        return Err(format!("HTTP {}", response.status()));
    }
    let body: Value = response.json().await.map_err(|e| e.to_string())?;
    marshal_sector_count(&body).ok_or_else(|| "no marshal sectors in the answer".to_string())
}

pub struct Circuits {
    http: reqwest::Client,
    base: String,
    cache: Arc<Mutex<Cache>>,
}

impl Circuits {
    pub fn new(base: String) -> Self {
        Circuits { http: http_client(CIRCUIT_TIMEOUT), base, cache: Arc::default() }
    }

    /// Het aantal sectoren, als dat al bekend is. Zo niet, dan halen we het op de
    /// achtergrond op. Blokkeert de 250 ms-meting niet; na een fout volgt na 30 s een
    /// nieuwe poging.
    pub fn sectors(&self, wanted: CircuitRef) -> Option<u32> {
        let mut c = self.cache.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(count) = c.known.get(&wanted) {
            return Some(*count);
        }
        let just_tried = c.last_attempt.is_some_and(|(last, at)| last == wanted && at.elapsed() < CIRCUIT_RETRY);
        if c.in_flight.is_some() || just_tried {
            return None;
        }
        c.in_flight = Some(wanted);
        c.last_attempt = Some((wanted, Instant::now()));
        drop(c);
        let (cache, http, base) = (self.cache.clone(), self.http.clone(), self.base.clone());
        tokio::spawn(async move {
            let result = fetch_sector_count(&http, &base, wanted).await;
            let mut c = cache.lock().unwrap_or_else(|e| e.into_inner());
            c.in_flight = None;
            match result {
                Ok(count) => {
                    c.known.insert(wanted, count);
                }
                Err(reason) => eprintln!(
                    "[companion] cannot get sectors for circuit {} ({}): {reason}",
                    wanted.key, wanted.year
                ),
            }
        });
        None
    }
}
