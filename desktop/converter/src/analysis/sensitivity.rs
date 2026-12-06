/*---------------------------------------------------------------------------------------------
 * Copyright (c) 2026 unicbm. All rights reserved.
 * Licensed under the GNU Affero General Public License v3.0 only.
 * See LICENSE in the project root for license information.
 *--------------------------------------------------------------------------------------------*/

//! Port of the fixed angle-step research protocol. Never infers DPI or reads settings.
use crate::model::{ParsedDemo, ParsedPlayerTick};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

const TOLERANCE: f64 = (360.0 / 1_048_576.0) * 1.25 + 0.00005;
const AXIS_COEFFICIENT: f64 = 0.022;

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SensitivityEvidence {
    pub method_version: u32,
    pub yaw: AxisEstimate,
    pub pitch: AxisEstimate,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AxisEstimate {
    pub discovery_samples: usize,
    pub heldout_samples: usize,
    pub status: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sensitivity: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub step_degrees: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub adjusted_score: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub heldout_coverage: Option<f64>,
}

fn coverage(delta: &[f64], step: f64) -> f64 {
    delta
        .iter()
        .filter(|&&d| (d - (d / step).round_ties_even() * step).abs() <= TOLERANCE)
        .count() as f64
        / delta.len() as f64
}

fn estimate(discovery: &[f64], heldout: &[f64]) -> AxisEstimate {
    let mut result = AxisEstimate {
        discovery_samples: discovery.len(),
        heldout_samples: heldout.len(),
        status: "insufficient".into(),
        sensitivity: None,
        step_degrees: None,
        adjusted_score: None,
        heldout_coverage: None,
    };
    if discovery.len() < 500 || heldout.len() < 500 {
        return result;
    }
    let n = discovery.len().min(2048);
    let sample: Vec<_> = (0..n)
        .map(|i| discovery[i * (discovery.len() - 1) / (n - 1)])
        .collect();
    let mut scores: Vec<_> = (1000..=20000)
        .map(|i| {
            let step = i as f64 / 4000.0 * AXIS_COEFFICIENT;
            let baseline = (2.0 * TOLERANCE / step).min(1.0);
            (
                step,
                (coverage(&sample, step) - baseline) / (1.0 - baseline),
            )
        })
        .collect();
    scores.sort_unstable_by(|a, b| b.1.total_cmp(&a.1).then_with(|| b.0.total_cmp(&a.0)));
    let mut peaks: Vec<(f64, f64)> = Vec::new();
    for candidate in scores {
        if peaks
            .iter()
            .all(|p| (p.0 - candidate.0).abs() / AXIS_COEFFICIENT > 0.003)
        {
            peaks.push(candidate);
            if peaks.len() == 8 {
                break;
            }
        }
    }
    let threshold = 0.70_f64.max(peaks[0].1 - 0.035);
    let chosen = peaks
        .iter()
        .filter(|p| p.1 >= threshold)
        .max_by(|a, b| a.0.total_cmp(&b.0));
    let (mut step, score) = chosen.copied().unwrap_or(peaks[0]);
    if chosen.is_some() {
        for _ in 0..3 {
            let (mut numerator, mut denominator) = (0.0, 0.0);
            for &d in discovery {
                let count = (d / step).round_ties_even();
                if count != 0.0 && (d - count * step).abs() <= TOLERANCE {
                    numerator += count * d;
                    denominator += count * count;
                }
            }
            step = numerator / denominator;
        }
    }
    let support = coverage(heldout, step);
    result.adjusted_score = Some(score);
    result.heldout_coverage = Some(support);
    result.status = "unsupported".into();
    if score >= 0.70 && support >= 0.90 {
        result.status = "supported".into();
        result.step_degrees = Some(step);
        result.sensitivity = Some(step / AXIS_COEFFICIENT);
    }
    result
}

#[derive(Default)]
struct Samples {
    axes: [[Vec<f64>; 2]; 2],
}

pub(super) fn estimate_players(
    parsed: &ParsedDemo,
    match_window: Option<(i32, i32)>,
) -> BTreeMap<u64, SensitivityEvidence> {
    let mut starts = parsed.round_freeze_end_ticks.clone();
    starts.sort_unstable();
    starts.dedup();
    let mut ends: Vec<_> = parsed
        .events
        .iter()
        .filter(|e| e.name == "round_end")
        .map(|e| e.tick)
        .collect();
    ends.sort_unstable();
    let windows: Vec<_> = starts
        .iter()
        .enumerate()
        .filter_map(|(i, &start)| {
            let end = *ends.get(ends.partition_point(|&t| t < start))?;
            (starts.get(i + 1).is_none_or(|&next| end < next)).then_some((start, end, i))
        })
        .collect();
    let mut fires: BTreeMap<u64, Vec<i32>> = BTreeMap::new();
    for event in &parsed.events {
        if event.name == "weapon_fire" {
            if let Some(id) = event.user_steam_id {
                fires.entry(id).or_default().push(event.tick);
            }
        }
    }
    for ticks in fires.values_mut() {
        ticks.sort_unstable();
    }
    let mut previous: BTreeMap<u64, (&ParsedPlayerTick, usize, bool)> = BTreeMap::new();
    let mut samples: BTreeMap<u64, Samples> = BTreeMap::new();
    for row in &parsed.rows {
        if row.steam_id == 0 || match_window.is_some_and(|(a, b)| row.tick < a || row.tick > b) {
            continue;
        }
        let sample = samples.entry(row.steam_id).or_default();
        let wi = windows.partition_point(|w| w.0 <= row.tick);
        let Some(&(_, end, round)) = wi.checked_sub(1).and_then(|i| windows.get(i)) else {
            continue;
        };
        if row.tick > end {
            continue;
        }
        let recent_shot = fires.get(&row.steam_id).is_some_and(|ticks| {
            let i = ticks.partition_point(|&t| t <= row.tick);
            i > 0 && i64::from(row.tick) - i64::from(ticks[i - 1]) <= 64
        });
        let clean = row.is_alive
            && !recent_shot
            && row
                .sensitivity_angles
                .is_some_and(|a| a.iter().all(|v| v.is_finite()));
        if let Some((last, last_round, last_clean)) =
            previous.insert(row.steam_id, (row, round, clean))
        {
            if !clean
                || !last_clean
                || last_round != round
                || i64::from(row.tick) - i64::from(last.tick) != 1
            {
                continue;
            }
            let a = last.sensitivity_angles.unwrap();
            let b = row.sensitivity_angles.unwrap();
            for axis in 0..2 {
                if axis == 1 && (a[axis].abs() >= 85.0 || b[axis].abs() >= 85.0) {
                    continue;
                }
                let d = (f64::from(b[axis]) - f64::from(a[axis]) + 180.0).rem_euclid(360.0) - 180.0;
                if (0.015..=1.5).contains(&d.abs()) {
                    sample.axes[axis][round % 2].push(d);
                }
            }
        }
    }
    samples
        .into_iter()
        .collect::<Vec<_>>()
        .into_par_iter()
        .map(|(id, s)| {
            (
                id,
                SensitivityEvidence {
                    method_version: 1,
                    yaw: estimate(&s.axes[0][0], &s.axes[0][1]),
                    pitch: estimate(&s.axes[1][0], &s.axes[1][1]),
                },
            )
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    fn encoded_motion(sens: f64, null: bool) -> Vec<f64> {
        let mut seed = 123_u64;
        let mut angle: f64 = 17.123;
        let grid = 360.0 / 1_048_576.0;
        let mut last = ((angle / grid).floor() * grid) as f32;
        (0..4400)
            .map(|_| {
                seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
                let phase = (seed >> 32) as f64 / u32::MAX as f64;
                let count = ((seed >> 16) % 39) as f64 - 19.0;
                angle += (count + if null { phase - 0.5 } else { 0.0 }) * sens * AXIS_COEFFICIENT;
                angle = (angle + 180.0).rem_euclid(360.0) - 180.0;
                let next = ((angle / grid).floor() * grid) as f32;
                let delta = (f64::from(next) - f64::from(last) + 180.0).rem_euclid(360.0) - 180.0;
                last = next;
                delta
            })
            .filter(|d| (0.015..=1.5).contains(&d.abs()))
            .collect()
    }
    #[test]
    fn recovers_quantized_angles_and_rejects_random_phase_and_mixed_settings() {
        for sens in [0.25, 1.25, 1.0434562, 5.0] {
            let d = encoded_motion(sens, false);
            let result = estimate(&d[..d.len() / 2], &d[d.len() / 2..]);
            assert_eq!(result.status, "supported");
            // Two quantized endpoints leave finite-sample error in the fitted step.
            assert!(
                (result.sensitivity.unwrap() - sens).abs() < 0.0001,
                "expected {sens}, got {result:?}"
            );
        }
        let d = encoded_motion(1.7, true);
        assert_eq!(estimate(&d[..1000], &d[1000..]).status, "unsupported");
        let a = encoded_motion(1.25, false);
        let b = encoded_motion(1.7, false);
        assert_eq!(estimate(&a, &b).status, "unsupported");
        assert_eq!(estimate(&a[..499], &b).status, "insufficient");
    }
    #[test]
    fn filters_both_endpoints_and_keeps_rounds_and_players_separate() {
        use crate::model::ParsedGameEvent;
        let mut parsed = ParsedDemo {
            round_freeze_end_ticks: vec![0, 300, 600],
            events: vec![
                ParsedGameEvent {
                    name: "round_end".into(),
                    tick: 199,
                    ..Default::default()
                },
                ParsedGameEvent {
                    name: "round_end".into(),
                    tick: 499,
                    ..Default::default()
                },
                ParsedGameEvent {
                    name: "weapon_fire".into(),
                    tick: 100,
                    user_steam_id: Some(1),
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        for tick in -10..800 {
            if tick == 80 {
                continue;
            }
            for steam_id in [1, 2] {
                parsed.rows.push(ParsedPlayerTick {
                    tick,
                    steam_id,
                    is_alive: tick != 70,
                    sensitivity_angles: (tick != 50).then_some([
                        ((179.0 + tick as f32 * 0.022 + 180.0) % 360.0) - 180.0,
                        if tick == 10 {
                            85.0
                        } else {
                            tick as f32 * 0.022
                        },
                    ]),
                    ..Default::default()
                });
            }
        }
        let estimates = estimate_players(&parsed, None);
        assert_eq!(estimates[&1].yaw.discovery_samples, 127);
        assert_eq!(estimates[&1].pitch.discovery_samples, 125);
        assert_eq!(estimates[&1].yaw.heldout_samples, 199);
        assert_eq!(estimates[&2].yaw.discovery_samples, 193);
        let limited = estimate_players(&parsed, Some((300, 499)));
        assert_eq!(limited[&1].yaw.discovery_samples, 0);
        assert_eq!(limited[&1].yaw.heldout_samples, 199);
    }

    #[test]
    fn legacy_details_remain_readable() {
        let details: super::super::player_evidence::BrowserPlayerDetails =
            serde_json::from_str("{}").unwrap();
        assert!(details.sensitivity.is_none());
        let d = encoded_motion(1.25, false);
        let evidence = SensitivityEvidence {
            method_version: 1,
            yaw: estimate(&d, &d),
            pitch: estimate(&d, &d),
        };
        let details = super::super::player_evidence::BrowserPlayerDetails {
            sensitivity: Some(evidence),
            ..Default::default()
        };
        let restored: super::super::player_evidence::BrowserPlayerDetails =
            serde_json::from_slice(&serde_json::to_vec(&details).unwrap()).unwrap();
        assert_eq!(restored.sensitivity.unwrap().yaw.status, "supported");
    }
}
