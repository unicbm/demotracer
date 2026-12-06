/*---------------------------------------------------------------------------------------------
 * Copyright (c) 2026 unicbm. All rights reserved.
 * Licensed under the GNU Affero General Public License v3.0 only.
 * See LICENSE in the project root for license information.
 *--------------------------------------------------------------------------------------------*/

use crate::model::{ParsedDemo, RoundNotice};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::ops::Bound::{Excluded, Included};

struct Attempt {
    start: i32,
    end: i32,
    export: u32,
    notice: RoundNotice,
}

pub(crate) struct RoundHistory {
    attempts: Vec<Attempt>,
    restored: bool,
}

impl RoundHistory {
    pub fn read(parsed: &ParsedDemo) -> Self {
        let mut history = Self {
            attempts: Vec::new(),
            restored: false,
        };
        let Some(live) = parsed
            .events
            .iter()
            .filter(|e| e.name == "round_announce_match_start")
            .map(|e| e.tick)
            .max()
        else {
            return history;
        };
        let finish = parsed
            .events
            .iter()
            .filter(|e| e.name == "cs_win_panel_match" && e.tick >= live)
            .map(|e| e.tick)
            .min()
            .unwrap_or(i32::MAX);
        let starts: BTreeSet<_> = parsed
            .events
            .iter()
            .filter(|e| e.name == "round_start" && e.tick <= finish)
            .map(|e| e.tick)
            .collect();
        let ends: BTreeSet<_> = parsed
            .events
            .iter()
            .filter(|e| {
                e.name == "round_end"
                    && e.winner_side.is_some()
                    && (live..=finish).contains(&e.tick)
            })
            .map(|e| e.tick)
            .collect();
        let disconnects: BTreeSet<_> = parsed
            .events
            .iter()
            .filter(|e| e.name == "player_disconnect")
            .map(|e| e.tick)
            .collect();
        if starts.is_empty() || ends.is_empty() {
            return history;
        }

        // The server's completed-round counter at a round start identifies the
        // score being resumed. An event sequence number would count both attempts.
        let mut counters: HashMap<_, Option<u32>> =
            starts.iter().map(|&tick| (tick, None)).collect();
        for row in &parsed.rows {
            if let Some(counter) = counters.get_mut(&row.tick) {
                *counter = Some(row.round);
            }
        }
        let freezes: BTreeSet<_> = parsed.round_freeze_end_ticks.iter().copied().collect();
        let mut official = BTreeMap::<u32, usize>::new();
        let mut replay_numbers = BTreeSet::new();
        let mut starts = starts.into_iter().peekable();
        while let Some(start) = starts.next() {
            let next = starts.peek().copied().unwrap_or(i32::MAX);
            if next <= live {
                continue;
            }
            let Some(source) = counters[&start] else {
                continue;
            };
            // A completed round with this number (or a later one) is now void.
            for (number, index) in official.split_off(&source) {
                history.attempts[index].notice.rolled_back = true;
                replay_numbers.insert(number);
                history.restored = true;
            }
            let winner = ends
                .range((Included(start), Excluded(next)))
                .next()
                .copied();
            // A server may enter freeze time for the next round just before
            // restoring a backup. Keep played attempts, not an empty freeze.
            if winner.is_none() && freezes.range(start..next).next().is_none() {
                continue;
            }
            let end = winner.unwrap_or_else(|| next.saturating_sub(1).min(finish));
            if winner.is_some() {
                official.insert(source, history.attempts.len());
            }
            history.attempts.push(Attempt {
                start,
                end,
                export: source,
                notice: RoundNotice {
                    match_round: source + 1,
                    disconnected: disconnects.range(start..=end).next().is_some(),
                    rolled_back: false,
                    replayed: replay_numbers.contains(&source),
                },
            });
        }
        if history.restored {
            // Playback commands need a unique id for each recorded attempt.
            for (index, attempt) in history.attempts.iter_mut().enumerate() {
                attempt.export = index as u32;
            }
        }
        history
    }

    fn at(&self, tick: i32) -> Option<&Attempt> {
        self.attempts
            .get(self.attempts.partition_point(|a| a.end < tick))
            .filter(|a| a.start <= tick)
    }

    pub fn export_round(&self, tick: i32, source: u32) -> Option<u32> {
        if self.restored {
            self.at(tick).map(|a| a.export)
        } else {
            Some(source)
        }
    }

    pub fn counts(&self, tick: i32) -> bool {
        !self.restored || self.at(tick).is_none_or(|a| !a.notice.rolled_back)
    }

    pub fn notice(&self, round: u32) -> Option<RoundNotice> {
        let attempt = self.attempts.iter().find(|a| a.export == round)?;
        (self.restored || attempt.notice.disconnected).then_some(attempt.notice)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{ParsedGameEvent, ParsedPlayerTick};

    #[test]
    fn only_the_revoked_attempt_is_excluded() {
        let mut demo = ParsedDemo::default();
        for (tick, name) in [
            (10, "round_start"),
            (12, "round_announce_match_start"),
            (14, "player_disconnect"),
            (20, "round_end"),
            (21, "round_start"),
            (30, "round_start"),
            (40, "round_end"),
            (41, "round_start"),
            (44, "player_disconnect"),
            (50, "round_end"),
        ] {
            demo.events.push(ParsedGameEvent {
                tick,
                name: name.into(),
                winner_side: (name == "round_end").then_some(2),
                ..Default::default()
            });
        }
        demo.round_freeze_end_ticks = vec![12, 32, 42];
        for (tick, round) in [(10, 0), (21, 1), (30, 0), (41, 1)] {
            demo.rows.push(ParsedPlayerTick {
                tick,
                round,
                ..Default::default()
            });
        }
        let history = RoundHistory::read(&demo);
        assert_eq!(history.attempts.len(), 3);
        assert!(!history.counts(20));
        assert!(history.counts(40) && history.counts(50));
        assert!(history.notice(0).unwrap().rolled_back && history.notice(0).unwrap().disconnected);
        assert!(history.notice(1).unwrap().replayed);
        assert!(history.notice(2).unwrap().disconnected);
        assert_eq!(history.export_round(15, 0), Some(0));
        assert_eq!(history.export_round(35, 0), Some(1));
    }
}
