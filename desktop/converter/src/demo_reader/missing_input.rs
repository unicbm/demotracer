/*---------------------------------------------------------------------------------------------
 * Copyright (c) 2026 unicbm. All rights reserved.
 * Licensed under the GNU Affero General Public License v3.0 only.
 * See LICENSE in the project root for license information.
 *--------------------------------------------------------------------------------------------*/

//! Recover only actions supported by a complete demo with no original commands.
//! Keep the input diagnostics and recorded snapshots unchanged.
use crate::analysis::browser::row_has_user_command;
use crate::cosmetics::catalog::{
    is_replay_utility, is_weapon_cosmetic_def_index, replay_item_by_event_name,
};
use crate::model::ParsedDemo;
use csgoproto::{CDemoFullPacket, CDemoPacket, ClcMessages, EDemoCommands, SvcMessages};
use parser::first_pass::parser_settings::{FirstPassParser, ParserInputs};
use parser::first_pass::prop_controller::{STEAMID_ID, TICK_ID};
use parser::first_pass::read_bits::{read_varint, Bitreader, DemoParserError};
use parser::parse_demo::{DecodePlan, Parser, ParsingMode};
use parser::second_pass::parser_settings::create_huffman_lookup_table;
use parser::second_pass::variants::VarVec;
use prost::Message;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};

type Key = (u64, i32);

pub(super) fn recover(
    demo: &mut ParsedDemo,
    bytes: &[u8],
    cancelled: Option<&AtomicBool>,
) -> Result<(), DemoParserError> {
    if demo.rows.is_empty()
        || demo.rows.iter().any(|r| {
            row_has_user_command(r)
                || r.buttons | r.buttonstate1 | r.buttonstate2 | r.buttonstate3 != 0
        })
        || !demo.events.iter().any(|e| e.name == "weapon_fire")
        || !confirmed_missing_commands(bytes, cancelled)?
    {
        return Ok(());
    }
    let states = weapon_states(bytes, cancelled)?;
    demo.inferred_buttons = infer(demo, &states);
    Ok(())
}

// Exclude the whole recording even if commands appear only outside the selected
// rounds, belong to a different player, or have no recognized action fields.
fn confirmed_missing_commands(
    bytes: &[u8],
    cancelled: Option<&AtomicBool>,
) -> Result<bool, DemoParserError> {
    use EDemoCommands::*;
    let mut offset = parser::first_pass::parser::HEADER_ENDS_AT_BYTE;
    let mut buffer = Vec::new();
    while offset < bytes.len() {
        if cancelled.is_some_and(|flag| flag.load(Ordering::Relaxed)) {
            return Err(DemoParserError::Cancelled);
        }
        let tag = read_varint(bytes, &mut offset)?;
        let _tick = read_varint(bytes, &mut offset)?;
        let size = read_varint(bytes, &mut offset)? as usize;
        let end = offset
            .checked_add(size)
            .ok_or(DemoParserError::OutOfBytesError)?;
        let payload = bytes
            .get(offset..end)
            .ok_or(DemoParserError::OutOfBytesError)?;
        offset = end;
        let kind = EDemoCommands::try_from((tag & !64) as i32).ok();
        match kind {
            Some(DemStop) => return Ok(true),
            Some(DemUserCmd) => return Ok(false),
            Some(DemPacket | DemSignonPacket | DemFullPacket) => (),
            _ => continue,
        }
        let payload = if tag & 64 != 0 {
            FirstPassParser::resize_if_needed(&mut buffer, snap::raw::decompress_len(payload))?;
            let len = snap::raw::Decoder::new()
                .decompress(payload, &mut buffer)
                .map_err(|e| DemoParserError::DecompressionFailure(e.to_string()))?;
            &buffer[..len]
        } else {
            payload
        };
        let packet = if kind == Some(DemFullPacket) {
            CDemoFullPacket::decode(payload)
                .map_err(|_| DemoParserError::MalformedMessage)?
                .packet
        } else {
            Some(CDemoPacket::decode(payload).map_err(|_| DemoParserError::MalformedMessage)?)
        };
        if let Some(packet) = packet {
            let mut reader = Bitreader::new(packet.data());
            while reader.bits_remaining().unwrap_or_default() > 8 {
                let id = reader.read_u_bit_var()?;
                let len = reader.read_varint()? as usize;
                if id == SvcMessages::SvcUserCmds as u32 || id == ClcMessages::ClcMove as u32 {
                    return Ok(false);
                }
                reader.skip_n_bytes(len)?;
            }
        }
    }
    Ok(false) // An incomplete stream cannot prove the absence of commands.
}

#[derive(Clone, Copy, Default)]
struct WeaponState {
    pin: Option<bool>,
    throw_time: Option<f32>,
    strength: Option<f32>,
    jump_throw: bool,
    reload: Option<bool>,
}

fn weapon_states(
    bytes: &[u8],
    cancelled: Option<&AtomicBool>,
) -> Result<HashMap<Key, WeaponState>, DemoParserError> {
    let names = [
        "m_bPinPulled",
        "m_fThrowTime",
        "m_flThrowStrength",
        "m_bJumpThrow",
        "m_bInReload",
    ];
    let huffman = create_huffman_lookup_table();
    let input = ParserInputs {
        real_name_to_og_name: Default::default(),
        wanted_players: vec![],
        wanted_player_props: names.iter().map(|p| p.to_string()).collect(),
        wanted_other_props: vec![],
        wanted_prop_states: Default::default(),
        wanted_ticks: vec![],
        wanted_events: vec![],
        parse_ents: true,
        parse_projectiles: false,
        collect_projectile_records: false,
        parse_grenades: false,
        only_header: false,
        only_convars: false,
        huffman_lookup_table: &huffman,
        order_by_steamid: false,
        list_props: false,
        fallback_bytes: None,
        cancelled,
    };
    let out = Parser::new_with_decode_plan(
        input,
        ParsingMode::ForceSingleThreaded,
        DecodePlan::PLAYER_ROWS_ONLY,
    )
    .parse_demo(bytes)?;
    let field = |name: &str| {
        let prop = out
            .prop_controller
            .prop_infos
            .iter()
            .find(|p| p.prop_name == name)?;
        out.df.get(&prop.id)?.data.as_ref()
    };
    let bools = |name| match field(name) {
        Some(VarVec::Bool(v)) => Some(v),
        _ => None,
    };
    let floats = |name| match field(name) {
        Some(VarVec::F32(v)) => Some(v),
        _ => None,
    };
    let (pin, time, strength, jump, reload) = (
        bools(names[0]),
        floats(names[1]),
        floats(names[2]),
        bools(names[3]),
        bools(names[4]),
    );
    let Some(VarVec::I32(ticks)) = out.df.get(&TICK_ID).and_then(|c| c.data.as_ref()) else {
        return Err(DemoParserError::MalformedMessage);
    };
    let Some(VarVec::U64(players)) = out.df.get(&STEAMID_ID).and_then(|c| c.data.as_ref()) else {
        return Err(DemoParserError::MalformedMessage);
    };
    if [
        players.len(),
        pin.map_or(ticks.len(), Vec::len),
        time.map_or(ticks.len(), Vec::len),
        strength.map_or(ticks.len(), Vec::len),
        jump.map_or(ticks.len(), Vec::len),
        reload.map_or(ticks.len(), Vec::len),
    ]
    .iter()
    .any(|&len| len != ticks.len())
    {
        return Err(DemoParserError::MalformedMessage);
    }
    let mut rows = HashMap::new();
    for (index, (tick, player)) in ticks.iter().zip(players).enumerate() {
        let (Some(tick), Some(player)) = (tick, player) else {
            continue;
        };
        let p = pin.and_then(|v| v[index]);
        let r = reload.and_then(|v| v[index]);
        if p.is_none() && r.is_none() {
            continue;
        }
        rows.insert(
            (*player, *tick),
            WeaponState {
                pin: p,
                throw_time: time.and_then(|v| v[index]),
                strength: strength.and_then(|v| v[index]),
                jump_throw: jump.is_some_and(|v| v[index] == Some(true)),
                reload: r,
            },
        );
    }
    Ok(rows)
}

const ATTACK: u64 = 1;
const JUMP: u64 = 1 << 1;
const ATTACK2: u64 = 1 << 11;
const RELOAD: u64 = 1 << 13;

fn infer(demo: &ParsedDemo, states: &HashMap<Key, WeaponState>) -> HashMap<Key, u64> {
    let mut held = HashMap::new();
    let mut rows = HashMap::with_capacity(demo.rows.len());
    for row in demo.rows.iter().filter(|r| r.steam_id != 0) {
        // A restored round can reuse source ticks. Never mix separate attempts.
        if rows.insert((row.steam_id, row.tick), row).is_some() {
            return HashMap::new();
        }
    }
    let mut releases = HashSet::new();
    for e in demo.events.iter().filter(|e| e.name == "weapon_fire") {
        let (Some(id), Some(name)) = (e.user_steam_id, e.item_name.as_deref()) else {
            continue;
        };
        let Some(pre) = rows
            .get(&(id, e.tick.saturating_sub(1)))
            .filter(|r| r.is_alive)
        else {
            continue;
        };
        if replay_item_by_event_name(name) != Some(pre.item_def_idx) {
            continue;
        }
        if is_weapon_cosmetic_def_index(pre.item_def_idx) {
            held.insert((id, e.tick), ATTACK);
        } else if is_replay_utility(pre.item_def_idx) {
            releases.insert((id, e.tick, pre.item_def_idx));
        }
    }
    // A real reload start is needed to fire later magazines without altering live ammo.
    for (&(id, tick), state) in states {
        if tick == i32::MIN
            || state.reload != Some(true)
            || !states
                .get(&(id, tick - 1))
                .is_some_and(|s| s.reload == Some(false))
        {
            continue;
        }
        let (Some(pre), Some(post)) = (rows.get(&(id, tick - 1)), rows.get(&(id, tick))) else {
            continue;
        };
        if pre.is_alive
            && post.is_alive
            && pre.item_def_idx == post.item_def_idx
            && is_weapon_cosmetic_def_index(post.item_def_idx)
        {
            *held.entry((id, tick)).or_default() |= RELOAD;
        }
    }
    for projectile in &demo.projectiles {
        let id = projectile.steam_id;
        let birth = projectile.tick;
        let def = projectile.weapon_def_index;
        if birth == i32::MIN {
            continue;
        }
        let Some(last) = rows.get(&(id, birth - 1)) else {
            continue;
        };
        let same_grenade = |t| {
            rows.get(&(id, t))
                .is_some_and(|r| r.is_alive && r.round == last.round && r.item_def_idx == def)
        };
        // The confirmed throw timer stays positive from release up to entity birth.
        // Walk this weapon's contiguous samples instead of assuming a fixed throw delay.
        let mut release = birth;
        while release > i32::MIN
            && same_grenade(release - 1)
            && states
                .get(&(id, release - 1))
                .is_some_and(|s| s.throw_time.is_some_and(|v| v > 0.0))
        {
            release -= 1;
        }
        if release == i32::MIN || release == birth || !releases.remove(&(id, release, def)) {
            continue;
        }
        let Some(last_pin) = states
            .get(&(id, release - 1))
            .filter(|s| s.pin == Some(true))
        else {
            continue;
        };
        if !states
            .get(&(id, release))
            .is_some_and(|s| s.pin == Some(false))
        {
            continue;
        }
        let Some(strength) = last_pin.strength.filter(|v| (0.0..=1.0).contains(v)) else {
            continue;
        };
        // The three native grips target 0, 0.5 and 1. Use the nearest grip at release.
        let grip = if strength < 0.25 {
            ATTACK2
        } else if strength > 0.75 {
            ATTACK
        } else {
            ATTACK | ATTACK2
        };
        let mut pull = release - 1;
        while pull > i32::MIN
            && same_grenade(pull - 1)
            && states
                .get(&(id, pull - 1))
                .is_some_and(|s| s.pin == Some(true))
        {
            pull -= 1;
        }
        for t in pull..release {
            *held.entry((id, t)).or_default() |= grip;
        }
        if (release..=birth).any(|t| states.get(&(id, t)).is_some_and(|s| s.jump_throw)) {
            // Only replay a jump with a recorded, upward ground-to-air transition.
            if let Some(t) = (pull..=birth).rev().find(|&t| {
                let (Some(a), Some(b)) = (rows.get(&(id, t.saturating_sub(1))), rows.get(&(id, t)))
                else {
                    return false;
                };
                a.entity_flags & 1 != 0 && b.entity_flags & 1 == 0 && b.origin[2] > a.origin[2]
            }) {
                *held.entry((id, t)).or_default() |= JUMP;
            }
        }
    }
    held
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{ParsedGameEvent, ParsedPlayerTick, ParsedProjectile};

    #[test]
    fn incomplete_stream_or_any_command_disables_recovery() {
        let mut bytes = vec![0; parser::first_pass::parser::HEADER_ENDS_AT_BYTE];
        assert!(!confirmed_missing_commands(&bytes, None).unwrap());
        bytes.extend([EDemoCommands::DemStop as u8, 0, 0]);
        assert!(confirmed_missing_commands(&bytes, None).unwrap());
        bytes.splice(16..16, [EDemoCommands::DemUserCmd as u8, 0, 0]);
        assert!(!confirmed_missing_commands(&bytes, None).unwrap());
    }

    #[test]
    fn recorded_zero_on_another_player_skips_the_entire_recovery_pass() {
        let mut demo = ParsedDemo {
            rows: vec![
                row(100),
                ParsedPlayerTick {
                    steam_id: 2,
                    usercmd_forward_move: Some(0.0),
                    ..row(1000)
                },
            ],
            events: vec![event()],
            ..Default::default()
        };
        // An invalid frame would fail if the source scan ran.
        recover(&mut demo, &[255; 17], None).unwrap();
        assert!(demo.inferred_buttons.is_empty());
    }

    fn row(tick: i32) -> ParsedPlayerTick {
        ParsedPlayerTick {
            tick,
            steam_id: 1,
            is_alive: true,
            item_def_idx: 45,
            usercmd_attack1_start_history_index: -1,
            usercmd_attack2_start_history_index: -1,
            ..Default::default()
        }
    }

    fn event() -> ParsedGameEvent {
        ParsedGameEvent {
            name: "weapon_fire".into(),
            tick: 101,
            user_steam_id: Some(1),
            item_name: Some("smokegrenade".into()),
            ..Default::default()
        }
    }

    #[test]
    fn utility_requires_matching_event_state_transition_and_projectile() {
        let mut demo = ParsedDemo {
            rows: vec![row(100), row(101), row(102)],
            events: vec![event()],
            projectiles: vec![ParsedProjectile {
                steam_id: 1,
                tick: 102,
                weapon_def_index: 45,
                ..Default::default()
            }],
            ..Default::default()
        };
        let states = HashMap::from([
            (
                (1, 100),
                WeaponState {
                    pin: Some(true),
                    strength: Some(1.0),
                    ..Default::default()
                },
            ),
            (
                (1, 101),
                WeaponState {
                    pin: Some(false),
                    throw_time: Some(1.0),
                    ..Default::default()
                },
            ),
        ]);
        assert_eq!(infer(&demo, &states), HashMap::from([((1, 100), ATTACK)]));
        demo.projectiles.clear();
        assert!(infer(&demo, &states).is_empty());
    }
}
