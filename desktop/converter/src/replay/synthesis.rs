/*---------------------------------------------------------------------------------------------
 * Copyright (c) 2026 unicbm. All rights reserved.
 * Licensed under the GNU Affero General Public License v3.0 only.
 * See LICENSE in the project root for license information.
 *--------------------------------------------------------------------------------------------*/

use crate::model::source_state::{changes_between, ParsedSourceStates, SourceState};
use crate::model::{
    Cs2Rec, Cs2RecHeader, ParsedPlayerTick, ParsedProjectile, ReplayProjectile, ReplayTick,
    SubtickMove,
};
use crate::{Error, Result};

pub const MAX_SUBTICKS_PER_TICK: usize = 36;
const MAX_PLAYER_VELOCITY_COMPONENT: f32 = 4096.0;

#[derive(Clone, Copy, Debug, Default)]
pub struct SynthesisOptions {
    pub play_start_tick_index: u32,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct SynthesisStats {
    pub source_subticks: usize,
    pub written_subticks: usize,
    pub ticks_with_source_subticks: usize,
    pub ticks_with_written_subticks: usize,
    pub dropped_invalid_subticks: usize,
    pub dropped_overflow_subticks: usize,
    pub truncated_button_subticks: usize,
}

impl SynthesisStats {
    pub fn add_assign(&mut self, other: &Self) {
        self.source_subticks += other.source_subticks;
        self.written_subticks += other.written_subticks;
        self.ticks_with_source_subticks += other.ticks_with_source_subticks;
        self.ticks_with_written_subticks += other.ticks_with_written_subticks;
        self.dropped_invalid_subticks += other.dropped_invalid_subticks;
        self.dropped_overflow_subticks += other.dropped_overflow_subticks;
        self.truncated_button_subticks += other.truncated_button_subticks;
    }
}

pub(crate) fn synthesize_player_rec_with_row_refs(
    rows: &[&ParsedPlayerTick],
    source_states: &ParsedSourceStates,
    projectiles: &[&ParsedProjectile],
    map: &str,
    tick_rate: f32,
    round: u32,
    options: SynthesisOptions,
) -> Result<(Cs2Rec, SynthesisStats)> {
    if rows.len() < 2 {
        return Err(Error::InvalidDemo(
            "need at least two player rows to synthesize replay".to_string(),
        ));
    }
    for pair in rows.windows(2) {
        let current = pair[0];
        let next = pair[1];
        let expected_tick = i64::from(current.tick) + 1;
        if i64::from(next.tick) != expected_tick {
            return Err(Error::InvalidDemo(format!(
                "player {} replay source ticks are not consecutive: {} -> {} (expected {})",
                current.steam_id, current.tick, next.tick, expected_tick
            )));
        }
    }
    if options.play_start_tick_index as usize >= rows.len().saturating_sub(1) {
        return Err(Error::InvalidDemo(format!(
            "play start tick index {} is outside {} synthesized ticks",
            options.play_start_tick_index,
            rows.len().saturating_sub(1)
        )));
    }
    let first = rows[0];
    let mut source_state_changes = Vec::new();
    let mut source_state_cursor = source_states.cursor(first.steam_id);
    let mut previous_source_state = SourceState::default();
    let mut source_clock_change = None;
    let mut ticks = Vec::with_capacity(rows.len().saturating_sub(1));
    let mut subticks = Vec::new();
    let mut command_frames = Vec::with_capacity(rows.len().saturating_sub(1));
    let mut stats = SynthesisStats::default();
    for pair in rows.windows(2) {
        let pre_row = pair[0];
        let post_row = pair[1];
        let source_state = source_state_cursor.seek(pre_row.source_state_index);
        changes_between(
            &previous_source_state,
            source_state,
            ticks.len() as u32,
            &mut source_state_changes,
            &mut source_clock_change,
        );
        previous_source_state.clone_from(source_state);
        if !pre_row.velocity[2].is_finite() || !post_row.velocity[2].is_finite() {
            return Err(Error::InvalidDemo(format!(
                "missing authoritative fall velocity for player {} at tick {}",
                pre_row.steam_id, pre_row.tick
            )));
        }
        let mut pre = pre_row.snapshot();
        let mut post = post_row.snapshot();
        normalize_impossible_player_velocity(&mut pre);
        normalize_impossible_player_velocity(&mut post);
        // Demo rows contain the result of their usercmd. Replay the command
        // that produced post from pre, not the command already reflected in pre.
        command_frames.push(post_row.command_frame());
        let num_subtick = append_subticks(post_row, &mut stats, &mut subticks);
        ticks.push(ReplayTick {
            pre,
            post,
            weapon_def_index: normalize_replay_weapon_def_index(pre_row.item_def_idx),
            num_subtick,
        });
    }
    let replay_projectiles = synthesize_projectiles(rows, projectiles, ticks.len());

    Ok((
        Cs2Rec {
            source_state_changes,
            header: Cs2RecHeader {
                version: crate::model::DTR_FORMAT_VERSION,
                tick_rate,
                map: map.to_string(),
                round,
                side: first.team_num,
                steam_id: first.steam_id,
                player_name: first.name.to_string(),
                flags: 0,
                play_start_tick_index: options.play_start_tick_index,
            },
            ticks,
            projectiles: replay_projectiles,
            high_fidelity: crate::model::HighFidelityMetadata::default(),
            subticks,
            command_frames,
            movement_extras: Vec::new(),
        },
        stats,
    ))
}

fn synthesize_projectiles(
    rows: &[&ParsedPlayerTick],
    projectiles: &[&ParsedProjectile],
    tick_count: usize,
) -> Vec<ReplayProjectile> {
    if rows.is_empty() || tick_count == 0 {
        return Vec::new();
    }

    let steam_id = rows[0].steam_id;
    // Source ticks were validated as consecutive before synthesis. Projectiles
    // belong to the post-state tick of each replay command.
    let first_tick = i64::from(rows[1].tick);

    let mut out = projectiles
        .iter()
        .filter(|projectile| projectile.steam_id == steam_id)
        .filter_map(|projectile| {
            let offset = i64::from(projectile.tick) - first_tick;
            if offset < 0 || offset >= tick_count as i64 {
                return None;
            }
            Some(ReplayProjectile {
                tick_index: offset as u32,
                kind: projectile.kind,
                weapon_def_index: projectile.weapon_def_index,
                initial_position: projectile.initial_position,
                initial_velocity: projectile.initial_velocity,
            })
        })
        .collect::<Vec<_>>();
    out.sort_by_key(|projectile| projectile.tick_index);
    out
}

fn append_subticks(
    row: &ParsedPlayerTick,
    stats: &mut SynthesisStats,
    output: &mut Vec<SubtickMove>,
) -> u32 {
    stats.source_subticks += row.subtick_moves.len();
    stats.truncated_button_subticks += row.subtick_button_truncated;
    if !row.subtick_moves.is_empty() {
        stats.ticks_with_source_subticks += 1;
    }

    let start = output.len();
    for subtick in &row.subtick_moves {
        if !subtick_is_valid(subtick) {
            stats.dropped_invalid_subticks += 1;
        } else if output.len() - start < MAX_SUBTICKS_PER_TICK {
            output.push(*subtick);
        } else {
            stats.dropped_overflow_subticks += 1;
        }
    }

    let written = output.len() - start;
    if written > 0 {
        stats.ticks_with_written_subticks += 1;
        stats.written_subticks += written;
    }
    written as u32
}

fn subtick_is_valid(subtick: &SubtickMove) -> bool {
    subtick.when.is_finite()
        && subtick.when < 1.0
        && subtick.pressed.is_finite()
        && subtick.analog_forward.is_finite()
        && subtick.analog_left.is_finite()
        && subtick.pitch_delta.is_finite()
        && subtick.yaw_delta.is_finite()
}

fn normalize_replay_weapon_def_index(def: i32) -> i32 {
    if is_cs2_knife_def_index(def) {
        42
    } else {
        def
    }
}

fn normalize_impossible_player_velocity(snapshot: &mut crate::model::MovementSnapshot) {
    if snapshot
        .velocity
        .iter()
        .any(|component| component.abs() > MAX_PLAYER_VELOCITY_COMPONENT)
    {
        snapshot.velocity = [0.0, 0.0, 0.0];
    }
}

fn is_cs2_knife_def_index(def: i32) -> bool {
    // CS2 demos can report the active knife as the equipped cosmetic item
    // definition. BotController treats canonical def 42 as "the bot's own
    // knife", so the file format stores every knife variant as 42.
    crate::cosmetics::catalog::valid_knife_item_def_index(def)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::source_state::{SourceStateChange, SourceStateChunk};
    use std::num::NonZeroUsize;

    fn synthesize_player_rec(
        rows: &[ParsedPlayerTick],
        map: &str,
        tick_rate: f32,
        round: u32,
    ) -> Result<Cs2Rec> {
        synthesize_player_rec_with_options(
            rows,
            &[],
            map,
            tick_rate,
            round,
            SynthesisOptions::default(),
        )
        .map(|(rec, _)| rec)
    }

    fn synthesize_player_rec_with_options(
        rows: &[ParsedPlayerTick],
        projectiles: &[ParsedProjectile],
        map: &str,
        tick_rate: f32,
        round: u32,
        options: SynthesisOptions,
    ) -> Result<(Cs2Rec, SynthesisStats)> {
        synthesize_player_rec_with_row_refs(
            &rows.iter().collect::<Vec<_>>(),
            &ParsedSourceStates::default(),
            &projectiles.iter().collect::<Vec<_>>(),
            map,
            tick_rate,
            round,
            options,
        )
    }

    fn row(tick: i32, weapon: i32) -> ParsedPlayerTick {
        ParsedPlayerTick {
            source_state_index: None,
            tick,
            steam_id: 42,
            name: "p".into(),
            team_num: 2,
            is_alive: true,
            round: 1,
            round_in_progress: true,
            is_freeze_period: false,
            game_time: Some(tick as f32 / 64.0),
            origin: [tick as f32, 0.0, 64.0],
            velocity: [1.0, 2.0, 3.0],
            pitch: 4.0,
            yaw: 5.0,
            sensitivity_angles: None,
            buttons: 1,
            buttonstates_present: true,
            buttonstate1: 1,
            buttonstate2: 1,
            buttonstate3: 0,
            usercmd_forward_move: Some(12.5),
            usercmd_left_move: Some(-4.0),
            usercmd_up_move: Some(0.25),
            usercmd_pitch: Some(40.0),
            usercmd_yaw: Some(50.0),
            usercmd_roll: Some(0.0),
            usercmd_mouse_dx: Some(3),
            usercmd_mouse_dy: Some(-2),
            usercmd_weapon_select: Some(123),
            usercmd_left_hand_desired: Some(true),
            usercmd_client_tick: Some(tick),
            usercmd_attack1_start_history_index: -1,
            usercmd_attack2_start_history_index: -1,
            has_input_history: false,
            item_def_idx: weapon,
            inventory_as_ids: Vec::new(),
            inventory_weapon_cosmetics: Vec::new().into(),
            music_kit_id: None,
            scoreboard_flair: None,
            agent_item_def_index: None,
            agent_skin: None,
            active_weapon_paint_kit: None,
            active_weapon_paint_seed: None,
            active_weapon_paint_wear: None,
            active_weapon_original_owner_steam_id: None,
            active_weapon_item_account_id: None,
            active_weapon_item_id: None,
            active_weapon_custom_name: None,
            active_weapon_stickers: Vec::new(),
            glove_item_def_index: None,
            glove_paint_kit: None,
            glove_paint_seed: None,
            glove_paint_wear: None,
            crosshair_code: None,
            viewmodel_left_handed: None,
            viewmodel_fov: None,
            viewmodel_offset_x: None,
            viewmodel_offset_y: None,
            viewmodel_offset_z: None,
            scoreboard_score: None,
            scoreboard_mvps: None,
            scoreboard_kills: None,
            scoreboard_deaths: None,
            scoreboard_assists: None,
            scoreboard_headshot_kills: None,
            scoreboard_damage: None,
            armor_value: 0,
            has_helmet: false,
            has_defuser: false,
            round_start_equip_value: 0,
            equipment_value_total: 0,
            money_saved_total: 0,
            cash_spent_this_round: 0,
            account_balance: None,
            entity_flags: 1,
            move_type: 2,
            duck_amount: None,
            duck_speed: None,
            ladder_normal: None,
            ducked: None,
            ducking: None,
            desires_duck: None,
            subtick_moves: Vec::new(),
            subtick_button_truncated: 0,
            player_user_id: None,
            player_entity_id: None,
            player_color: None,
            team_rounds_total: None,
            team_name: None,
            team_clan_name: None,
            clan_tag: None,
            clan_id: None,
        }
    }

    #[test]
    fn interpolated_row_clears_source_state_until_next_real_sample() {
        let mut rows = [row(100, 7), row(101, 7), row(102, 7), row(103, 7)];
        rows[0].source_state_index = NonZeroUsize::new(2);
        rows[2].source_state_index = NonZeroUsize::new(3);
        let mut state = SourceState::default();
        state.set(2, 0);
        let source_states = ParsedSourceStates {
            chunks: vec![SourceStateChunk::encode([
                (42, SourceState::default()),
                (42, state.clone()),
                (42, state),
            ])],
        };
        let (record, _) = synthesize_player_rec_with_row_refs(
            &rows.iter().collect::<Vec<_>>(),
            &source_states,
            &[],
            "de_nuke",
            64.0,
            1,
            SynthesisOptions::default(),
        )
        .unwrap();

        assert_eq!(
            record.source_state_changes,
            [1, 0, 1]
                .into_iter()
                .enumerate()
                .map(|(tick_index, present)| SourceStateChange {
                    tick_index: tick_index as u32,
                    field_id: 2,
                    value_bits: 0,
                    present,
                })
                .collect::<Vec<_>>(),
        );
    }

    fn subtick(when: f32, button: u32) -> SubtickMove {
        SubtickMove {
            when,
            button,
            pressed: 1.0,
            analog_forward: 0.25,
            analog_left: 0.5,
            pitch_delta: 0.75,
            yaw_delta: 1.0,
        }
    }

    fn projectile(
        tick: i32,
        steam_id: u64,
        kind: crate::model::ProjectileKind,
    ) -> ParsedProjectile {
        ParsedProjectile {
            tick,
            steam_id,
            name: "p".to_string(),
            grenade_type: format!("{kind:?}"),
            kind,
            weapon_def_index: kind.weapon_def_index(),
            initial_position: [tick as f32, 1.0, 2.0],
            initial_velocity: [3.0, tick as f32, 4.0],
            detonation_position: [5.0, 6.0, tick as f32],
            ..ParsedProjectile::default()
        }
    }

    #[test]
    fn synthesis_uses_adjacent_rows_as_pre_post() {
        let rec = synthesize_player_rec(&[row(10, 7), row(11, 7), row(12, 9)], "de_nuke", 64.0, 1)
            .unwrap();
        assert_eq!(rec.ticks.len(), 2);
        assert_eq!(rec.ticks[0].pre.origin[0], 10.0);
        assert_eq!(rec.ticks[0].post.origin[0], 11.0);
        assert_eq!(rec.ticks[1].weapon_def_index, 7);
        assert_eq!(rec.command_frames.len(), 2);
        assert_eq!(rec.command_frames[0].forward_move, 12.5);
        assert_eq!(rec.command_frames[0].left_move, -4.0);
        assert_eq!(rec.command_frames[0].up_move, 0.25);
        assert_eq!(rec.command_frames[0].pitch, 40.0);
        assert_eq!(rec.command_frames[0].yaw, 50.0);
        assert_eq!(rec.command_frames[0].mouse_dx, 3);
        assert_eq!(rec.command_frames[0].mouse_dy, -2);
        assert_eq!(rec.command_frames[0].left_hand_desired, 1);
        assert_ne!(
            rec.command_frames[0].fields & crate::model::COMMAND_FIELD_FORWARD_MOVE,
            0
        );
        assert!(rec.subticks.is_empty());
    }

    #[test]
    fn synthesis_clears_impossible_spawn_transition_velocity() {
        let first = row(10, 7);
        let mut artifact = row(11, 7);
        artifact.velocity = [126_715.7, 91_870.14, 256.0];
        let last = row(12, 7);

        let rec = synthesize_player_rec(&[first, artifact, last], "de_nuke", 64.0, 1).unwrap();

        assert_eq!(rec.ticks[0].post.velocity, [0.0, 0.0, 0.0]);
        assert_eq!(rec.ticks[1].pre.velocity, [0.0, 0.0, 0.0]);
    }

    #[test]
    fn synthesis_rejects_non_consecutive_source_ticks() {
        let error =
            synthesize_player_rec(&[row(10, 7), row(12, 7)], "de_nuke", 64.0, 1).unwrap_err();

        assert!(matches!(
            error,
            Error::InvalidDemo(message)
                if message.contains("player 42")
                    && message.contains("10 -> 12")
                    && message.contains("expected 11")
        ));
    }

    #[test]
    fn synthesis_canonicalizes_cs2_lib_knife_def_indices() {
        let rec = synthesize_player_rec(
            &[
                row(10, 42),
                row(11, 59),
                row(12, 526),
                row(13, 508),
                row(14, 7),
            ],
            "de_nuke",
            64.0,
            1,
        )
        .unwrap();
        assert_eq!(rec.ticks[0].weapon_def_index, 42);
        assert_eq!(rec.ticks[1].weapon_def_index, 42);
        assert_eq!(rec.ticks[2].weapon_def_index, 42);
        assert_eq!(rec.ticks[3].weapon_def_index, 42);
    }

    #[test]
    fn silent_reload_hold_release_and_tap_survive_archive_roundtrip() {
        const RELOAD: u64 = 1 << 13;
        // Press, hold for four commands, release, then tap within one command.
        let planes = [
            (RELOAD, RELOAD, 0),
            (RELOAD, 0, 0),
            (RELOAD, 0, 0),
            (RELOAD, 0, 0),
            (0, RELOAD, 0),
            (0, 0, RELOAD),
        ];
        let mut rows = vec![row(100, 7)];
        for (index, &(held, changed, scroll)) in planes.iter().enumerate() {
            let mut sample = row(101 + index as i32, 7);
            sample.buttonstates_present = true;
            sample.buttonstate1 = held;
            sample.buttonstate2 = changed;
            sample.buttonstate3 = scroll;
            if index == 0 || index == 5 {
                sample.subtick_moves.push(subtick(0.125, RELOAD as u32));
            }
            if index == 4 || index == 5 {
                let mut release = subtick(0.75, RELOAD as u32);
                release.pressed = 0.0;
                sample.subtick_moves.push(release);
            }
            rows.push(sample);
        }
        let rec = synthesize_player_rec(&rows, "de_dust2", 64.0, 1).unwrap();
        let mut bytes = Vec::new();
        crate::rec_writer::write_rec(&mut bytes, &rec).unwrap();
        let decoded = crate::rec_writer::read_rec(&mut bytes.as_slice()).unwrap();
        for (command, &(held, changed, scroll)) in decoded.command_frames.iter().zip(&planes) {
            assert_eq!(
                (command.buttons, command.buttons1, command.buttons2),
                (held, changed, scroll)
            );
            assert_ne!(command.fields & crate::model::COMMAND_FIELD_BUTTONS, 0);
        }
        assert_eq!(decoded.command_frames.len(), planes.len());
        assert_eq!(decoded.subticks, rec.subticks);
        assert_eq!(decoded.subticks.len(), 4);
    }

    #[test]
    fn synthesis_preserves_wire_order_and_bounds_subticks() {
        let r0 = row(10, 7);
        let mut r1 = row(11, 7);
        r1.subtick_moves = vec![
            subtick(-1.0 / 128.0, 4),
            subtick(0.7, 2),
            subtick(1.0, 3),
            subtick(0.1, 1),
        ];
        r1.subtick_button_truncated = 1;
        let mut r2 = row(12, 7);
        r2.subtick_moves = (0..40).map(|i| subtick(i as f32 / 80.0, i)).collect();

        let (rec, stats) = synthesize_player_rec_with_options(
            &[r0, r1, r2],
            &[],
            "de_nuke",
            64.0,
            1,
            SynthesisOptions::default(),
        )
        .unwrap();

        assert_eq!(rec.ticks[0].num_subtick, 3);
        assert_eq!(rec.ticks[1].num_subtick, MAX_SUBTICKS_PER_TICK as u32);
        assert_eq!(rec.subticks[0].when.to_bits(), (-1.0_f32 / 128.0).to_bits());
        assert_eq!(rec.subticks[0].button, 4);
        assert_eq!(rec.subticks[1].button, 2);
        assert_eq!(rec.subticks[2].button, 1);
        assert_eq!(stats.source_subticks, 44);
        assert_eq!(stats.written_subticks, 39);
        assert_eq!(stats.ticks_with_source_subticks, 2);
        assert_eq!(stats.ticks_with_written_subticks, 2);
        assert_eq!(stats.dropped_invalid_subticks, 1);
        assert_eq!(stats.dropped_overflow_subticks, 4);
        assert_eq!(stats.truncated_button_subticks, 1);
    }

    #[test]
    fn jump_throw_command_runs_from_grounded_pre_to_airborne_post() {
        let mut grounded = row(3261, 47);
        grounded.origin[2] = -167.96875;
        grounded.velocity[2] = 0.0;
        grounded.buttonstate2 = 0;
        let mut airborne = row(3262, 47);
        airborne.origin[2] = -165.734375;
        airborne.velocity[2] = 292.828125;
        airborne.entity_flags = 0;
        airborne.buttonstate1 = 0;
        airborne.buttonstate2 = 1;
        airborne.buttonstate3 = 2; // Mouse-wheel jump: press and release in one command.
        let mut jump_release = subtick(0.515625, 2);
        jump_release.pressed = 0.0;
        let mut release = subtick(0.625, 1);
        release.pressed = 0.0;
        airborne.subtick_moves = vec![subtick(0.515625, 2), jump_release, release];

        let rec = synthesize_player_rec(&[grounded, airborne], "de_mirage", 64.0, 1).unwrap();

        assert_eq!(rec.ticks[0].pre.velocity[2], 0.0);
        assert_eq!(rec.ticks[0].pre.entity_flags & 1, 1);
        assert_eq!(rec.ticks[0].post.velocity[2], 292.828125);
        assert_eq!(rec.command_frames[0].buttons, 0);
        assert_eq!(rec.command_frames[0].buttons1, 1);
        assert_eq!(rec.command_frames[0].buttons2, 2);
        assert_eq!(
            rec.subticks,
            vec![subtick(0.515625, 2), jump_release, release]
        );
    }

    #[test]
    fn synthesis_always_preserves_available_subticks() {
        let r0 = row(10, 7);
        let mut r1 = row(11, 7);
        r1.subtick_moves = vec![subtick(0.25, 1)];
        let (rec, stats) = synthesize_player_rec_with_options(
            &[r0, r1],
            &[],
            "de_nuke",
            64.0,
            1,
            SynthesisOptions::default(),
        )
        .unwrap();

        assert_eq!(rec.ticks[0].num_subtick, 1);
        assert_eq!(rec.subticks.len(), 1);
        assert_eq!(rec.subticks[0].when, 0.25);
        assert_eq!(stats.source_subticks, 1);
        assert_eq!(stats.written_subticks, 1);
    }

    #[test]
    fn synthesis_filters_and_orders_projectiles() {
        let rows = [row(10, 7), row(11, 7), row(12, 7), row(13, 7)];
        let projectiles = [
            projectile(12, 42, crate::model::ProjectileKind::Smoke),
            projectile(10, 42, crate::model::ProjectileKind::Flash),
            projectile(11, 99, crate::model::ProjectileKind::He),
            projectile(13, 42, crate::model::ProjectileKind::Molotov),
        ];
        let projectile_refs = projectiles.iter().collect::<Vec<_>>();

        let (borrowed_rec, _) = synthesize_player_rec_with_row_refs(
            &rows.iter().collect::<Vec<_>>(),
            &ParsedSourceStates::default(),
            &projectile_refs,
            "de_nuke",
            64.0,
            1,
            SynthesisOptions::default(),
        )
        .unwrap();

        assert_eq!(borrowed_rec.projectiles.len(), 2);
        assert_eq!(borrowed_rec.projectiles[0].tick_index, 1);
        assert_eq!(
            borrowed_rec.projectiles[0].kind,
            crate::model::ProjectileKind::Smoke
        );
        assert_eq!(borrowed_rec.projectiles[1].tick_index, 2);
        assert_eq!(
            borrowed_rec.projectiles[1].kind,
            crate::model::ProjectileKind::Molotov
        );
    }

    #[test]
    fn projectiles_use_post_ticks_without_wrapping_extreme_source_ticks() {
        for first_tick in [i32::MIN, -2, i32::MAX - 2] {
            let rows = [
                row(first_tick, 7),
                row(first_tick + 1, 7),
                row(first_tick + 2, 7),
            ];
            let projectiles = [
                projectile(first_tick + 2, 42, crate::model::ProjectileKind::Smoke),
                projectile(first_tick, 42, crate::model::ProjectileKind::Flash),
                projectile(first_tick + 1, 99, crate::model::ProjectileKind::He),
                projectile(first_tick + 1, 42, crate::model::ProjectileKind::Molotov),
                projectile(first_tick + 1, 42, crate::model::ProjectileKind::Decoy),
                projectile(
                    if first_tick < 0 { i32::MAX } else { i32::MIN },
                    42,
                    crate::model::ProjectileKind::He,
                ),
            ];
            let (rec, _) = synthesize_player_rec_with_options(
                &rows,
                &projectiles,
                "de_nuke",
                64.0,
                1,
                SynthesisOptions::default(),
            )
            .unwrap();
            assert_eq!(
                rec.projectiles
                    .iter()
                    .map(|p| (p.tick_index, p.kind))
                    .collect::<Vec<_>>(),
                vec![
                    (0, crate::model::ProjectileKind::Molotov),
                    (0, crate::model::ProjectileKind::Decoy),
                    (1, crate::model::ProjectileKind::Smoke),
                ]
            );
        }
    }
}
