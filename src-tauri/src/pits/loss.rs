//! How much time a stop costs: measured per clean stop, and the median of all of them.

use super::{CarPit, PitLog, Stage};
use serde::Serialize;
use std::collections::BTreeMap;

/// Time lost by a stop: only measured once there are at least this many clean stops.
const LOSS_MIN_STOPS: usize = 2;

#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct PitLoss {
    /// Median of the clean stops; `None` as long as there are too few.
    pub seconds: Option<f64>,
    pub stops: usize,
}

fn median(mut values: Vec<f64>) -> Option<f64> {
    if values.is_empty() {
        return None;
    }
    values.sort_by(|a, b| a.total_cmp(b));
    let n = values.len();
    Some(if n % 2 == 1 { values[n / 2] } else { (values[n / 2 - 1] + values[n / 2]) / 2.0 })
}

impl PitLog {
    /// Time lost per clean stop: gap to the leader after the out lap minus the gap before it.
    pub(super) fn measure_losses(&mut self) {
        let leader_stops: Vec<(String, u32)> = self.stops.iter().map(|s| (s.number.clone(), s.lap)).collect();
        for s in self.stops.iter_mut() {
            s.loss = None;
            if s.stage != Stage::Done || s.neutralised || s.pit_lane_start {
                continue;
            }
            let Some(c) = self.cars.get(&s.number) else { continue };
            let (before, after) = (s.lap.saturating_sub(1), s.lap + 1);
            let (Some(g0), Some(g1)) = (c.gaps.get(&before), c.gaps.get(&after)) else { continue };
            // If another car stopped on those laps while it was in the lead, it is not right:
            // we see that from a gap of 0 at either moment.
            if *g0 == 0.0 || *g1 == 0.0 {
                continue;
            }
            let leader_pitted = leader_stops
                .iter()
                .any(|(n, l)| *n != s.number && (before..=after).contains(l) && self_gap_zero(&self.cars, n, *l));
            if leader_pitted {
                continue;
            }
            let loss = g1 - g0;
            if (5.0..60.0).contains(&loss) {
                s.loss = Some((loss * 10.0).round() / 10.0);
            }
        }
    }

    pub(super) fn loss(&self) -> PitLoss {
        let values: Vec<f64> = self.stops.iter().filter_map(|s| s.loss).collect();
        let stops = values.len();
        PitLoss {
            seconds: if stops >= LOSS_MIN_STOPS { median(values).map(|m| (m * 10.0).round() / 10.0) } else { None },
            stops,
        }
    }
}

/// Was this car in the lead (gap 0) around that lap?
fn self_gap_zero(cars: &BTreeMap<String, CarPit>, number: &str, lap: u32) -> bool {
    cars.get(number)
        .is_some_and(|c| [lap.saturating_sub(1), lap].iter().any(|l| c.gaps.get(l).is_some_and(|g| *g == 0.0)))
}

#[cfg(test)]
mod tests {
    use super::super::PitStop;
    use super::*;

    #[test]
    fn the_pit_loss_is_the_median_of_clean_stops() {
        let mut log = PitLog { stops: Vec::new(), ..PitLog::default() };
        log.stops = [20.0, 22.0, 30.0]
            .iter()
            .map(|l| PitStop {
                id: String::new(),
                number: String::new(),
                tla: String::new(),
                name: String::new(),
                colour: String::new(),
                lap: 1,
                at: None,
                pit_lane: None,
                official: false,
                stationary: None,
                compound_before: String::new(),
                age_before: None,
                compound_after: String::new(),
                new_after: None,
                position_before: None,
                position_after: None,
                gap_before: None,
                neutralised: false,
                stage: Stage::Done,
                loss: Some(*l),
                pit_lane_start: false,
            })
            .collect();
        assert_eq!(log.loss(), PitLoss { seconds: Some(22.0), stops: 3 });
        log.stops.truncate(1);
        assert_eq!(log.loss(), PitLoss { seconds: None, stops: 1 });
    }
}
