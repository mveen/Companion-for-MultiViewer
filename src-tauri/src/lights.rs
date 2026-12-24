//! Which light should be on now: from the flags and other situations to a colour, and
//! back to the default (preferably a scene from the Hue app) when the situation is over.
//!
//! Without network and without Tauri, so that everything can be checked with `cargo test`. The
//! connection to the Bridge is in `hue`, the loop that brings it all together in `lights_task`.
//! This is separate from the overlay windows: it also works when none of them is open.

use crate::client::Shared;
use crate::model::{ConnectionState, TrackState};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// What you can set the light for. The same names as `SITUATIONS` in `src/lib/lights.ts`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum Situation {
    Yellow,
    SafetyCar,
    VirtualSafetyCar,
    VirtualSafetyCarEnding,
    Red,
    /// The track is clear again (after one of the situations above).
    Green,
    /// End of the session (or of a part of qualifying).
    Chequered,
    /// A new crash alert from Companion.
    Crash,
}

impl Situation {
    /// A moment is over at once; the other situations last until the track status changes.
    pub fn is_moment(self) -> bool {
        matches!(self, Situation::Green | Situation::Chequered | Situation::Crash)
    }

    fn of(track: TrackState) -> Option<Situation> {
        match track {
            TrackState::Yellow => Some(Situation::Yellow),
            TrackState::SafetyCar => Some(Situation::SafetyCar),
            TrackState::VirtualSafetyCar => Some(Situation::VirtualSafetyCar),
            TrackState::VirtualSafetyCarEnding => Some(Situation::VirtualSafetyCarEnding),
            TrackState::Red => Some(Situation::Red),
            TrackState::AllClear | TrackState::Unknown => None,
        }
    }
}

/// What happens in one situation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(rename = "LightRule"))]
#[serde(rename_all = "camelCase")]
pub struct Rule {
    pub on: bool,
    /// `#rrggbb`.
    pub colour: String,
    /// 1 to 100.
    pub brightness: u8,
    /// As long as the situation lasts; otherwise `seconds`. Does not count for a moment.
    pub hold: bool,
    pub seconds: u32,
}

/// The light we return to.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(rename = "LightBase"))]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Base {
    /// A scene from the Hue app. `smart`: a smart scene, which follows the time of day.
    Scene {
        id: String,
        #[serde(default)]
        smart: bool,
    },
    Colour {
        colour: String,
        brightness: u8,
    },
    Off,
}

/// The settings, as the settings window sends them.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase", default)]
pub struct LightsConfig {
    pub enabled: bool,
    /// `grouped_light` of the chosen room or zone.
    pub group: String,
    /// `None`: not chosen yet.
    pub base: Option<Base>,
    pub rules: HashMap<Situation, Rule>,
}

impl LightsConfig {
    /// Room and default chosen: before that we do not touch a light, because then we do not know
    /// how the light should go back.
    pub fn complete(&self) -> bool {
        !self.group.is_empty() && self.base.is_some()
    }

    fn rule(&self, situation: Situation) -> Option<&Rule> {
        self.rules.get(&situation).filter(|r| r.on)
    }

    pub fn wants_crashes(&self) -> bool {
        self.enabled && self.complete() && self.rule(Situation::Crash).is_some()
    }
}

/// What is on: a situation, or the default ("base").
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(rename = "Showing"))]
#[serde(rename_all = "camelCase")]
pub enum What {
    Base,
    #[serde(untagged)]
    Situation(Situation),
}

/// One command for the Bridge.
#[derive(Debug, Clone, PartialEq)]
pub struct Order {
    pub what: What,
    pub group: String,
    pub light: Base,
}

/// What we see of the session.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Seen {
    pub track: Option<TrackState>,
    pub started: bool,
    pub finished: bool,
    /// The session is completely over: a flag that stays up no longer counts.
    pub closed: bool,
    /// Number of the newest crash alert.
    pub crash: Option<u64>,
}

impl Seen {
    pub fn read(shared: &Shared) -> Seen {
        let Some(snapshot) = shared.snapshot.as_ref().filter(|_| shared.connection == Some(ConnectionState::Connected))
        else {
            return Seen::default();
        };
        Seen {
            track: Some(snapshot.track),
            started: snapshot.session == "Started",
            finished: matches!(snapshot.session.as_str(), "Finished" | "Finalised" | "Ends"),
            closed: matches!(snapshot.session.as_str(), "Finalised" | "Ends"),
            crash: shared.crashes.iter().map(|c| c.id).max(),
        }
    }
}

/// A preview from the settings lasts at most this long.
const PREVIEW_MAX_S: u32 = 8;
/// A preview of a situation that keeps lasting.
const PREVIEW_HOLD_S: u32 = 4;

/// Keeps track of which situation there is, and which light goes with it.
#[derive(Debug, Default)]
pub struct LightDirector {
    before: Seen,
    newest_crash: u64,
    /// What is going on at the track now, and since when (ms).
    ongoing: Option<(Situation, u64)>,
    moment: Option<(Situation, u64)>,
    preview: Option<(Situation, u64)>,
    /// We have changed the light and still have to put it back. Without this,
    /// Companion would already touch your lights at start.
    changed: bool,
}

impl LightDirector {
    pub fn update(&mut self, seen: Seen, config: &LightsConfig, now: u64) {
        let before = std::mem::replace(&mut self.before, seen);
        let track = seen.track.filter(|_| !seen.closed);
        let situation = track.and_then(Situation::of);
        let previous = self.ongoing.map(|(s, _)| s);
        if situation != previous {
            self.ongoing = situation.map(|s| (s, now));
            if let Some(s) = situation {
                // The newest situation wins, but yellow often follows right after a crash and must
                // not push that alert away at once.
                let keep = s == Situation::Yellow && matches!(self.moment, Some((Situation::Crash, _)));
                if !keep && config.rule(s).is_some() {
                    self.moment = None;
                }
            } else if track == Some(TrackState::AllClear) {
                self.start(Situation::Green, config, now);
            }
        }
        if seen.finished && before.started {
            self.start(Situation::Chequered, config, now);
        }
        if let Some(id) = seen.crash
            && id > self.newest_crash
        {
            self.newest_crash = id;
            self.start(Situation::Crash, config, now);
        }
    }

    fn start(&mut self, moment: Situation, config: &LightsConfig, now: u64) {
        if config.rule(moment).is_some() {
            self.moment = Some((moment, now));
        }
    }

    /// Shows a situation briefly, also when the link is turned off.
    pub fn preview(&mut self, situation: Situation, config: &LightsConfig, now: u64) {
        let seconds = match config.rules.get(&situation) {
            Some(r) if r.hold && !situation.is_moment() => PREVIEW_HOLD_S,
            Some(r) => r.seconds.clamp(1, PREVIEW_MAX_S),
            None => return,
        };
        self.preview = Some((situation, now + u64::from(seconds) * 1000));
    }

    /// Turns the default on now.
    pub fn preview_base(&mut self) {
        self.preview = None;
        self.changed = true;
    }

    /// What should be on now; `None` if we must leave the lights alone.
    pub fn wanted(&mut self, config: &LightsConfig, now: u64) -> Option<Order> {
        if !config.complete() {
            return None;
        }
        let base = config.base.clone()?;
        let shown = self.situation(config, now).and_then(|s| Some((s, config.rules.get(&s)?)));
        let order = |what, light| Some(Order { what, group: config.group.clone(), light });
        match shown {
            Some((s, rule)) => {
                self.changed = true;
                let light = Base::Colour { colour: rule.colour.clone(), brightness: rule.brightness };
                order(What::Situation(s), light)
            }
            None if self.changed => order(What::Base, base),
            None => None,
        }
    }

    fn situation(&mut self, config: &LightsConfig, now: u64) -> Option<Situation> {
        if let Some((s, until)) = self.preview {
            if now < until {
                return Some(s);
            }
            self.preview = None;
        }
        if !config.enabled {
            return None;
        }
        let within = |since: u64, rule: &Rule| now.saturating_sub(since) < u64::from(rule.seconds) * 1000;
        if let Some((s, since)) = self.moment {
            if config.rule(s).is_some_and(|r| within(since, r)) {
                return Some(s);
            }
            self.moment = None;
        }
        let (s, since) = self.ongoing?;
        config.rule(s).filter(|r| r.hold || within(since, r)).map(|_| s)
    }

    /// The light is back at the default: from now on the lights are yours again.
    pub fn restored(&mut self) {
        self.changed = false;
    }

    /// Something is still going on, also when the link is turned off.
    pub fn busy(&self) -> bool {
        self.changed || self.preview.is_some()
    }
}

/// A colour the way Hue wants it: the point (x, y) in the CIE 1931 colour space (sRGB, D65).
/// The brightness goes separately, so a dark colour gives the same hue.
pub fn colour_xy(colour: &str) -> Option<(f64, f64)> {
    let hex = colour.strip_prefix('#').filter(|h| h.len() == 6 && h.is_ascii())?;
    let part = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).ok().map(|v| linear(f64::from(v) / 255.0));
    let (r, g, b) = (part(0)?, part(2)?, part(4)?);
    let x = 0.4124 * r + 0.3576 * g + 0.1805 * b;
    let y = 0.2126 * r + 0.7152 * g + 0.0722 * b;
    let z = 0.0193 * r + 0.1192 * g + 0.9505 * b;
    let sum = x + y + z;
    if sum <= 0.0 {
        return Some((0.3127, 0.3290)); // black has no hue: white
    }
    let round = |v: f64| (v * 10_000.0).round() / 10_000.0;
    Some((round(x / sum), round(y / sum)))
}

fn linear(v: f64) -> f64 {
    if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Situation::*;

    fn rule(hold: bool, seconds: u32) -> Rule {
        Rule { on: true, colour: "#ff0000".into(), brightness: 80, hold, seconds }
    }

    fn config() -> LightsConfig {
        LightsConfig {
            enabled: true,
            group: "g1".into(),
            base: Some(Base::Scene { id: "s1".into(), smart: false }),
            rules: HashMap::from([
                (Yellow, rule(false, 5)),
                (SafetyCar, rule(true, 5)),
                (Red, rule(true, 5)),
                (Green, rule(false, 4)),
                (Chequered, rule(false, 10)),
                (Crash, rule(false, 6)),
            ]),
        }
    }

    fn on(track: TrackState) -> Seen {
        Seen { track: Some(track), started: true, ..Seen::default() }
    }

    /// What is on after this measurement.
    fn see(d: &mut LightDirector, c: &LightsConfig, seen: Seen, now: u64) -> Option<What> {
        d.update(seen, c, now);
        d.wanted(c, now).map(|o| o.what)
    }

    #[test]
    fn the_lights_are_left_alone_until_something_happens() {
        let (mut d, c) = (LightDirector::default(), config());
        assert_eq!(see(&mut d, &c, Seen::default(), 0), None);
        assert_eq!(see(&mut d, &c, on(TrackState::AllClear), 100), None);
        assert!(!d.busy());
    }

    #[test]
    fn a_safety_car_holds_then_green_then_back_to_the_scene() {
        let (mut d, c) = (LightDirector::default(), config());
        see(&mut d, &c, on(TrackState::AllClear), 0);
        assert_eq!(see(&mut d, &c, on(TrackState::SafetyCar), 1_000), Some(What::Situation(SafetyCar)));
        assert_eq!(see(&mut d, &c, on(TrackState::SafetyCar), 900_000), Some(What::Situation(SafetyCar)));
        assert_eq!(see(&mut d, &c, on(TrackState::AllClear), 901_000), Some(What::Situation(Green)));
        d.update(on(TrackState::AllClear), &c, 905_000);
        let back = d.wanted(&c, 905_000).unwrap();
        assert_eq!((back.what, back.light), (What::Base, Base::Scene { id: "s1".into(), smart: false }));
        // Only once that has worked do we leave the lights alone again.
        assert!(d.wanted(&c, 906_000).is_some());
        d.restored();
        assert_eq!(d.wanted(&c, 906_000), None);
    }

    #[test]
    fn a_situation_with_a_length_goes_back_while_it_still_lasts() {
        let (mut d, c) = (LightDirector::default(), config());
        assert_eq!(see(&mut d, &c, on(TrackState::Yellow), 0), Some(What::Situation(Yellow)));
        assert_eq!(see(&mut d, &c, on(TrackState::Yellow), 4_999), Some(What::Situation(Yellow)));
        assert_eq!(see(&mut d, &c, on(TrackState::Yellow), 5_000), Some(What::Base));
    }

    #[test]
    fn a_situation_that_is_off_does_nothing() {
        let (mut d, mut c) = (LightDirector::default(), config());
        c.rules.get_mut(&SafetyCar).unwrap().on = false;
        c.rules.get_mut(&Green).unwrap().on = false;
        assert_eq!(see(&mut d, &c, on(TrackState::SafetyCar), 0), None);
        assert_eq!(see(&mut d, &c, on(TrackState::AllClear), 1_000), None);
    }

    #[test]
    fn a_crash_shows_over_yellow_but_a_red_flag_wins() {
        let (mut d, c) = (LightDirector::default(), config());
        let crash = |track| Seen { crash: Some(3), ..on(track) };
        assert_eq!(see(&mut d, &c, crash(TrackState::AllClear), 0), Some(What::Situation(Crash)));
        assert_eq!(see(&mut d, &c, crash(TrackState::Yellow), 1_000), Some(What::Situation(Crash)));
        assert_eq!(see(&mut d, &c, crash(TrackState::Red), 2_000), Some(What::Situation(Red)));
        // The same alert only counts once.
        assert_eq!(see(&mut d, &c, crash(TrackState::Red), 60_000), Some(What::Situation(Red)));
    }

    #[test]
    fn the_finish_shows_once_and_a_closed_session_lets_go() {
        let (mut d, c) = (LightDirector::default(), config());
        see(&mut d, &c, on(TrackState::Red), 0);
        let finished = Seen { started: false, finished: true, ..on(TrackState::Red) };
        assert_eq!(see(&mut d, &c, finished, 1_000), Some(What::Situation(Chequered)));
        assert_eq!(see(&mut d, &c, finished, 12_000), Some(What::Situation(Red)));
        assert_eq!(see(&mut d, &c, Seen { closed: true, ..finished }, 13_000), Some(What::Base));
        // Companion starts after the finish: no flag.
        let mut late = LightDirector::default();
        assert_eq!(
            see(&mut late, &c, Seen { finished: true, track: Some(TrackState::AllClear), ..Seen::default() }, 0),
            None
        );
    }

    #[test]
    fn losing_multiviewer_or_switching_off_brings_the_scene_back() {
        let (mut d, mut c) = (LightDirector::default(), config());
        see(&mut d, &c, on(TrackState::Red), 0);
        assert_eq!(see(&mut d, &c, Seen::default(), 1_000), Some(What::Base));
        assert_eq!(see(&mut d, &c, on(TrackState::Red), 2_000), Some(What::Situation(Red)));
        c.enabled = false;
        assert_eq!(see(&mut d, &c, on(TrackState::Red), 3_000), Some(What::Base));
    }

    #[test]
    fn nothing_without_a_room_or_a_way_back() {
        let mut d = LightDirector::default();
        for c in [LightsConfig { base: None, ..config() }, LightsConfig { group: String::new(), ..config() }] {
            assert_eq!(see(&mut d, &c, on(TrackState::Red), 0), None);
            assert!(!c.wants_crashes());
        }
    }

    #[test]
    fn a_preview_works_while_switched_off_and_ends_by_itself() {
        let (mut d, mut c) = (LightDirector::default(), config());
        c.enabled = false;
        d.preview(Red, &c, 0);
        assert!(d.busy());
        assert_eq!(d.wanted(&c, 3_900).map(|o| o.what), Some(What::Situation(Red)));
        assert_eq!(d.wanted(&c, 4_000).map(|o| o.what), Some(What::Base));
        d.restored();
        d.preview_base();
        assert_eq!(d.wanted(&c, 5_000).map(|o| o.what), Some(What::Base));
    }

    #[test]
    fn colours_become_the_right_point() {
        // The corner points of sRGB and the white point D65.
        for (colour, x, y) in
            [("#ff0000", 0.64, 0.33), ("#00ff00", 0.30, 0.60), ("#0000ff", 0.15, 0.06), ("#ffffff", 0.3127, 0.329)]
        {
            let got = colour_xy(colour).unwrap();
            assert!((got.0 - x).abs() < 0.001 && (got.1 - y).abs() < 0.001, "{colour}: {got:?}");
        }
        assert_eq!(colour_xy("#000000"), Some((0.3127, 0.329)));
        for wrong in ["", "red", "#ff00", "#gggggg", "#€€"] {
            assert_eq!(colour_xy(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn reads_what_the_settings_window_sends() {
        let c: LightsConfig = serde_json::from_value(serde_json::json!({
            "enabled": true, "group": "g", "base": { "kind": "scene", "id": "s", "smart": true },
            "rules": { "virtualSafetyCarEnding": { "on": true, "colour": "#ffffff", "brightness": 50, "hold": true, "seconds": 5 } }
        }))
        .unwrap();
        assert_eq!(c.base, Some(Base::Scene { id: "s".into(), smart: true }));
        assert!(c.rules.contains_key(&VirtualSafetyCarEnding));
        assert_eq!(
            serde_json::to_value([What::Base, What::Situation(SafetyCar)]).unwrap(),
            serde_json::json!(["base", "safetyCar"])
        );
        let none: LightsConfig = serde_json::from_str("{\"base\":null}").unwrap();
        assert!(!none.complete());
        assert_eq!(serde_json::from_str::<Base>("{\"kind\":\"off\"}").unwrap(), Base::Off);
    }
}
