//! Contracttest: levert MultiViewer nog wat Companion verwacht?
//!
//! Draait op een opgenomen sessie (`tests/fixtures`, gemaakt met
//! `tools/record-session.mjs`). Met `COMPANION_RECORDINGS=<map>` worden ook alle
//! `*.jsonl.gz`-opnames in die map gecontroleerd, bijvoorbeeld je Downloads:
//!
//!     COMPANION_RECORDINGS=~/Downloads npm run contract
//!
//! Neem na een MultiViewer-update een nieuwe sessie op en draai deze test: faalt
//! hij, dan zegt de melding welk onderdeel anders is geworden.

use companion_for_multiviewer_lib::contract;
use companion_for_multiviewer_lib::crash::{CrashConfig, CrashDetector};
use companion_for_multiviewer_lib::model::{circuit_ref, displayable_messages, parse_snapshot, TrackState};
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

/// Alle opnames (`*.jsonl.gz`) in een map.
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
    fixtures().join("zandvoort-2026-race.jsonl.gz")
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

/// Controleert één opname en geeft terug wat er niet klopt (leeg = in orde).
fn problems(path: &Path) -> Vec<String> {
    let states = read(path);
    let name = path.file_name().unwrap_or_default().to_string_lossy().to_string();
    let mut out = Vec::new();
    let sessions: Vec<&Value> = states.iter().filter(|s| contract::has_session(s)).collect();
    if sessions.is_empty() {
        return vec![format!("{name}: geen enkele meting met sessiegegevens")];
    }
    let mut detector = CrashDetector::new(CrashConfig::default());
    let mut worst: Option<(usize, Vec<contract::Issue>)> = None;
    for (i, state) in sessions.iter().enumerate() {
        let issues = contract::check(state);
        if !issues.is_empty() && worst.as_ref().is_none_or(|(_, w)| issues.len() > w.len()) {
            worst = Some((i, issues));
        }
        if parse_snapshot(state).is_none() {
            out.push(format!("{name} meting {i}: geen baan- of sessiestatus"));
        }
        // Mag nooit vastlopen, wat MultiViewer ook stuurt.
        detector.update(state, (i as u64) * 250);
    }
    if let Some((i, issues)) = worst {
        out.push(format!("{name} meting {i}: ontbreekt of anders van vorm: {issues:?}"));
    }
    let last = sessions[sessions.len() - 1];
    let field = parse_field(last);
    if field.cars.len() < 10 || field.cars.iter().any(|c| c.tla.is_empty() || c.position == 0) {
        out.push(format!("{name}: rijdersveld onvolledig ({} auto's)", field.cars.len()));
    }
    if circuit_ref(last).is_none() {
        out.push(format!("{name}: baan niet te herkennen"));
    }
    if session_type(last).is_none() {
        out.push(format!("{name}: soort sessie niet te herkennen"));
    }
    if sessions.iter().all(|s| displayable_messages(s).is_empty()) {
        out.push(format!("{name}: geen enkel race control-bericht"));
    }
    out
}

#[test]
fn recorded_sessions_match_what_companion_expects() {
    let mut all = Vec::new();
    for path in recordings() {
        let found = problems(&path);
        eprintln!("{}: {}", path.display(), if found.is_empty() { "in orde" } else { "NIET in orde" });
        all.extend(found);
    }
    assert!(all.is_empty(), "MultiViewer levert niet wat Companion verwacht:\n  {}", all.join("\n  "));
}

/// De meegeleverde opname bevat een rode vlag: die moet Companion herkennen.
#[test]
fn bundled_recording_shows_the_red_flag() {
    let states = read(&race());
    assert!(states.len() >= 10);
    let last = parse_snapshot(states.last().unwrap()).unwrap();
    assert_eq!(last.track, TrackState::Red);
    assert_eq!(last.session, "Aborted");
}

/// Het afvalbord en Potential aan het eind van een meegeleverde opname.
fn quali_board(name: &str) -> Quali {
    let mut tracker = QualiTracker::default();
    let mut board = None;
    for state in read(&fixtures().join(name)) {
        board = tracker.update(&state, None);
    }
    board.expect("geen bord")
}

/// Q1 van de kwalificatie op Spa 2026: 22 auto's, waarvan er 16 doorgaan.
#[test]
fn recorded_qualifying_fills_the_knockout_board() {
    let board = quali_board("spa-2026-quali.jsonl.gz");
    assert_eq!((board.part, board.through, board.practice), (Some(1), Some(16), false));
    assert_eq!((board.cars.len(), board.out.len()), (22, 0));
    assert_eq!(board.cars.iter().filter(|c| c.best.is_some()).count(), 16, "auto's met een rondetijd");
    assert!(board.cars.iter().all(|c| c.best_sectors.iter().any(Option::is_some)), "beste sectoren");
}

/// Vrije training 3 op Spa 2026: geen delen en geen grens, wel ronden voor Potential.
#[test]
fn recorded_practice_fills_the_potential_window() {
    let board = quali_board("spa-2026-practice.jsonl.gz");
    assert_eq!((board.part, board.through, board.practice), (None, None, true));
    assert_eq!(board.cars.len(), 22);
    assert!(board.cars.iter().any(|c| c.session_best.is_some()), "geen enkele rondetijd");
    assert!(board.cars.iter().any(|c| c.best_sectors.iter().all(Option::is_some)), "geen enkele beste sector");
}

/// Een gewijzigde MultiViewer (hier: `DriverList` hernoemd) moet de test laten falen.
#[test]
fn a_renamed_topic_is_caught() {
    let mut state = read(&race()).remove(0);
    let o = state.as_object_mut().unwrap();
    let drivers = o.remove("DriverList").unwrap();
    o.insert("Drivers".into(), drivers);
    assert_eq!(contract::check(&state), vec![contract::Issue::Drivers]);
    assert!(parse_field(&state).cars.iter().all(|c| c.tla.is_empty()));
}
