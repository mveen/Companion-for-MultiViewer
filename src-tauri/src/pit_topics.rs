//! MultiViewer's separate pit stop topics.

use crate::multiviewer::{Link, MultiViewer};
use serde_json::Value;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// Pit stop times from F1 itself. Not every version of MultiViewer knows these topics; an
/// unknown topic gives an error, so we ask for them separately.
const PIT_TOPICS: [&str; 2] = ["PitLaneTimeCollection", "PitStopSeries"];
const PIT_TOPICS_EVERY: Duration = Duration::from_secs(2);
/// After an error, only ask again after this time.
const PIT_TOPICS_RETRY: Duration = Duration::from_secs(60);

#[derive(Default)]
struct State {
    values: HashMap<&'static str, Value>,
    blocked: HashMap<&'static str, Instant>,
    last: Option<Instant>,
    in_flight: bool,
}

/// Fetches the separate pit stop topics, at most once every two seconds. In the background: a
/// slow answer must not hold up the crash alerts and the rest of the measurement.
#[derive(Default)]
pub struct PitTopics(Arc<Mutex<State>>);

fn lock(state: &Mutex<State>) -> MutexGuard<'_, State> {
    state.lock().unwrap_or_else(|e| e.into_inner())
}

impl PitTopics {
    pub fn refresh(&self, mv: &MultiViewer) {
        {
            let mut state = lock(&self.0);
            if state.in_flight || state.last.is_some_and(|at| at.elapsed() < PIT_TOPICS_EVERY) {
                return;
            }
            state.last = Some(Instant::now());
            state.in_flight = true;
        }
        let (state, link) = (self.0.clone(), mv.link());
        tokio::spawn(async move {
            for topic in PIT_TOPICS {
                let blocked = lock(&state).blocked.get(topic).is_some_and(|at| at.elapsed() < PIT_TOPICS_RETRY);
                if blocked {
                    continue;
                }
                let answer = ask(&link, topic).await;
                let mut state = lock(&state);
                match answer {
                    Ok(value) => {
                        state.blocked.remove(topic);
                        match value {
                            Some(v) => state.values.insert(topic, v),
                            None => state.values.remove(topic),
                        };
                    }
                    Err(()) => {
                        state.blocked.insert(topic, Instant::now());
                        state.values.remove(topic);
                    }
                }
            }
            lock(&state).in_flight = false;
        });
    }

    /// Adds the last known values to the state.
    pub fn merge_into(&self, state: &mut Value) {
        if let Some(object) = state.as_object_mut() {
            for (topic, value) in &lock(&self.0).values {
                object.insert((*topic).to_string(), value.clone());
            }
        }
    }
}

/// One topic; `None` if MultiViewer knows it but there is nothing in it.
async fn ask(link: &Link, topic: &str) -> Result<Option<Value>, ()> {
    match link.ask(&format!("{{ f1LiveTimingState {{ {topic} }} }}")).await {
        Ok(mut body) if body.get("errors").is_none() => Ok(body
            .pointer_mut(&format!("/data/f1LiveTimingState/{topic}"))
            .map(Value::take)
            .filter(|v| !v.is_null())),
        _ => Err(()),
    }
}
