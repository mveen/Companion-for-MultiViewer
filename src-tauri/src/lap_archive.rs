//! Fills in laps that Companion did not see itself, from the OpenF1 archive.

use crate::common::{epoch_ms, http_client};
use crate::laps::{LapMemory, LapRecord};
use crate::openf1;
use serde_json::Value;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// After a failed or empty request to the archive, only try again after this time.
const ARCHIVE_RETRY: Duration = Duration::from_secs(10 * 60);

/// Missing laps from the OpenF1 archive (only in replays), in the background.
#[derive(Default)]
struct State {
    /// The session shown, if the archive has already been read for it. The lap memory holds
    /// one session, so after another one it has to be read again.
    done: Option<String>,
    in_flight: bool,
    last_attempt: Option<(String, Instant)>,
    /// Ready to be put in the lap memory: session and laps.
    ready: Option<(String, Vec<(String, LapRecord)>)>,
}

pub struct LapArchive {
    http: reqwest::Client,
    base: String,
    state: Arc<Mutex<State>>,
}

impl LapArchive {
    /// Address of OpenF1: `COMPANION_OPENF1_URL` or the default address.
    pub fn from_env() -> Self {
        LapArchive::new(std::env::var("COMPANION_OPENF1_URL").unwrap_or_else(|_| openf1::DEFAULT_URL.to_string()))
    }

    pub fn new(base: String) -> Self {
        LapArchive { http: http_client(openf1::TIMEOUT), base, state: Arc::default() }
    }

    /// Connection and address, for anyone who needs more from OpenF1.
    pub fn source(&self) -> (&reqwest::Client, &str) {
        (&self.http, &self.base)
    }

    /// Asks the archive if laps are missing, it is a replay and the session has not been read
    /// yet. Puts laps that are ready into the memory.
    pub fn fill(&self, state: &Value, memory: &mut LapMemory, active: bool) {
        let Some(session) = memory.session().map(str::to_string) else { return };
        let mut a = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((for_session, records)) = a.ready.take() {
            memory.merge_archive(&for_session, records);
        }
        if a.done.as_deref().is_some_and(|done| done != session) {
            a.done = None;
        }
        if !active || a.in_flight || a.done.as_deref() == Some(session.as_str()) || !memory.has_gaps() {
            return;
        }
        if !openf1::archive_ready(state, epoch_ms() as i64) {
            return;
        }
        if let Some((last, at)) = &a.last_attempt
            && *last == session
            && at.elapsed() < ARCHIVE_RETRY
        {
            return;
        }
        let Some(wanted) = openf1::session_ref(state) else { return };
        a.in_flight = true;
        a.last_attempt = Some((session.clone(), Instant::now()));
        drop(a);
        let (archive, http, base) = (self.state.clone(), self.http.clone(), self.base.clone());
        tokio::spawn(async move {
            let result = openf1::fetch(&http, &base, &wanted).await;
            let mut a = archive.lock().unwrap_or_else(|e| e.into_inner());
            a.in_flight = false;
            match result {
                Ok(records) if !records.is_empty() => {
                    a.done = Some(session.clone());
                    // Only a failed or empty request has to wait before the next one.
                    a.last_attempt = None;
                    a.ready = Some((session, records));
                }
                Ok(_) => eprintln!("[companion] OpenF1 has no laps for this session yet"),
                Err(reason) => eprintln!("[companion] cannot get laps from OpenF1: {reason}"),
            }
        });
    }
}
