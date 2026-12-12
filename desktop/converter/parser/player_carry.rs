// Copyright (c) 2026 unicbm. Licensed under the GNU Affero General Public License v3.0 only. See LICENSE in the project root.

//! Full packets seed network entities but can omit player commands and damage.
//! Decode each segment once. These properties are overwritten, never incremented
//! from their carried values, so only the leading missing samples need repair.

use crate::first_pass::parser::FirstPassOutput;
use crate::first_pass::prop_controller::USERCMD_SUBTICK_MOVES_BASEID;
use crate::second_pass::entities::{Entity, EntityType};
use crate::second_pass::other_netmessages::Class;
use crate::second_pass::parser::SecondPassOutput;
use crate::second_pass::variants::{PropColumn, VarVec, Variant};
use ahash::AHashMap;
use rayon::prelude::*;

type Identity = (i32, u32, u32);
type Carry = AHashMap<Identity, AHashMap<u32, Variant>>;

fn identity(entity: &Entity) -> Identity {
    (entity.entity_id, entity.serial, entity.cls_id)
}

fn is_player(entity: &Entity, classes: &[Class]) -> bool {
    matches!(
        classes[entity.cls_id as usize].name.as_str(),
        "CCSPlayerPawn" | "CCSPlayerController"
    )
}

#[derive(Debug, Default)]
pub(crate) struct OpeningRows {
    slots: Vec<Option<usize>>,
    players: Vec<PlayerRows>,
    count: usize,
}

#[derive(Debug, Default)]
struct PlayerRows {
    key: Identity,
    rows: Vec<usize>,
    missing_commands: usize,
}

impl OpeningRows {
    pub(crate) fn begin(&mut self, entities: &[Option<Entity>], classes: &[Class]) {
        self.slots.resize(entities.len(), None);
        for entity in entities.iter().flatten().filter(|e| is_player(e, classes)) {
            self.slots[entity.entity_id as usize] = Some(self.players.len());
            self.players.push(PlayerRows {
                key: identity(entity),
                ..Default::default()
            });
        }
    }

    pub(crate) fn on_create(&mut self, id: i32) {
        // A replacement never inherits the preceding occupant's open row list.
        if let Some(slot) = self.slots.get_mut(id as usize) {
            *slot = None;
        }
    }

    pub(crate) fn record(&mut self, pawn: Option<&Entity>, controller: Option<&Entity>) {
        for (entity, is_controller) in [(pawn, false), (controller, true)] {
            let Some(entity) = entity else { continue };
            let Some(&Some(index)) = self.slots.get(entity.entity_id as usize) else {
                continue;
            };
            if is_controller != (entity.entity_type == EntityType::PlayerController) {
                continue;
            }
            let player = &mut self.players[index];
            // Both command writers set subticks and any requested history together.
            // Their columns represent both missing and explicitly empty as [].
            if !is_controller
                && player.missing_commands == player.rows.len()
                && !entity.props.contains_key(&USERCMD_SUBTICK_MOVES_BASEID)
            {
                player.missing_commands += 1;
            }
            player.rows.push(self.count);
        }
        self.count += 1;
    }
}

fn fill_prefix<T: Copy>(values: &mut [Option<T>], rows: &[usize], value: T) {
    for &row in rows {
        if values[row].is_some() {
            break;
        }
        values[row] = Some(value);
    }
}

impl PlayerRows {
    fn fill(&self, column: &mut PropColumn, value: &Variant) {
        let data = column.data.get_or_insert_with(|| {
            let mut data = VarVec::new(value);
            for _ in 0..std::mem::take(&mut column.num_nones) {
                data.push_none();
            }
            data
        });
        match (data, value) {
            (VarVec::U32(v), Variant::U32(x)) => fill_prefix(v, &self.rows, *x),
            (VarVec::I32(v), Variant::I32(x)) => fill_prefix(v, &self.rows, *x),
            (VarVec::U64(v), Variant::U64(x)) => fill_prefix(v, &self.rows, *x),
            (VarVec::F32(v), Variant::F32(x)) => fill_prefix(v, &self.rows, *x),
            (VarVec::Bool(v), Variant::Bool(x)) => fill_prefix(v, &self.rows, *x),
            (VarVec::UserCmdSubtickMoves(v), Variant::UserCmdSubtickMoves(x)) => {
                for &row in &self.rows[..self.missing_commands] {
                    v[row] = x.clone();
                }
            }
            (VarVec::InputHistory(v), Variant::InputHistory(x)) => {
                for &row in &self.rows[..self.missing_commands] {
                    v[row] = x.clone();
                }
            }
            _ => unreachable!("unexpected carried player column type"),
        }
    }
}

pub(crate) fn stitch(outputs: &mut [SecondPassOutput], input: &FirstPassOutput<'_>) {
    if outputs.len() < 2 {
        return;
    }
    let ids: Vec<_> = input
        .prop_controller
        .prop_infos
        .iter()
        .filter(|p| {
            p.prop_friendly_name == "damage_total" || p.prop_friendly_name.starts_with("usercmd_")
        })
        .map(|p| (p.id, p.prop_friendly_name == "damage_total"))
        .collect();
    // Propagate through segments where this entity had no update for a field.
    let mut seeds = vec![Carry::default()];
    for (i, output) in outputs[..outputs.len() - 1].iter().enumerate() {
        let mut next = Carry::default();
        for entity in output
            .entities
            .iter()
            .flatten()
            .filter(|e| is_player(e, input.cls_by_id))
        {
            let key = identity(entity);
            let controller = entity.entity_type == EntityType::PlayerController;
            let old = output
                .opening_rows
                .slots
                .get(entity.entity_id as usize)
                .and_then(|slot| *slot)
                .and_then(|_| seeds[i].get(&key));
            let props = ids
                .iter()
                .filter(|(_, for_controller)| *for_controller == controller)
                .filter_map(|(id, _)| {
                    let value = entity.props.get(id).or_else(|| old?.get(id))?;
                    Some((*id, value.clone()))
                })
                .collect();
            next.insert(key, props);
        }
        seeds.push(next);
    }
    outputs
        .par_iter_mut()
        .zip(seeds)
        .for_each(|(output, carry)| {
            for player in std::mem::take(&mut output.opening_rows).players {
                if player.rows.is_empty() {
                    continue;
                }
                if let Some(props) = carry.get(&player.key) {
                    for (id, value) in props {
                        player.fill(output.df.get_mut(id).expect("missing player column"), value);
                    }
                }
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::first_pass::sendtables::Serializer;
    use crate::second_pass::variants::UserCmdSubtickMove;
    use std::sync::Arc;

    #[test]
    fn scalar_carry_is_player_local_and_stops_at_explicit_zero() {
        let player = PlayerRows {
            rows: vec![0, 2, 4],
            ..Default::default()
        };
        let mut column = PropColumn {
            data: Some(VarVec::U64(vec![None, None, Some(0), Some(4), None])),
            num_nones: 0,
        };
        player.fill(&mut column, &Variant::U64(1 << 40));
        assert_eq!(
            column.data,
            Some(VarVec::U64(vec![
                Some(1 << 40),
                None,
                Some(0),
                Some(4),
                None
            ]))
        );

        let mut absent = PropColumn {
            data: None,
            num_nones: 5,
        };
        player.fill(&mut absent, &Variant::F32(-0.0));
        let Some(VarVec::F32(values)) = absent.data else {
            panic!()
        };
        assert_eq!(absent.num_nones, 0);
        assert_eq!(values[4].unwrap().to_bits(), (-0.0_f32).to_bits());
        assert_eq!(values[1], None);
    }

    #[test]
    fn empty_command_and_recreated_entity_end_inheritance() {
        let class = Class {
            class_id: 0,
            name: "CCSPlayerPawn".into(),
            serializer: Serializer {
                name: String::new(),
                fields: vec![],
            },
        };
        let mut pawn = Entity {
            entity_id: 1,
            serial: 42,
            cls_id: 0,
            entity_type: EntityType::Normal,
            props: AHashMap::default(),
            cosmetic_revision: 0,
            usercmd_scalar_cache: None,
        };
        let mut opening = OpeningRows::default();
        opening.begin(&[None, Some(pawn.clone())], &[class]);
        opening.record(Some(&pawn), None);
        pawn.props.insert(
            USERCMD_SUBTICK_MOVES_BASEID,
            Variant::UserCmdSubtickMoves(Arc::default()),
        );
        opening.record(Some(&pawn), None);
        opening.on_create(1);
        pawn.serial += 1;
        pawn.props.clear();
        opening.record(Some(&pawn), None);
        let player = &opening.players[0];
        assert_eq!(player.key, (1, 42, 0));
        assert_eq!(player.rows, [0, 1]);
        let mut column = PropColumn {
            data: Some(VarVec::UserCmdSubtickMoves(vec![Arc::default(); 3])),
            num_nones: 0,
        };
        let movement = UserCmdSubtickMove {
            when: 0.5,
            button: 1,
            pressed: true,
            analog_forward: 0.0,
            analog_left: 0.0,
            pitch_delta: 0.0,
            yaw_delta: 0.0,
        };
        player.fill(
            &mut column,
            &Variant::UserCmdSubtickMoves(Arc::from([movement])),
        );
        let Some(VarVec::UserCmdSubtickMoves(values)) = column.data else {
            panic!()
        };
        assert_eq!(values[0].len(), 1);
        assert!(values[1].is_empty() && values[2].is_empty());
    }
}
