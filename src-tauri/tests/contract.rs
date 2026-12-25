//! Contract test: does MultiViewer still deliver what Companion expects?
//!
//! Runs on the recordings in `tests/fixtures`. Those are made up, in the form of MultiViewer
//! (`tools/made-up-recordings.mjs`), so they only show whether Companion still reads that form.
//! Whether MultiViewer still delivers it, only a real recording can tell: with
//! `COMPANION_RECORDINGS=<folder>`, all `*.jsonl.gz` recordings in that folder (made with
//! `tools/record-session.mjs`) are checked too, for example your Downloads:
//!
//!     COMPANION_RECORDINGS=~/Downloads npm run contract
//!
//! After a MultiViewer update, record a new session and run this test: if it
//! fails, the message says which part has changed.

use companion_for_multiviewer_lib::contract;
use companion_for_multiviewer_lib::crash::{CrashConfig, CrashDetector};
use companion_for_multiviewer_lib::model::{TrackState, circuit_ref, displayable_messages, parse_snapshot};
use companion_for_multiviewer_lib::profiles::session_type;
use companion_for_multiviewer_lib::quali::{Quali, QualiTracker};
use companion_for_multiviewer_lib::timing::parse_field;
use flate2::read::GzDecoder;
use serde_json::Value;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};

fn read(path: &Path) -> Vec<Value> {
    let file = std::fs::File::open(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    BufReader::new(GzDecoder::new(file))
        .lines()
        .map_while(Result::ok)
        .filter(|l| !l.trim().is_empty())
        .filter_map(|l| serde_json::from_str::<Value>(&l).ok())
        .filter_map(|v| v.get("state").cloned())
        .collect()
}

/// All recordings (`*.jsonl.gz`) in a folder.
fn in_folder(dir: &Path) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = std::fs::read_dir(dir)
        .unwrap_or_else(|e| panic!("{}: {e}", dir.display()))
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.to_string_lossy().ends_with(".jsonl.gz"))
        .collect();
    found.sort();
    found
}

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

fn race() -> PathBuf {
    fixtures().join("made-up-race.jsonl.gz")
}

fn recordings() -> Vec<PathBuf> {
    let mut files = in_folder(&fixtures());
    if let Ok(dir) = std::env::var("COMPANION_RECORDINGS") {
        let dir = match dir.strip_prefix("~/") {
            Some(rest) => PathBuf::from(std::env::var("HOME").unwrap_or_default()).join(rest),
            None => PathBuf::from(dir),
        };
        files.extend(in_folder(&dir));
    }
    files
}

/// Checks one recording and gives back what is not right (empty = fine).
fn problems(path: &Path) -> Vec<String> {
    let states = read(path);
    let name = path.file_name().unwrap_or_default().to_string_lossy().to_string();
    let mut out = Vec::new();
    let sessions: Vec<&Value> = states.iter().filter(|s| contract::has_session(s)).collect();
    if sessions.is_empty() {
        return vec![format!("{name}: not a single measurement with session data")];
    }
    let mut detector = CrashDetector::new(CrashConfig::default());
    let mut worst: Option<(usize, Vec<contract::Issue>)> = None;
    for (i, state) in sessions.iter().enumerate() {
        let issues = contract::check(state);
        if !issues.is_empty() && worst.as_ref().is_none_or(|(_, w)| issues.len() > w.len()) {
            worst = Some((i, issues));
        }
        if parse_snapshot(state).is_none() {
            out.push(format!("{name} measurement {i}: no track or session status"));
        }
        // Must never crash, whatever MultiViewer sends.
        detector.update(state, (i as u64) * 250);
    }
    if let Some((i, issues)) = worst {
        out.push(format!("{name} measurement {i}: missing or different in shape: {issues:?}"));
    }
    let last = sessions[sessions.len() - 1];
    let field = parse_field(last);
    if field.cars.len() < 10 || field.cars.iter().any(|c| c.tla.is_empty() || c.position == 0) {
        out.push(format!("{name}: field of drivers incomplete ({} cars)", field.cars.len()));
    }
    if circuit_ref(last).is_none() {
        out.push(format!("{name}: circuit not recognised"));
    }
    if session_type(last).is_none() {
        out.push(format!("{name}: kind of session not recognised"));
    }
    if sessions.iter().all(|s| displayable_messages(s).is_empty()) {
        out.push(format!("{name}: not a single race control message"));
    }
    out
}

#[test]
fn recorded_sessions_match_what_companion_expects() {
    let mut all = Vec::new();
    for path in recordings() {
        let found = problems(&path);
        eprintln!("{}: {}", path.display(), if found.is_empty() { "fine" } else { "NOT fine" });
        all.extend(found);
    }
    assert!(all.is_empty(), "MultiViewer does not deliver what Companion expects:\n  {}", all.join("\n  "));
}

/// The included recording contains a red flag: Companion must recognise it.
#[test]
fn bundled_recording_shows_the_red_flag() {
    let states = read(&race());
    assert!(states.len() >= 10);
    let last = parse_snapshot(states.last().unwrap()).unwrap();
    assert_eq!(last.track, TrackState::Red);
    assert_eq!(last.session, "Aborted");
}

/// The knockout board and Potential at the end of an included recording.
fn quali_board(name: &str) -> Quali {
    let mut tracker = QualiTracker::default();
    let mut board = None;
    for state in read(&fixtures().join(name)) {
        board = tracker.update(&state, None);
    }
    board.expect("no board")
}

/// Q1 of the made-up qualifying: 22 cars, of which 16 go through.
#[test]
fn recorded_qualifying_fills_the_knockout_board() {
    let board = quali_board("made-up-quali.jsonl.gz");
    assert_eq!((board.part, board.through, board.practice), (Some(1), Some(16), false));
    assert_eq!((board.cars.len(), board.out.len()), (22, 0));
    assert_eq!(board.cars.iter().filter(|c| c.best.is_some()).count(), 16, "cars with a lap time");
    assert!(board.cars.iter().all(|c| c.best_sectors.iter().any(Option::is_some)), "best sectors");
    // Flying laps: a lap in progress has its mini sectors.
    let mut tracker = QualiTracker::default();
    let states = read(&fixtures().join("made-up-quali.jsonl.gz"));
    let mut cars = states.iter().filter_map(|s| tracker.update(s, None)).flat_map(|q| q.cars);
    assert!(cars.any(|c| c.minis.iter().all(|m| !m.is_empty())), "mini sectors");
}

/// The made-up practice: no parts and no cut-off, but there are laps for Potential.
#[test]
fn recorded_practice_fills_the_potential_window() {
    let board = quali_board("made-up-practice.jsonl.gz");
    assert_eq!((board.part, board.through, board.practice), (None, None, true));
    assert_eq!(board.cars.len(), 22);
    assert!(board.cars.iter().any(|c| c.session_best.is_some()), "not a single lap time");
    assert!(board.cars.iter().any(|c| c.best_sectors.iter().all(Option::is_some)), "not a single best sector");
}

/// A changed MultiViewer (here: `DriverList` renamed) must make the test fail.
#[test]
fn a_renamed_topic_is_caught() {
    let mut state = read(&race()).remove(0);
    let o = state.as_object_mut().unwrap();
    let drivers = o.remove("DriverList").unwrap();
    o.insert("Drivers".into(), drivers);
    assert_eq!(contract::check(&state), vec![contract::Issue::Drivers]);
    assert!(parse_field(&state).cars.iter().all(|c| c.tla.is_empty()));
}
