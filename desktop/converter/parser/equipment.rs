// Copyright (c) 2026 unicbm. Licensed under the GNU Affero General Public License v3.0 only. See LICENSE in the project root.

use crate::first_pass::prop_controller::*;
use crate::second_pass::collect_data::{PropType, SharedStringSource};
use crate::second_pass::variants::PropColumn;
use ahash::AHashMap;

/// Equipment properties already covered by the inventory generation and active item links.
fn is_equipment(prop: &PropInfo) -> bool {
    prop.prop_type == PropType::Custom
        && matches!(
            prop.id,
            INVENTORY_AS_IDS_ID
                | INVENTORY_WEAPON_COSMETICS_ID
                | WEAPON_SKIN_ID
                | WEAPON_PAINT_SEED
                | WEAPON_FLOAT
                | WEAPON_STICKERS_ID
                | WEAPON_ORIGINGAL_OWNER_ID
                | GLOVE_PAINT_ID
                | GLOVE_PAINT_SEED
                | GLOVE_PAINT_FLOAT
        )
}

#[derive(Debug)]
pub struct PlayerColumnBatch {
    pub columns: AHashMap<u32, PropColumn>,
    pub(crate) snapshot_rows: Vec<usize>,
}

impl PlayerColumnBatch {
    pub fn snapshot_row(&self, row: usize) -> usize {
        if self.snapshot_rows.is_empty() {
            row
        } else {
            self.snapshot_rows[row]
        }
    }
}

impl From<AHashMap<u32, PropColumn>> for PlayerColumnBatch {
    fn from(columns: AHashMap<u32, PropColumn>) -> Self {
        Self {
            columns,
            snapshot_rows: Vec::new(),
        }
    }
}

#[derive(Debug, Default)]
pub(crate) struct SnapshotRows {
    slots: Vec<usize>,
    watched: Vec<u32>,
    latest: AHashMap<i32, (SnapshotKey, usize)>,
    count: usize,
    pub(crate) rows: Vec<usize>,
}

// Inventory invalidation covers entity creation/deletion, ownership, life
// state and cosmetic updates. Switching the active item is independent, and
// legacy getters can follow a different pawn via PlayerMetaData.
#[derive(Debug, PartialEq)]
struct SnapshotKey {
    generation: u64,
    team: Option<i32>,
    weapon: Option<i32>,
    metadata_weapon: Option<i32>,
}

impl SnapshotRows {
    pub(crate) fn split(
        slots: &mut Vec<usize>,
        props: &[PropInfo],
        strings: &[Option<SharedStringSource>],
    ) -> Self {
        use SharedStringSource::*;
        let mut snapshots = Self::default();
        for (slot, prop) in props.iter().enumerate() {
            // Roster changes already invalidate inventory. Watch team/controller
            // text and player color directly. Agent selection has its own state.
            let watched = matches!(strings[slot], Some(Team | Controller | Weapon | Color));
            if is_equipment(prop)
                || watched
                || prop.prop_type == PropType::Name
                || prop.id == USERID_ID
            {
                if !slots.contains(&slot) {
                    // Never mix sparse, full-length columns with snapshot indices.
                    return Self::default();
                }
                if watched {
                    snapshots.watched.push(prop.id);
                }
                snapshots.slots.push(slot);
            }
        }
        slots.retain(|slot| !snapshots.slots.contains(slot));
        snapshots
    }

    pub(crate) fn watches(&self, id: u32) -> bool {
        self.watched.contains(&id)
    }

    pub(crate) fn invalidate(&mut self) {
        self.latest.clear();
    }

    pub(crate) fn record(
        &mut self,
        pawn: i32,
        generation: u64,
        team: Option<i32>,
        weapon: Option<i32>,
        metadata_weapon: Option<i32>,
    ) -> &[usize] {
        if self.slots.is_empty() {
            return &[];
        }
        let key = SnapshotKey {
            generation,
            team,
            weapon,
            metadata_weapon,
        };
        if let Some((previous, index)) = self.latest.get(&pawn) {
            if *previous == key {
                self.rows.push(*index);
                return &[];
            }
        }
        self.latest.insert(pawn, (key, self.count));
        self.rows.push(self.count);
        self.count += 1;
        &self.slots
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snapshots_follow_each_pawn_and_both_active_item_links() {
        let mut equipment = SnapshotRows {
            slots: vec![3, 7],
            ..Default::default()
        };
        assert_eq!(equipment.record(1, 5, None, Some(8), Some(8)), &[3, 7]);
        assert_eq!(equipment.record(2, 5, None, Some(8), Some(8)), &[3, 7]);
        assert!(equipment.record(1, 5, None, Some(8), Some(8)).is_empty());
        assert_eq!(equipment.record(1, 5, None, Some(9), Some(8)), &[3, 7]);
        assert_eq!(equipment.record(1, 5, None, Some(9), None), &[3, 7]);
        assert_eq!(equipment.record(1, 6, None, Some(9), None), &[3, 7]);
        assert!(equipment.record(1, 6, None, Some(9), None).is_empty());
        assert_eq!(equipment.record(1, 6, Some(2), Some(9), None), &[3, 7]);
        equipment.invalidate();
        assert_eq!(equipment.record(1, 6, Some(2), Some(9), None), &[3, 7]);
        assert_eq!(equipment.rows, [0, 1, 0, 2, 3, 4, 4, 5, 6]);
    }
}
