//! De losse pitstoponderdelen van MultiViewer.

use crate::multiviewer::MultiViewer;
use serde_json::Value;
use std::collections::HashMap;
use std::time::{Duration, Instant};

/// Pitstoptijden van F1 zelf. Niet elke versie van MultiViewer kent deze
/// onderdelen; een onbekend onderdeel geeft een fout, dus vragen we ze apart.
const PIT_TOPICS: [&str; 2] = ["PitLaneTimeCollection", "PitStopSeries"];
const PIT_TOPICS_EVERY: Duration = Duration::from_secs(2);
/// Na een fout pas na deze tijd opnieuw vragen.
const PIT_TOPICS_RETRY: Duration = Duration::from_secs(60);

/// Haalt de losse pitstoponderdelen op, hoogstens elke twee seconden.
#[derive(Default)]
pub struct PitTopics {
    values: HashMap<&'static str, Value>,
    blocked: HashMap<&'static str, Instant>,
    last: Option<Instant>,
}

impl PitTopics {
    pub async fn refresh(&mut self, mv: &MultiViewer) {
        if self.last.is_some_and(|at| at.elapsed() < PIT_TOPICS_EVERY) {
            return;
        }
        self.last = Some(Instant::now());
        for topic in PIT_TOPICS {
            if self.blocked.get(topic).is_some_and(|at| at.elapsed() < PIT_TOPICS_RETRY) {
                continue;
            }
            let query = format!("{{ f1LiveTimingState {{ {topic} }} }}");
            match mv.ask(&query).await {
                Ok(body) if body.get("errors").is_none() => {
                    self.blocked.remove(topic);
                    match body.pointer(&format!("/data/f1LiveTimingState/{topic}")) {
                        Some(v) if !v.is_null() => {
                            self.values.insert(topic, v.clone());
                        }
                        _ => {
                            self.values.remove(topic);
                        }
                    }
                }
                _ => {
                    self.blocked.insert(topic, Instant::now());
                    self.values.remove(topic);
                }
            }
        }
    }

    /// Voegt de laatst bekende waarden toe aan de toestand.
    pub fn merge_into(&self, state: &mut Value) {
        if let Some(object) = state.as_object_mut() {
            for (topic, value) in &self.values {
                object.insert((*topic).to_string(), value.clone());
            }
        }
    }
}
