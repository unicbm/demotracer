/*---------------------------------------------------------------------------------------------
 * Copyright (c) 2026 unicbm. All rights reserved.
 * Licensed under the GNU Affero General Public License v3.0 only.
 * See LICENSE in the project root for license information.
 *--------------------------------------------------------------------------------------------*/

#[cfg(test)]
use crate::analysis::quality::{analyze_demo, AnalysisOptions};
use crate::archive::{ArchiveWriter, ARCHIVE_FILE_NAME, ARCHIVE_VERSION};
#[cfg(test)]
use crate::cosmetics::catalog::weapon_cosmetic_rarity;
use crate::cosmetics::catalog::{is_known_weapon_def_index, normalize_weapon_def_index};
#[cfg(test)]
use crate::cosmetics::playback::{agent_model_path_from_name, round_inventory_weapon_cosmetics};
use crate::cosmetics::playback::{
    replay_cosmetics_at, stable_music_kit_id, stable_scoreboard_flair,
};
use crate::cosmetics::{glove_econ_seed_index, knife_econ_paint_index};
#[cfg(test)]
use crate::cosmetics::{
    inventory_item_cosmetic_evidence, KEYCHAIN_SLOT_0_ID_ATTR, KEYCHAIN_SLOT_0_OFFSET_X_ATTR,
    KEYCHAIN_SLOT_0_OFFSET_Y_ATTR, KEYCHAIN_SLOT_0_OFFSET_Z_ATTR, KEYCHAIN_SLOT_0_SEED_ATTR,
    KEYCHAIN_SLOT_0_STICKER_ATTR, STEAM_ID64_BASE,
};
use crate::model::{
    public_demo_path, ConversionManifest, ConvertedFile, ConvertedRound, DemoAnalysis,
    EconomyClass, HighFidelityMetadata, ManifestAvatarOverride, ParsedAvatarOverride, ParsedDemo,
    ParsedPlayerTick, ParsedProjectile, ReplayChatMessage, ReplayHifiEvent, ReplayHifiEventKind,
    ReplayInventoryItemCount, ReplayInventorySnapshot, ReplayPlayerScoreboard,
    ReplayRoundScoreboard, ReplayView, ReplayViewmodel, RoundSummary, Side, TeamEconomy,
    DEMOTRACER_ABI,
};
use crate::rec_writer::write_rec;
use crate::replay::context::{
    first_weapon_def_index_from_play_start, preload_weapon_def_indices_from_refs_from_play_start,
    replay_loadout,
};
use crate::replay::synthesis::{
    synthesize_player_rec_with_row_refs, SynthesisOptions, SynthesisStats,
};
use crate::{io_error, Result};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

// A generous internal ceiling lets export retain the complete freeze phase
// observed in the demo. The actual pre-roll begins at the contiguous freeze
// suffix connected to the live start, so this is a safety cap rather than a
// fixed amount of padding.
pub const MAX_FREEZE_PREROLL_SECONDS: f32 = 120.0;

#[derive(Clone, Debug)]
pub struct ConvertOptions {
    pub demo_id: String,
    pub side: Side,
    pub selected_rounds: Option<BTreeSet<u32>>,
    pub include_suspicious: bool,
    pub cut_before_bomb_plant: bool,
    pub export_cosmetics: bool,
    pub export_stickers: bool,
    pub export_charms: bool,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct ConversionReport {
    pub root: PathBuf,
    pub manifest_path: PathBuf,
    pub files_written: usize,
    pub manifest: ConversionManifest,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ConversionArtifactKind {
    Dtr,
    Avatar,
    Manifest,
    Log,
}

enum PlayerExportOutcome {
    Skipped {
        steam_id: u64,
        rows: usize,
    },
    Written {
        file: ConvertedFile,
        stats: SynthesisStats,
    },
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum ConversionProgress {
    AnalysisStarted,
    AnalysisFinished {
        rounds: usize,
        selected_rounds: usize,
        estimated_files: usize,
    },
    RoundSkipped {
        round: u32,
        reason: String,
    },
    RoundStarted {
        round: u32,
        estimated_players: usize,
    },
    PlayerSkipped {
        round: u32,
        steam_id: u64,
        reason: String,
    },
    PlayerWritten {
        round: u32,
        steam_id: u64,
        player_name: String,
        side: String,
        path: String,
        ticks: usize,
        subticks: usize,
    },
    RoundFinished {
        round: u32,
        files: usize,
    },
    ArtifactsWritingStarted {
        root: String,
        artifacts: usize,
    },
    ArtifactWritten {
        path: String,
        kind: ConversionArtifactKind,
    },
    Finished {
        root: String,
        manifest_path: String,
        files_written: usize,
    },
}

/// Writes the caller's validated analysis into its staging directory.
pub fn export_demo<F>(
    parsed: &ParsedDemo,
    analysis: &DemoAnalysis,
    options: &ConvertOptions,
    root: &Path,
    mut progress: F,
) -> Result<ConversionReport>
where
    F: FnMut(ConversionProgress),
{
    let mut manifest = ConversionManifest {
        demo_path: public_demo_path(&parsed.path),
        demo_id: options.demo_id.clone(),
        demo_sha256: parsed.demo_sha256.clone(),
        map: parsed.map.clone(),
        tick_rate: parsed.tick_rate,
        abi: DEMOTRACER_ABI,
        format_version: ARCHIVE_VERSION,
        avatar_overrides: Vec::new(),
        rounds: Vec::new(),
        files: Vec::new(),
    };
    fs::create_dir_all(root).map_err(|e| io_error(root, e))?;
    let container = std::sync::Mutex::new(ArchiveWriter::create(&root.join(ARCHIVE_FILE_NAME))?);
    let mut log = Vec::new();
    let mut subtick_stats = SynthesisStats::default();
    let rows_by_round = rows_by_round(parsed);
    let projectiles_by_steam_id = projectiles_by_steam_id(&parsed.projectiles);
    let (selected_rounds, estimated_files) =
        selected_round_summary(parsed, &rows_by_round, &analysis.rounds, options);
    progress(ConversionProgress::AnalysisFinished {
        rounds: analysis.rounds.len(),
        selected_rounds,
        estimated_files,
    });
    log.push(format!(
        "demo={} id={} sha256={} map={} tick_rate={:.3}",
        public_demo_path(&parsed.path),
        options.demo_id,
        parsed.demo_sha256,
        parsed.map,
        parsed.tick_rate
    ));
    let econ_glove_seeds = if options.export_cosmetics {
        glove_econ_seed_index(parsed)
    } else {
        BTreeMap::new()
    };
    let econ_knife_paints = if options.export_cosmetics {
        knife_econ_paint_index(parsed)
    } else {
        BTreeMap::new()
    };

    for round in &analysis.rounds {
        if let Some(reason) = round_skip_reason(round, options) {
            log.push(format!("skip round {}: {reason}", round.round));
            progress(ConversionProgress::RoundSkipped {
                round: round.round,
                reason,
            });
            continue;
        }

        let (end_tick, cut_reason) = if options.cut_before_bomb_plant {
            cut_before_bomb_plant(parsed, round.start_tick, round.end_tick)
        } else {
            (round.end_tick, None)
        };
        let bomb_planted_tick =
            bomb_planted_tick_for_round(parsed, round.start_tick, round.end_tick);
        let bomb_planted_seconds_after_live = bomb_planted_tick
            .map(|tick| ticks_to_seconds(tick - round.start_tick, parsed.tick_rate));
        if end_tick <= round.start_tick {
            let reason = format!("cut window empty after {cut_reason:?}");
            log.push(format!("skip round {}: {reason}", round.round));
            progress(ConversionProgress::RoundSkipped {
                round: round.round,
                reason,
            });
            continue;
        }
        let round_rows: &[&ParsedPlayerTick] = rows_by_round
            .get(&round.round)
            .map(Vec::as_slice)
            .unwrap_or(&[]);
        let recording_start_tick =
            recording_start_tick_for_round(round_rows, parsed.tick_rate, round.start_tick);
        let freeze_preroll_ticks = round.start_tick.saturating_sub(recording_start_tick);
        let pistol_round = is_pistol_round(round.notice.map_or(round.round, |n| n.match_round - 1));
        let t_economy = team_economy(round_rows, round.start_tick, end_tick, 2, pistol_round);
        let ct_economy = team_economy(round_rows, round.start_tick, end_tick, 3, pistol_round);
        let round_scoreboard = replay_round_scoreboard(round_rows, round.start_tick);
        let round_chat_messages =
            replay_chat_messages(parsed, recording_start_tick, end_tick, round_rows);
        let first_file_index = manifest.files.len();

        let players = recording_rows(
            round_rows,
            recording_start_tick,
            round.start_tick,
            end_tick,
            options.side,
        );
        progress(ConversionProgress::RoundStarted {
            round: round.round,
            estimated_players: players.len(),
        });
        let cosmetic_players = cosmetic_rows_by_player(round_rows, end_tick, options.side);

        let player_exports = players
            .into_iter()
            .collect::<Vec<_>>()
            .into_par_iter()
            .map(|(steam_id, player_rows)| {
                if player_rows.len() < 2 {
                    return Ok(PlayerExportOutcome::Skipped {
                        steam_id,
                        rows: player_rows.len(),
                    });
                }
                let play_start_tick_index = play_start_tick_index(&player_rows, round.start_tick);
                let player_projectiles = projectiles_by_steam_id
                    .get(&steam_id)
                    .map(Vec::as_slice)
                    .unwrap_or(&[]);
                let cosmetic_player_rows = cosmetic_players
                    .get(&steam_id)
                    .map(Vec::as_slice)
                    .unwrap_or(player_rows.as_slice());
                let (mut rec, stats) = synthesize_player_rec_with_row_refs(
                    &player_rows,
                    &parsed.source_states,
                    player_projectiles,
                    &parsed.map,
                    parsed.tick_rate,
                    round.round,
                    SynthesisOptions {
                        play_start_tick_index,
                    },
                )?;
                if !parsed.inferred_buttons.is_empty() {
                    for (cmd, pair) in rec.command_frames.iter_mut().zip(player_rows.windows(2)) {
                        let held = |tick| {
                            parsed
                                .inferred_buttons
                                .get(&(steam_id, tick))
                                .copied()
                                .unwrap_or(0)
                        };
                        let before = held(pair[0].tick);
                        let after = held(pair[1].tick);
                        if before | after != 0 {
                            cmd.fields |= crate::model::COMMAND_FIELD_BUTTONS;
                            cmd.buttons = after;
                            cmd.buttons1 = before ^ after;
                        }
                    }
                }
                rec.high_fidelity = build_player_high_fidelity_metadata(
                    parsed,
                    recording_start_tick,
                    round.start_tick,
                    end_tick,
                    &player_rows,
                    round_rows,
                );
                let team_dir = Side::team_dir(player_rows[0].team_num);
                let player_name = if player_rows[0].name.is_empty() {
                    steam_id.to_string()
                } else {
                    player_rows[0].name.to_string()
                };
                let rel_path = Path::new(&format!("round{:02}", round.round))
                    .join(team_dir)
                    .join(format!("{}_{}.dtr", steam_id, slugify(&player_name)));
                let path = rel_path.to_string_lossy().replace('\\', "/");
                let mut bytes = Vec::new();
                write_rec(&mut bytes, &rec)?;
                container
                    .lock()
                    .expect("container writer poisoned")
                    .add(&path, &bytes)?;
                let ticks = rec.ticks.len();
                let subticks = rec.subticks.len();
                let play_start_row = player_rows
                    .get(rec.header.play_start_tick_index as usize)
                    .copied()
                    .unwrap_or(player_rows[0]);
                let file = ConvertedFile {
                    path: path.clone(),
                    round: round.round,
                    side: team_dir.to_string(),
                    steam_id,
                    player_name,
                    clan: crate::model::ReplayClan::from_row(play_start_row),
                    ticks,
                    subticks,
                    play_start_tick_index: rec.header.play_start_tick_index,
                    first_weapon_def_index: first_weapon_def_index_from_play_start(
                        &rec,
                        rec.header.play_start_tick_index,
                    ),
                    preload_weapon_def_indices:
                        preload_weapon_def_indices_from_refs_from_play_start(
                            &player_rows,
                            &rec,
                            rec.header.play_start_tick_index,
                        ),
                    hifi_event_count: rec.high_fidelity.events.len(),
                    inventory_snapshot_count: rec.high_fidelity.inventory_snapshots.len(),
                    loadout: replay_loadout(play_start_row),
                    music_kit_id: stable_music_kit_id(&player_rows),
                    scoreboard_flair: stable_scoreboard_flair(&player_rows),
                    cosmetics: if options.export_cosmetics {
                        replay_cosmetics_at(
                            &player_rows,
                            cosmetic_player_rows,
                            rec.header.play_start_tick_index,
                            econ_glove_seeds.get(&steam_id),
                            econ_knife_paints.get(&steam_id),
                            options.export_stickers,
                            options.export_charms,
                        )
                    } else {
                        None
                    },
                    view: replay_view(&player_rows),
                    scoreboard: replay_player_scoreboard(cosmetic_player_rows),
                };
                Ok(PlayerExportOutcome::Written { file, stats })
            })
            .collect::<Vec<Result<PlayerExportOutcome>>>();

        for player_export in player_exports {
            match player_export? {
                PlayerExportOutcome::Skipped { steam_id, rows } => {
                    let reason = format!("{rows} rows");
                    log.push(format!(
                        "skip round {} player {steam_id}: {reason}",
                        round.round
                    ));
                    progress(ConversionProgress::PlayerSkipped {
                        round: round.round,
                        steam_id,
                        reason,
                    });
                }
                PlayerExportOutcome::Written { file, stats } => {
                    subtick_stats.add_assign(&stats);
                    progress(ConversionProgress::PlayerWritten {
                        round: file.round,
                        steam_id: file.steam_id,
                        player_name: file.player_name.clone(),
                        side: file.side.clone(),
                        path: file.path.clone(),
                        ticks: file.ticks,
                        subticks: file.subticks,
                    });
                    manifest.files.push(file);
                }
            }
        }

        let files = manifest.files.len() - first_file_index;
        if files > 0 {
            let duration_seconds = if parsed.tick_rate > 0.0 {
                ((end_tick - round.start_tick).max(0) as f32) / parsed.tick_rate
            } else {
                0.0
            };
            manifest.rounds.push(ConvertedRound {
                notice: round.notice,
                round: round.round,
                recording_start_tick,
                start_tick: round.start_tick,
                end_tick,
                original_end_tick: round.end_tick,
                bomb_planted_tick,
                bomb_planted_seconds_after_live,
                freeze_preroll_ticks,
                duration_seconds,
                pistol_round,
                cut_reason,
                t_economy,
                ct_economy,
                scoreboard: round_scoreboard,
                chat_messages: round_chat_messages,
                files,
            });
        }
        progress(ConversionProgress::RoundFinished {
            round: round.round,
            files,
        });
    }

    let mut avatar_paths = parsed
        .avatar_overrides
        .iter()
        .map(avatar_override_path)
        .collect::<BTreeSet<_>>();
    let avatar_count = avatar_paths.len();
    progress(ConversionProgress::ArtifactsWritingStarted {
        root: root.display().to_string(),
        artifacts: avatar_count + 2,
    });
    let mut container = container.into_inner().expect("container writer poisoned");
    for avatar in &parsed.avatar_overrides {
        let path = avatar_override_path(avatar);
        manifest.avatar_overrides.push(ManifestAvatarOverride {
            steam_id: avatar.steam_id,
            format: avatar.format,
            sha256: avatar.sha256.clone(),
            path: path.clone(),
            source: avatar.source.clone(),
            bytes: avatar.bytes.len(),
        });
        if avatar_paths.remove(&path) {
            container.add(&path, &avatar.bytes)?;
            progress(ConversionProgress::ArtifactWritten {
                path,
                kind: ConversionArtifactKind::Avatar,
            });
        }
    }
    if !parsed.avatar_overrides.is_empty() {
        log.push(format!(
            "avatar_overrides={} avatar_assets={}",
            manifest.avatar_overrides.len(),
            avatar_count
        ));
    }
    if !parsed.inferred_buttons.is_empty() {
        log.push("Missing user commands: replay buttons approximated from demo events and entity states.".into());
    }
    log.push(format!("files_written={}", manifest.files.len()));
    log.push(format!(
        "subticks source={} written={} ticks_with_source={} ticks_with_written={} dropped_invalid={} dropped_overflow={} truncated_buttons={}",
        subtick_stats.source_subticks,
        subtick_stats.written_subticks,
        subtick_stats.ticks_with_source_subticks,
        subtick_stats.ticks_with_written_subticks,
        subtick_stats.dropped_invalid_subticks,
        subtick_stats.dropped_overflow_subticks,
        subtick_stats.truncated_button_subticks
    ));
    for (path, bytes, kind) in [
        (
            "manifest.json",
            serde_json::to_vec_pretty(&manifest)?,
            ConversionArtifactKind::Manifest,
        ),
        (
            "conversion.log",
            log.join("\n").into_bytes(),
            ConversionArtifactKind::Log,
        ),
    ] {
        container.add(path, &bytes)?;
        progress(ConversionProgress::ArtifactWritten {
            path: path.to_string(),
            kind,
        });
    }
    container.add(
        "library.json",
        &crate::archive::library_manifest(&manifest)?,
    )?;
    container.finish()?;
    let report = ConversionReport {
        root: root.to_path_buf(),
        manifest_path: root.join(ARCHIVE_FILE_NAME),
        files_written: manifest.files.len(),
        manifest,
    };
    progress(ConversionProgress::Finished {
        root: report.root.display().to_string(),
        manifest_path: report.manifest_path.display().to_string(),
        files_written: report.files_written,
    });
    Ok(report)
}

fn avatar_override_path(avatar: &ParsedAvatarOverride) -> String {
    format!("avatars/{}.{}", avatar.sha256, avatar.format.extension())
}

fn selected_round_summary(
    parsed: &ParsedDemo,
    rows_by_round: &BTreeMap<u32, Vec<&ParsedPlayerTick>>,
    rounds: &[RoundSummary],
    options: &ConvertOptions,
) -> (usize, usize) {
    let mut selected_rounds = 0_usize;
    let mut estimated_files = 0_usize;
    for round in rounds {
        if round_skip_reason(round, options).is_some() {
            continue;
        }
        selected_rounds += 1;
        estimated_files += estimate_round_files(parsed, rows_by_round, round, options);
    }
    (selected_rounds, estimated_files)
}

fn estimate_round_files(
    parsed: &ParsedDemo,
    rows_by_round: &BTreeMap<u32, Vec<&ParsedPlayerTick>>,
    round: &RoundSummary,
    options: &ConvertOptions,
) -> usize {
    let (end_tick, _) = if options.cut_before_bomb_plant {
        cut_before_bomb_plant(parsed, round.start_tick, round.end_tick)
    } else {
        (round.end_tick, None)
    };
    if end_tick <= round.start_tick {
        return 0;
    }
    let round_rows: &[&ParsedPlayerTick] = rows_by_round
        .get(&round.round)
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    let recording_start_tick =
        recording_start_tick_for_round(round_rows, parsed.tick_rate, round.start_tick);
    recording_rows(
        round_rows,
        recording_start_tick,
        round.start_tick,
        end_tick,
        options.side,
    )
    .values()
    .filter(|rows| rows.len() >= 2)
    .count()
}

fn recording_rows<'a>(
    round_rows: &[&'a ParsedPlayerTick],
    recording_start: i32,
    live_start: i32,
    end: i32,
    side: Side,
) -> BTreeMap<u64, Vec<&'a ParsedPlayerTick>> {
    let mut players = BTreeMap::<u64, Vec<&ParsedPlayerTick>>::new();
    for &row in round_rows {
        if row.steam_id != 0
            && (recording_start..=end).contains(&row.tick)
            && (row.tick >= live_start || row.is_freeze_period)
            && row.is_alive
            && side.matches_team(row.team_num)
        {
            players.entry(row.steam_id).or_default().push(row);
        }
    }
    for rows in players.values_mut() {
        rows.sort_by_key(|row| row.tick);
        rows.dedup_by_key(|row| row.tick);
    }
    // A death snapshot supplies the command that followed the last live state.
    for &row in round_rows {
        if row.is_alive
            || !row.velocity[2].is_finite()
            || row.entity_flags == u32::MAX
            || row.move_type == 255
            || row.tick < live_start
            || row.tick > end
        {
            continue;
        }
        if let Some(rows) = players.get_mut(&row.steam_id) {
            if rows
                .last()
                .is_some_and(|last| last.is_alive && last.tick.checked_add(1) == Some(row.tick))
            {
                rows.push(row);
            }
        }
    }
    players
}

fn round_skip_reason(round: &RoundSummary, options: &ConvertOptions) -> Option<String> {
    let selected = match &options.selected_rounds {
        Some(rounds) => rounds.contains(&round.round),
        None => round.selected_by_default() || options.include_suspicious,
    };
    if !selected {
        return Some("not selected".to_string());
    }
    if round.requires_suspicious_opt_in() && !options.include_suspicious {
        return Some(format!("suspicious ({})", round.problems.join("; ")));
    }
    None
}

fn cut_before_bomb_plant(
    parsed: &ParsedDemo,
    start_tick: i32,
    end_tick: i32,
) -> (i32, Option<String>) {
    let first_plant_tick = parsed
        .bomb_beginplant_ticks
        .iter()
        .chain(parsed.bomb_planted_ticks.iter())
        .copied()
        .filter(|tick| *tick > start_tick && *tick <= end_tick)
        .min();
    match first_plant_tick {
        Some(tick) => (
            tick.saturating_sub(1),
            Some(format!("before_bomb_plant_tick_{tick}")),
        ),
        None => (end_tick, None),
    }
}

fn bomb_planted_tick_for_round(parsed: &ParsedDemo, start_tick: i32, end_tick: i32) -> Option<i32> {
    parsed
        .bomb_planted_ticks
        .iter()
        .copied()
        .filter(|tick| *tick >= start_tick && *tick <= end_tick)
        .min()
}

fn build_player_high_fidelity_metadata(
    parsed: &ParsedDemo,
    start_tick: i32,
    live_start_tick: i32,
    end_tick: i32,
    player_rows: &[&ParsedPlayerTick],
    round_rows: &[&ParsedPlayerTick],
) -> HighFidelityMetadata {
    let steam_id = player_rows
        .first()
        .map(|row| row.steam_id)
        .unwrap_or_default();
    if steam_id == 0 {
        return HighFidelityMetadata::default();
    }
    let mut events = Vec::new();
    if infer_initial_c4_owner(parsed, start_tick, live_start_tick, end_tick, round_rows)
        == Some(steam_id)
    {
        events.push(ReplayHifiEvent {
            tick_index: 0,
            tick: start_tick,
            kind: ReplayHifiEventKind::BombInitialOwner,
            actor_steam_id: Some(steam_id),
        });
    }
    // The last row closes the preceding frame. Only a live, recorded input
    // frame can issue a ping; never move a missing event to a nearby tick.
    let frames = &player_rows[..player_rows.len() - 1];
    let mut ping_tick_indices = Vec::new();
    for event in &parsed.events {
        if event.name == "player_ping" && event.user_steam_id == Some(steam_id) {
            if let Ok(index) = frames.binary_search_by_key(&event.tick, |row| row.tick) {
                if frames[index].is_alive {
                    ping_tick_indices.push(index as u32);
                }
            }
        }
        if event.name != "bomb_planted"
            || event.tick < start_tick
            || event.tick > end_tick
            || event.user_steam_id.or(event.attacker_steam_id) != Some(steam_id)
        {
            continue;
        }
        if let Some(tick_index) = tick_index_for_event(player_rows, event.tick) {
            events.push(ReplayHifiEvent {
                tick_index,
                tick: event.tick,
                kind: ReplayHifiEventKind::BombPlanted,
                actor_steam_id: Some(steam_id),
            });
        }
    }
    ping_tick_indices.sort_unstable();
    ping_tick_indices.dedup();
    HighFidelityMetadata {
        ping_tick_indices,
        schema_version: crate::model::HIGH_FIDELITY_SCHEMA_VERSION,
        round_start_balance: player_rows
            .iter()
            .copied()
            .find(|row| row.tick >= live_start_tick)
            .and_then(|row| row.account_balance),
        events,
        inventory_snapshots: inventory_snapshots_for_player(player_rows),
    }
}

fn infer_initial_c4_owner(
    parsed: &ParsedDemo,
    start_tick: i32,
    live_start_tick: i32,
    end_tick: i32,
    round_rows: &[&ParsedPlayerTick],
) -> Option<u64> {
    let inventory_owner = round_rows
        .iter()
        .filter(|row| {
            row.tick >= start_tick
                && row.tick <= end_tick
                && row.team_num == 2
                && row.steam_id != 0
                && row.is_alive
        })
        .filter(|row| inventory_counts(row).get(&49).copied().unwrap_or(0) > 0)
        .min_by_key(|row| (row.tick, row.steam_id))
        .map(|row| row.steam_id);
    if inventory_owner.is_some() {
        return inventory_owner;
    }

    parsed
        .events
        .iter()
        .filter(|event| event.tick >= live_start_tick && event.tick <= end_tick)
        .filter(|event| {
            matches!(
                event.name.as_str(),
                "bomb_dropped" | "bomb_pickup" | "bomb_beginplant" | "bomb_planted"
            )
        })
        .min_by_key(|event| event.tick)
        .and_then(|event| event.user_steam_id.or(event.attacker_steam_id))
}

fn inventory_snapshots_for_player(
    player_rows: &[&ParsedPlayerTick],
) -> Vec<ReplayInventorySnapshot> {
    let mut snapshots = Vec::new();
    let mut previous_counts = BTreeMap::new();
    let mut previous_gear = None;
    // The final row is only the movement post-state; it has no executable tick.
    for (row_index, row) in player_rows
        .iter()
        .take(player_rows.len().saturating_sub(1))
        .enumerate()
    {
        let counts = inventory_counts(row);
        let gear = (row.armor_value, row.has_helmet, row.has_defuser);
        if previous_counts == counts && previous_gear == Some(gear) && row_index != 0 {
            continue;
        }
        let (armor, helmet, defuser) = previous_gear.unwrap_or((0, false, false));
        snapshots.push(ReplayInventorySnapshot {
            tick_index: row_index as u32,
            tick: row.tick,
            steam_id: row.steam_id,
            weapon_def_counts: counts
                .iter()
                .map(|(&weapon_def_index, &count)| ReplayInventoryItemCount {
                    weapon_def_index,
                    count,
                    acquired: count > previous_counts.get(&weapon_def_index).copied().unwrap_or(0),
                })
                .collect(),
            armor_value: row.armor_value,
            has_helmet: row.has_helmet,
            has_defuser: row.has_defuser,
            gear_acquired: u8::from(row.armor_value > armor)
                | (u8::from(row.has_helmet && !helmet) << 1)
                | (u8::from(row.has_defuser && !defuser) << 2),
        });
        previous_counts = counts;
        previous_gear = Some(gear);
    }
    snapshots
}

fn cosmetic_rows_by_player<'a>(
    round_rows: &[&'a ParsedPlayerTick],
    end_tick: i32,
    side: Side,
) -> BTreeMap<u64, Vec<&'a ParsedPlayerTick>> {
    let mut by_player: BTreeMap<u64, Vec<&ParsedPlayerTick>> = BTreeMap::new();
    for &row in round_rows {
        if row.tick > end_tick
            || !row.is_alive
            || row.steam_id == 0
            || !side.matches_team(row.team_num)
        {
            continue;
        }
        by_player.entry(row.steam_id).or_default().push(row);
    }
    for rows in by_player.values_mut() {
        rows.sort_by_key(|row| row.tick);
        rows.dedup_by_key(|row| row.tick);
    }
    by_player
}

fn inventory_counts(row: &ParsedPlayerTick) -> BTreeMap<i32, u32> {
    let mut counts = BTreeMap::new();
    for raw_def in &row.inventory_as_ids {
        let def = normalize_weapon_def_index(*raw_def);
        if !is_known_weapon_def_index(def) {
            continue;
        }
        *counts.entry(def).or_insert(0) += 1;
    }
    counts
}

fn tick_index_for_event(player_rows: &[&ParsedPlayerTick], tick: i32) -> Option<u32> {
    if player_rows.len() < 2 {
        return None;
    }
    let max_index = player_rows.len().saturating_sub(2);
    let index = player_rows
        .iter()
        .take(player_rows.len().saturating_sub(1))
        .position(|row| row.tick >= tick)
        .unwrap_or(max_index)
        .min(max_index);
    Some(index as u32)
}

fn ticks_to_seconds(ticks: i32, tick_rate: f32) -> f32 {
    if tick_rate > 0.0 {
        ticks as f32 / tick_rate
    } else {
        0.0
    }
}

fn rows_by_round(parsed: &ParsedDemo) -> BTreeMap<u32, Vec<&ParsedPlayerTick>> {
    let mut by_round: BTreeMap<u32, Vec<&ParsedPlayerTick>> = BTreeMap::new();
    let history = crate::analysis::attempts::RoundHistory::read(parsed);
    let terminals = crate::analysis::quality::terminal_rounds(parsed);
    for row in &parsed.rows {
        let Some(id) =
            history.export_round(row.tick, *terminals.get(&row.tick).unwrap_or(&row.round))
        else {
            continue;
        };
        by_round.entry(id).or_default().push(row);
    }
    by_round
}

fn projectiles_by_steam_id(
    projectiles: &[ParsedProjectile],
) -> BTreeMap<u64, Vec<&ParsedProjectile>> {
    let mut by_steam_id: BTreeMap<u64, Vec<&ParsedProjectile>> = BTreeMap::new();
    for projectile in projectiles {
        by_steam_id
            .entry(projectile.steam_id)
            .or_default()
            .push(projectile);
    }
    by_steam_id
}

fn recording_start_tick_for_round(
    round_rows: &[&ParsedPlayerTick],
    tick_rate: f32,
    live_start_tick: i32,
) -> i32 {
    let cap_ticks = seconds_to_ticks(MAX_FREEZE_PREROLL_SECONDS, tick_rate);
    if cap_ticks <= 0 {
        return live_start_tick;
    }
    let floor_tick = live_start_tick.saturating_sub(cap_ticks);
    let mut ticks_by_player = BTreeMap::<u64, BTreeMap<i32, u8>>::new();
    for row in round_rows.iter().copied().filter(|row| {
        row.tick >= floor_tick
            && row.tick <= live_start_tick
            && (row.tick == live_start_tick || row.is_freeze_period)
            && row.is_alive
            && row.steam_id != 0
            && matches!(row.team_num, 2 | 3)
    }) {
        ticks_by_player
            .entry(row.steam_id)
            .or_default()
            .insert(row.tick, row.team_num);
    }

    let mut common_start_tick = floor_tick;
    let mut found_live_player = false;
    for ticks in ticks_by_player.values() {
        let Some(live_side) = ticks.get(&live_start_tick) else {
            // Start after a freeze-only player leaves so it cannot produce an
            // isolated replay, while keeping the remaining roster's pre-roll.
            if let Some(last_tick) = ticks.keys().next_back() {
                common_start_tick = common_start_tick.max(last_tick.saturating_add(1));
            }
            continue;
        };
        found_live_player = true;
        let mut player_start_tick = live_start_tick;
        // A pre-match side selection can happen inside one continuous freeze
        // period. Never put its old roster/spawns in a replay with one fixed side.
        while player_start_tick > floor_tick
            && ticks.get(&player_start_tick.saturating_sub(1)) == Some(live_side)
        {
            player_start_tick = player_start_tick.saturating_sub(1);
        }
        common_start_tick = common_start_tick.max(player_start_tick);
    }

    found_live_player
        .then_some(common_start_tick)
        .unwrap_or(live_start_tick)
}

fn seconds_to_ticks(seconds: f32, tick_rate: f32) -> i32 {
    if !seconds.is_finite() || !tick_rate.is_finite() || seconds <= 0.0 || tick_rate <= 0.0 {
        return 0;
    }
    (seconds * tick_rate).round() as i32
}

fn play_start_tick_index(rows: &[&ParsedPlayerTick], live_start_tick: i32) -> u32 {
    let tick_count = rows.len().saturating_sub(1);
    if tick_count == 0 {
        return 0;
    }
    rows.iter()
        .take(tick_count)
        .position(|row| row.tick >= live_start_tick)
        .unwrap_or_else(|| tick_count.saturating_sub(1)) as u32
}

fn team_economy(
    round_rows: &[&ParsedPlayerTick],
    start_tick: i32,
    end_tick: i32,
    team_num: u8,
    pistol_round: bool,
) -> TeamEconomy {
    let mut first_rows: BTreeMap<u64, &ParsedPlayerTick> = BTreeMap::new();
    for &row in round_rows {
        if row.tick < start_tick
            || row.tick > end_tick
            || row.team_num != team_num
            || !row.is_alive
            || row.steam_id == 0
        {
            continue;
        }
        first_rows.entry(row.steam_id).or_insert(row);
    }

    let mut round_start_equipment_value = 0_u32;
    let mut equipment_value_total = 0_u32;
    let mut money_saved_total = 0_u32;
    let mut cash_spent_this_round = 0_u32;
    for row in first_rows.values() {
        let start_value = estimate_equipment_value(
            &row.inventory_as_ids,
            row.armor_value,
            row.has_helmet,
            row.has_defuser,
        );
        round_start_equipment_value = round_start_equipment_value.saturating_add(start_value);
        equipment_value_total = equipment_value_total.saturating_add(row.equipment_value_total);
        money_saved_total = money_saved_total.saturating_add(row.money_saved_total);
        cash_spent_this_round = cash_spent_this_round.saturating_add(row.cash_spent_this_round);
    }

    let class = classify_economy(first_rows.len(), round_start_equipment_value, pistol_round);
    TeamEconomy {
        side: Side::team_dir(team_num).to_string(),
        players: first_rows.len(),
        round_start_equipment_value,
        equipment_value_total,
        money_saved_total,
        cash_spent_this_round,
        class,
    }
}

fn classify_economy(players: usize, team_equipment_value: u32, pistol_round: bool) -> EconomyClass {
    if pistol_round {
        return EconomyClass::Pistol;
    }
    if players == 0 {
        return EconomyClass::Unknown;
    }
    let per_player = team_equipment_value as f32 / players as f32;
    if per_player < 1_400.0 {
        EconomyClass::Eco
    } else if per_player < 3_600.0 {
        EconomyClass::Force
    } else {
        EconomyClass::Full
    }
}

/// Estimates carried equipment at live start.
fn estimate_equipment_value(
    defs: &[i32],
    armor_value: u32,
    has_helmet: bool,
    has_defuser: bool,
) -> u32 {
    let weapons: u32 = defs
        .iter()
        .map(|def| weapon_value(normalize_weapon_def_index(*def)))
        .sum();
    weapons
        + if armor_value > 0 { 650 } else { 0 }
        + if has_helmet { 350 } else { 0 }
        + if has_defuser { 400 } else { 0 }
}

fn weapon_value(def: i32) -> u32 {
    match def {
        1 => 700,
        2 => 300,
        3 => 500,
        4 => 200,
        7 => 2700,
        8 => 3300,
        9 => 4750,
        10 => 2050,
        11 => 5000,
        13 => 1800,
        14 => 5200,
        16 => 3100,
        17 => 1050,
        19 => 2350,
        23 => 1500,
        24 => 1200,
        25 => 2000,
        26 => 1400,
        27 => 1300,
        28 => 1700,
        29 => 1100,
        30 => 500,
        31 => 200,
        32 => 200,
        33 => 1500,
        34 => 1250,
        35 => 1050,
        36 => 300,
        38 => 5000,
        39 => 3000,
        40 => 1700,
        43 => 200,
        44 => 300,
        45 => 300,
        46 => 400,
        47 => 50,
        48 => 600,
        60 => 2900,
        61 => 200,
        63 => 500,
        64 => 600,
        _ => 0,
    }
}

fn is_pistol_round(round: u32) -> bool {
    round == 0 || round == 12
}

fn replay_view(rows: &[&ParsedPlayerTick]) -> Option<ReplayView> {
    let mut crosshair_codes = BTreeSet::new();
    let mut left_handed_values = BTreeSet::new();
    let mut fov_values = BTreeSet::new();
    let mut offset_x_values = BTreeSet::new();
    let mut offset_y_values = BTreeSet::new();
    let mut offset_z_values = BTreeSet::new();

    for row in rows {
        if !row.is_alive || row.steam_id == 0 {
            continue;
        }

        if let Some(code) = row
            .crosshair_code
            .as_deref()
            .map(str::trim)
            .filter(|code| !code.is_empty())
        {
            crosshair_codes.insert(code.to_string());
        }

        if let Some(value) = row.viewmodel_left_handed {
            left_handed_values.insert(value);
        }
        insert_stable_f32(&mut fov_values, row.viewmodel_fov);
        insert_stable_f32(&mut offset_x_values, row.viewmodel_offset_x);
        insert_stable_f32(&mut offset_y_values, row.viewmodel_offset_y);
        insert_stable_f32(&mut offset_z_values, row.viewmodel_offset_z);
    }

    let viewmodel = ReplayViewmodel {
        left_handed: stable_bool(left_handed_values),
        fov: stable_f32(fov_values),
        offset_x: stable_f32(offset_x_values),
        offset_y: stable_f32(offset_y_values),
        offset_z: stable_f32(offset_z_values),
    };

    let view = ReplayView {
        crosshair_code: (crosshair_codes.len() == 1)
            .then(|| crosshair_codes.into_iter().next())
            .flatten(),
        viewmodel: (!viewmodel.is_empty()).then_some(viewmodel),
    };
    (!view.is_empty()).then_some(view)
}

fn insert_stable_f32(values: &mut BTreeSet<u32>, value: Option<f32>) {
    if let Some(value) = value.filter(|value| value.is_finite()) {
        let normalized = if value == 0.0 { 0.0 } else { value };
        values.insert(normalized.to_bits());
    }
}

fn stable_bool(values: BTreeSet<bool>) -> Option<bool> {
    (values.len() == 1)
        .then(|| values.into_iter().next())
        .flatten()
}

fn stable_f32(values: BTreeSet<u32>) -> Option<f32> {
    (values.len() == 1)
        .then(|| values.into_iter().next().map(f32::from_bits))
        .flatten()
}

fn replay_round_scoreboard(
    round_rows: &[&ParsedPlayerTick],
    live_start_tick: i32,
) -> Option<ReplayRoundScoreboard> {
    let mut t_score = None;
    let mut ct_score = None;
    let mut t_team_name = None;
    let mut ct_team_name = None;

    for &row in round_rows {
        if row.tick < live_start_tick {
            continue;
        }
        match row.team_num {
            2 => {
                if let Some(score) = row.team_rounds_total {
                    t_score.get_or_insert(score);
                }
                if t_team_name.is_none() {
                    t_team_name = clean_replay_team_name(row);
                }
            }
            3 => {
                if let Some(score) = row.team_rounds_total {
                    ct_score.get_or_insert(score);
                }
                if ct_team_name.is_none() {
                    ct_team_name = clean_replay_team_name(row);
                }
            }
            _ => {}
        }
        if t_score.is_some()
            && ct_score.is_some()
            && t_team_name.is_some()
            && ct_team_name.is_some()
        {
            break;
        }
    }

    Some(ReplayRoundScoreboard {
        t_score: t_score?,
        ct_score: ct_score?,
        t_team_name,
        ct_team_name,
    })
}

fn replay_chat_messages(
    parsed: &ParsedDemo,
    start_tick: i32,
    end_tick: i32,
    round_rows: &[&ParsedPlayerTick],
) -> Vec<ReplayChatMessage> {
    let mut names_by_steam_id = BTreeMap::new();
    for &row in round_rows {
        if row.steam_id != 0 && !row.name.trim().is_empty() {
            names_by_steam_id
                .entry(row.steam_id)
                .or_insert_with(|| row.name.trim().to_string());
        }
    }

    let mut seen = BTreeSet::new();
    let mut messages = Vec::new();
    for event in &parsed.events {
        if event.tick < start_tick || event.tick > end_tick {
            continue;
        }
        let Some(text) = event.chat_text.as_deref().and_then(clean_replay_chat_text) else {
            continue;
        };
        let scope = clean_replay_chat_scope(event.chat_scope.as_deref());
        let sender_steam_id = event.user_steam_id.unwrap_or_default();
        if sender_steam_id == 0 && scope != "server" {
            continue;
        }
        let key = (event.tick, sender_steam_id, scope.clone(), text.clone());
        if !seen.insert(key) {
            continue;
        }
        messages.push(ReplayChatMessage {
            tick: event.tick,
            sender_steam_id,
            sender_name: names_by_steam_id.get(&sender_steam_id).cloned(),
            scope,
            text,
        });
    }

    messages.sort_by(|left, right| {
        (left.tick, left.sender_steam_id, &left.scope, &left.text).cmp(&(
            right.tick,
            right.sender_steam_id,
            &right.scope,
            &right.text,
        ))
    });
    messages
}

fn clean_replay_chat_text(value: &str) -> Option<String> {
    let cleaned = value
        .trim()
        .chars()
        .filter(|ch| !ch.is_control() || *ch == '\t')
        .take(256)
        .collect::<String>()
        .trim()
        .to_string();
    (!cleaned.is_empty()).then_some(cleaned)
}

fn clean_replay_chat_scope(value: Option<&str>) -> String {
    match value.unwrap_or("all").trim().to_ascii_lowercase().as_str() {
        "team" => "team".to_string(),
        "server" | "admin" => "server".to_string(),
        _ => "all".to_string(),
    }
}

fn replay_player_scoreboard(rows: &[&ParsedPlayerTick]) -> Option<ReplayPlayerScoreboard> {
    for row in rows {
        let scoreboard = ReplayPlayerScoreboard {
            player_user_id: row.player_user_id,
            player_entity_id: row.player_entity_id,
            player_color: clean_replay_player_color(row.player_color.as_deref()),
            score: row.scoreboard_score,
            kills: row.scoreboard_kills,
            deaths: row.scoreboard_deaths,
            assists: row.scoreboard_assists,
            mvps: row.scoreboard_mvps,
        };
        if !scoreboard.is_empty() {
            return Some(scoreboard);
        }
    }

    None
}

fn clean_replay_team_name(row: &ParsedPlayerTick) -> Option<String> {
    row.team_clan_name
        .as_deref()
        .filter(|value| !value.trim().is_empty())
        .or_else(|| {
            row.team_name
                .as_deref()
                .filter(|value| !value.trim().is_empty())
        })
        .map(str::trim)
        .map(str::to_string)
}

fn clean_replay_player_color(value: Option<&str>) -> Option<String> {
    let value = value?.trim().to_ascii_lowercase();
    matches!(
        value.as_str(),
        "blue" | "green" | "yellow" | "orange" | "purple"
    )
    .then_some(value)
}

fn slugify(value: &str) -> String {
    let mut out = String::new();
    for ch in value.chars() {
        if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' {
            out.push(ch);
        } else if ch.is_whitespace() {
            out.push('_');
        }
    }
    if out.is_empty() {
        "player".to_string()
    } else {
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{
        AvatarImageFormat, Cs2Rec, ParsedAvatarOverride, ParsedDemo, ParsedEconItem,
        ParsedGameEvent, ParsedInventoryWeaponCosmetic, ParsedScoreboardFlair, ParsedWeaponSticker,
        ReplayTick,
    };
    fn read_export_resource(report: &ConversionReport, name: &str) -> Vec<u8> {
        crate::archive::Archive::open(&report.manifest_path)
            .unwrap()
            .read(name)
            .unwrap()
    }
    fn read_export_record(
        report: &ConversionReport,
        name: &str,
    ) -> crate::Result<crate::model::Cs2Rec> {
        crate::rec_writer::read_rec(&mut read_export_resource(report, name).as_slice())
    }
    use crate::replay::context::{
        first_weapon_def_index, preload_weapon_def_indices_from_refs,
        preload_weapon_def_indices_from_refs_from_play_start,
    };

    #[test]
    fn team_economy_uses_first_live_inventory_not_cumulative_or_prebuy_value() {
        let mut first = sample_row(100);
        first.inventory_as_ids = vec![4];
        first.armor_value = 0;
        first.has_helmet = false;
        first.round_start_equip_value = 4_500;
        first.equipment_value_total = 100_000;
        let later = sample_row(101);
        let rows = [&first, &later];

        let economy = team_economy(&rows, 100, 101, 2, false);
        assert_eq!(economy.players, 1);
        assert_eq!(economy.round_start_equipment_value, 200);
        assert_eq!(economy.equipment_value_total, 100_000);
        assert_eq!(economy.class, EconomyClass::Eco);
        assert_eq!(
            team_economy(&rows, 100, 101, 2, true).class,
            EconomyClass::Pistol,
        );
    }

    #[test]
    fn team_economy_estimate_includes_armor_kit_and_grenade_counts() {
        let rifle_with_armor = estimate_equipment_value(&[7, 4], 100, true, false);
        assert_eq!(rifle_with_armor, 3_900);
        assert_eq!(
            classify_economy(5, rifle_with_armor * 5, false),
            EconomyClass::Full,
        );
        assert_eq!(classify_economy(5, 2_900 * 5, false), EconomyClass::Force);
        assert_eq!(
            estimate_equipment_value(&[61, 43, 43, 42, 49], 87, false, true),
            1_650,
        );
    }

    #[test]
    fn preload_weapon_defs_are_normalized_and_deduped() {
        let rec = Cs2Rec {
            ticks: vec![
                ReplayTick {
                    weapon_def_index: 508,
                    ..ReplayTick::default()
                },
                ReplayTick {
                    weapon_def_index: 61,
                    ..ReplayTick::default()
                },
                ReplayTick {
                    weapon_def_index: 61,
                    ..ReplayTick::default()
                },
                ReplayTick {
                    weapon_def_index: 43,
                    ..ReplayTick::default()
                },
                ReplayTick {
                    weapon_def_index: 49,
                    ..ReplayTick::default()
                },
            ],
            ..Cs2Rec::default()
        };

        assert_eq!(first_weapon_def_index(&rec), 42);
        let rows = vec![
            ParsedPlayerTick {
                inventory_as_ids: vec![7, 43],
                ..ParsedPlayerTick::default()
            },
            ParsedPlayerTick {
                inventory_as_ids: vec![7, 44],
                ..ParsedPlayerTick::default()
            },
        ];

        let row_refs = rows.iter().collect::<Vec<_>>();
        assert_eq!(
            preload_weapon_def_indices_from_refs(&row_refs, &rec),
            vec![7, 43, 44, 61]
        );
    }

    #[test]
    fn play_start_preload_does_not_include_later_pickups() {
        let rec = Cs2Rec {
            ticks: vec![
                ReplayTick {
                    weapon_def_index: 42,
                    ..ReplayTick::default()
                },
                ReplayTick {
                    weapon_def_index: 3,
                    ..ReplayTick::default()
                },
                ReplayTick {
                    weapon_def_index: 7,
                    ..ReplayTick::default()
                },
            ],
            ..Cs2Rec::default()
        };
        let rows = vec![
            ParsedPlayerTick {
                inventory_as_ids: vec![45, 3],
                ..ParsedPlayerTick::default()
            },
            ParsedPlayerTick {
                inventory_as_ids: vec![45, 3, 7],
                ..ParsedPlayerTick::default()
            },
        ];
        let row_refs = rows.iter().collect::<Vec<_>>();

        assert_eq!(
            preload_weapon_def_indices_from_refs_from_play_start(&row_refs, &rec, 0),
            vec![45, 3]
        );
    }

    #[test]
    fn empty_play_start_inventory_does_not_fall_back_to_future_pickups() {
        let rec = Cs2Rec {
            ticks: vec![
                ReplayTick {
                    weapon_def_index: 42,
                    ..ReplayTick::default()
                },
                ReplayTick {
                    weapon_def_index: 7,
                    ..ReplayTick::default()
                },
            ],
            ..Cs2Rec::default()
        };
        let rows = vec![
            ParsedPlayerTick {
                inventory_as_ids: Vec::new(),
                ..ParsedPlayerTick::default()
            },
            ParsedPlayerTick {
                inventory_as_ids: vec![7],
                ..ParsedPlayerTick::default()
            },
        ];
        let row_refs = rows.iter().collect::<Vec<_>>();

        assert!(
            preload_weapon_def_indices_from_refs_from_play_start(&row_refs, &rec, 0).is_empty()
        );
    }

    #[test]
    fn replay_loadout_keeps_counts_and_skips_non_equipment() {
        let row = ParsedPlayerTick {
            inventory_as_ids: vec![7, 43, 43, 49, 508, 31],
            armor_value: 87,
            has_helmet: true,
            has_defuser: true,
            ..ParsedPlayerTick::default()
        };

        let loadout = replay_loadout(&row);
        assert_eq!(loadout.weapon_def_indices, vec![7, 43, 43, 31]);
        assert_eq!(loadout.armor_value, 87);
        assert!(loadout.has_helmet);
        assert!(loadout.has_defuser);
    }

    #[test]
    fn manifest_includes_demo_backed_cosmetics() {
        let mut parsed = sample_demo();
        parsed.rows = vec![
            active_weapon_identity(ParsedPlayerTick {
                item_def_idx: 7,
                inventory_as_ids: vec![7, 61],
                active_weapon_paint_kit: Some(180),
                active_weapon_paint_seed: Some(12),
                active_weapon_paint_wear: Some(0.125),
                active_weapon_custom_name: Some("alpha rifle".into()),
                active_weapon_stickers: Vec::new(),
                glove_item_def_index: Some(5032),
                glove_paint_kit: Some(10036),
                glove_paint_seed: Some(23),
                glove_paint_wear: Some(0.138_722_94),
                ..sample_row(100)
            }),
            ParsedPlayerTick {
                item_def_idx: 508,
                inventory_as_ids: vec![7, 61],
                active_weapon_original_owner_steam_id: Some(76561198000000001),
                active_weapon_paint_kit: Some(38),
                active_weapon_paint_seed: Some(321),
                active_weapon_paint_wear: Some(0.01),
                active_weapon_custom_name: Some("alpha knife".into()),
                active_weapon_stickers: Vec::new(),
                glove_item_def_index: Some(5032),
                glove_paint_kit: Some(10036),
                glove_paint_seed: Some(23),
                glove_paint_wear: Some(0.138_722_94),
                ..sample_row(164)
            },
        ];

        let (_directory, report) = export_sample_with_cosmetics(parsed);
        let cosmetics = report.manifest.files[0]
            .cosmetics
            .as_ref()
            .expect("expected cosmetic evidence");

        assert_eq!(cosmetics.weapons.len(), 1);
        assert_eq!(cosmetics.weapons[0].weapon_def_index, 7);
        assert_eq!(cosmetics.weapons[0].paint_kit, 180);
        assert_eq!(cosmetics.weapons[0].seed, 12);
        assert_eq!(cosmetics.weapons[0].wear.to_bits(), 0.125_f32.to_bits());
        assert_eq!(
            cosmetics.weapons[0].custom_name.as_deref(),
            Some("alpha rifle")
        );
        let weapon_inspect = cosmetics.weapons[0]
            .inspect
            .as_ref()
            .expect("expected weapon inspect data");
        assert!(weapon_inspect
            .command
            .starts_with("csgo_econ_action_preview "));
        assert_eq!(weapon_cosmetic_rarity(7, 180), Some(6));
        assert!(weapon_inspect.command.contains("2806"));
        assert!(weapon_inspect.steam_url.is_some());
        assert_eq!(cosmetics.knife.as_ref().unwrap().item_def_index, Some(508));
        assert_eq!(cosmetics.knife.as_ref().unwrap().paint_kit, 38);
        assert_eq!(cosmetics.knife.as_ref().unwrap().seed, 321);
        assert_eq!(
            cosmetics.knife.as_ref().unwrap().wear.to_bits(),
            0.01_f32.to_bits()
        );
        assert_eq!(
            cosmetics.knife.as_ref().unwrap().custom_name.as_deref(),
            Some("alpha knife")
        );
        assert!(cosmetics
            .knife
            .as_ref()
            .unwrap()
            .inspect
            .as_ref()
            .unwrap()
            .steam_url
            .is_some());
        assert_eq!(cosmetics.glove.as_ref().unwrap().item_def_index, Some(5032));
        assert_eq!(cosmetics.glove.as_ref().unwrap().paint_kit, 10036);
        assert_eq!(cosmetics.glove.as_ref().unwrap().seed, 23);
        assert_eq!(
            cosmetics.glove.as_ref().unwrap().wear.to_bits(),
            0.138_722_94_f32.to_bits()
        );
        assert!(cosmetics
            .glove
            .as_ref()
            .unwrap()
            .inspect
            .as_ref()
            .unwrap()
            .steam_url
            .is_some());
    }

    #[test]
    fn manifest_preserves_stable_music_kit_id_for_playback() {
        for music_kit_id in [1, 70, 42] {
            let mut parsed = sample_demo();
            parsed.rows = vec![
                ParsedPlayerTick {
                    music_kit_id: Some(music_kit_id),
                    ..sample_row(100)
                },
                ParsedPlayerTick {
                    music_kit_id: Some(music_kit_id),
                    ..sample_row(164)
                },
            ];

            let (_directory, report) = export_sample(parsed);

            assert_eq!(report.manifest.files[0].music_kit_id, Some(music_kit_id));
        }
    }

    #[test]
    fn manifest_includes_stable_scoreboard_flair() {
        let mut parsed = sample_demo();
        parsed.rows = vec![
            ParsedPlayerTick {
                scoreboard_flair: Some(ParsedScoreboardFlair {
                    item_def_index: 4974,
                }),
                ..sample_row(100)
            },
            ParsedPlayerTick {
                scoreboard_flair: Some(ParsedScoreboardFlair {
                    item_def_index: 4974,
                }),
                ..sample_row(164)
            },
        ];

        let (_directory, report) = export_sample(parsed);

        assert_eq!(
            report.manifest.files[0]
                .scoreboard_flair
                .as_ref()
                .map(|flair| flair.item_def_index),
            Some(4974)
        );
    }

    #[test]
    fn manifest_clan_preserves_presence_unicode_and_group_id() {
        for (tag, id) in [
            (None, None),
            (Some("old"), None),
            (Some(""), Some(0)),
            (Some("o'O 组\u{301}"), Some(4775497)),
            (Some("bad\0tag"), Some(1)),
        ] {
            let mut parsed = sample_demo();
            parsed.rows = vec![sample_row(100), sample_row(164)];
            for row in &mut parsed.rows {
                row.clan_tag = tag.map(Into::into);
                row.clan_id = id;
            }
            let (_directory, report) = export_sample(parsed);
            let file = &report.manifest.files[0];
            let value = serde_json::to_value(file).unwrap();
            if let (Some(tag), Some(id)) = (tag.filter(|tag| !tag.contains('\0')), id) {
                assert_eq!(value["clan"], serde_json::json!({"tag": tag, "id": id}));
            } else {
                assert!(value.get("clan").is_none());
            }
            // Additive metadata: old manifests still deserialize without a clan.
            let mut old = value;
            old.as_object_mut().unwrap().remove("clan");
            assert!(serde_json::from_value::<ConvertedFile>(old)
                .unwrap()
                .clan
                .is_none());
        }
    }

    #[test]
    fn manifest_includes_empty_scoreboard_flair_evidence() {
        let mut parsed = sample_demo();
        parsed.rows = vec![
            ParsedPlayerTick {
                scoreboard_flair: Some(ParsedScoreboardFlair { item_def_index: 0 }),
                ..sample_row(100)
            },
            ParsedPlayerTick {
                scoreboard_flair: Some(ParsedScoreboardFlair { item_def_index: 0 }),
                ..sample_row(164)
            },
        ];

        let (_directory, report) = export_sample(parsed);

        assert_eq!(
            report.manifest.files[0]
                .scoreboard_flair
                .as_ref()
                .map(|flair| flair.item_def_index),
            Some(0)
        );
    }

    #[test]
    fn manifest_includes_stable_agent_cosmetic() {
        let mut parsed = sample_demo();
        parsed.rows = vec![
            ParsedPlayerTick {
                agent_item_def_index: Some(4713),
                agent_skin: Some("customplayer_ctm_swat_variantg".into()),
                ..sample_row(100)
            },
            ParsedPlayerTick {
                agent_item_def_index: Some(4713),
                agent_skin: Some("customplayer_ctm_swat_variantg".into()),
                ..sample_row(164)
            },
        ];

        let (_directory, report) = export_sample_with_cosmetics(parsed);
        let agent = report.manifest.files[0]
            .cosmetics
            .as_ref()
            .and_then(|cosmetics| cosmetics.agent.as_ref())
            .expect("agent cosmetic exported");

        assert_eq!(agent.item_def_index, 4713);
        assert_eq!(
            agent.name.as_deref(),
            Some("customplayer_ctm_swat_variantg")
        );
        assert_eq!(
            agent.model_path,
            "agents\\models\\ctm_swat\\ctm_swat_variantg.vmdl"
        );
    }

    #[test]
    fn agent_model_path_uses_known_family_prefixes() {
        assert_eq!(
            agent_model_path_from_name("customplayer_tm_jungle_raider_variantb2").as_deref(),
            Some("agents\\models\\tm_jungle_raider\\tm_jungle_raider_variantb2.vmdl")
        );
        assert_eq!(
            agent_model_path_from_name("customplayer_tm_professional_varf1").as_deref(),
            Some("agents\\models\\tm_professional\\tm_professional_varf1.vmdl")
        );
        assert_eq!(
            agent_model_path_from_name("customplayer_tm_phoenix_heavy").as_deref(),
            Some("agents\\models\\tm_phoenix_heavy\\tm_phoenix_heavy.vmdl")
        );
        assert_eq!(agent_model_path_from_name("customplayer_t_map_based"), None);
        assert_eq!(
            agent_model_path_from_name("customplayer_ct_map_based"),
            None
        );
    }

    #[test]
    fn inventory_weapon_cosmetics_export_provenance_identity() {
        let mut weapon = inventory_weapon_cosmetic(16, 926, 42, 0.123, None, Vec::new());
        weapon.original_owner_xuid = Some(76561197989430253);
        weapon.item_account_id = Some(29164525);
        weapon.item_id_high = Some(8);
        weapon.item_id_low = Some(9);

        let mut parsed = sample_demo();
        parsed.rows = vec![
            ParsedPlayerTick {
                item_def_idx: 16,
                inventory_as_ids: vec![16, 61],
                inventory_weapon_cosmetics: vec![weapon].into(),
                active_weapon_paint_kit: Some(309),
                active_weapon_paint_seed: Some(7),
                active_weapon_paint_wear: Some(0.4),
                ..sample_row(100)
            },
            ParsedPlayerTick {
                item_def_idx: 16,
                inventory_as_ids: vec![16, 61],
                active_weapon_paint_kit: Some(309),
                active_weapon_paint_seed: Some(7),
                active_weapon_paint_wear: Some(0.4),
                ..sample_row(164)
            },
        ];

        let (_directory, report) = export_sample_with_cosmetics(parsed);
        let weapon = &report.manifest.files[0]
            .cosmetics
            .as_ref()
            .expect("expected cosmetic evidence")
            .weapons
            .first()
            .expect("expected weapon cosmetic evidence");

        assert_eq!(weapon.original_owner_steam_id, Some(76561197989430253));
        assert_eq!(weapon.item_account_id, Some(29164525));
        assert_eq!(weapon.item_id, Some((8_u64 << 32) | 9));
    }

    #[test]
    fn manifest_fills_a_missing_glove_seed_from_matching_end_metadata() {
        let mut parsed = sample_demo();
        let wear = 0.204_478_43_f32;
        parsed.rows = vec![
            ParsedPlayerTick {
                tick: 100,
                steam_id: 76561198074762801,
                name: "m0NESY".into(),
                team_num: 3,
                is_alive: true,
                round: 1,
                round_in_progress: true,
                item_def_idx: 61,
                glove_item_def_index: Some(5034),
                glove_paint_kit: Some(10033),
                glove_paint_seed: None,
                glove_paint_wear: Some(wear),
                ..sample_row(100)
            },
            ParsedPlayerTick {
                tick: 164,
                steam_id: 76561198074762801,
                name: "m0NESY".into(),
                team_num: 3,
                is_alive: true,
                round: 1,
                round_in_progress: true,
                item_def_idx: 61,
                glove_item_def_index: Some(5034),
                glove_paint_kit: Some(10033),
                glove_paint_seed: None,
                glove_paint_wear: Some(wear),
                ..sample_row(164)
            },
        ];
        parsed.econ_items = vec![ParsedEconItem {
            steam_id: Some(76561198074762801),
            item_def_index: Some(5034),
            paint_kit: Some(10033),
            paint_seed: Some(260),
            paint_wear_raw: Some(wear.to_bits()),
            paint_wear: Some(wear),
            custom_name: None,
            item_name: None,
            skin_name: Some("Crimson Kimono".to_string()),
        }];

        let (_directory, report) = export_sample_with_cosmetics(parsed);
        let glove = report.manifest.files[0]
            .cosmetics
            .as_ref()
            .and_then(|cosmetics| cosmetics.glove.as_ref())
            .expect("expected glove evidence");

        assert_eq!(glove.item_def_index, Some(5034));
        assert_eq!(glove.paint_kit, 10033);
        assert_eq!(glove.seed, 260);
        assert_eq!(glove.wear.to_bits(), 0.204_478_43_f32.to_bits());
    }

    #[test]
    fn manifest_keeps_live_gloves_without_using_conflicting_end_metadata() {
        let mut parsed = sample_demo();
        parsed.rows = vec![
            ParsedPlayerTick {
                glove_item_def_index: Some(5030),
                glove_paint_kit: Some(10038),
                glove_paint_seed: None,
                glove_paint_wear: Some(0.148_281_16),
                ..sample_row(100)
            },
            ParsedPlayerTick {
                glove_item_def_index: Some(5030),
                glove_paint_kit: Some(10038),
                glove_paint_seed: None,
                glove_paint_wear: Some(0.148_281_16),
                ..sample_row(164)
            },
        ];
        parsed.econ_items = vec![ParsedEconItem {
            steam_id: Some(76561198074762801),
            item_def_index: Some(5030),
            paint_kit: Some(10037),
            paint_seed: Some(641),
            paint_wear_raw: Some(0.145_554_07_f32.to_bits()),
            paint_wear: Some(0.145_554_07),
            ..ParsedEconItem::default()
        }];

        let (_directory, report) = export_sample_with_cosmetics(parsed);
        let glove = report.manifest.files[0]
            .cosmetics
            .as_ref()
            .and_then(|cosmetics| cosmetics.glove.as_ref())
            .expect("expected partial glove evidence");
        assert_eq!(glove.item_def_index, Some(5030));
        assert_eq!(glove.paint_kit, 10038);
        assert_eq!(glove.seed, 0);
        assert_eq!(glove.seed_known, Some(false));
        assert_eq!(glove.wear.to_bits(), 0.148_281_16_f32.to_bits());
        assert!(glove.inspect.is_none());
    }

    #[test]
    fn manifest_omits_demo_backed_cosmetics_by_default() {
        let mut parsed = sample_demo();
        parsed.rows = vec![
            ParsedPlayerTick {
                item_def_idx: 7,
                inventory_as_ids: vec![7, 61],
                active_weapon_paint_kit: Some(180),
                active_weapon_paint_seed: Some(12),
                active_weapon_paint_wear: Some(0.125),
                glove_item_def_index: Some(5030),
                glove_paint_kit: Some(10006),
                glove_paint_seed: Some(4),
                glove_paint_wear: Some(0.2),
                ..sample_row(100)
            },
            ParsedPlayerTick {
                item_def_idx: 508,
                inventory_as_ids: vec![7, 61],
                active_weapon_paint_kit: Some(38),
                active_weapon_paint_seed: Some(321),
                active_weapon_paint_wear: Some(0.01),
                glove_item_def_index: Some(5030),
                glove_paint_kit: Some(10006),
                glove_paint_seed: Some(4),
                glove_paint_wear: Some(0.2),
                ..sample_row(164)
            },
        ];

        let (_directory, report) = export_sample(parsed);

        assert!(report.manifest.files[0].cosmetics.is_none());
        let json = serde_json::to_string(&report.manifest.files[0]).unwrap();
        assert!(!json.contains("cosmetics"));
    }

    #[test]
    fn manifest_omits_cosmetics_without_complete_evidence() {
        let (_directory, report) = export_sample(sample_demo());

        assert!(report.manifest.files[0].cosmetics.is_none());
        let json = serde_json::to_string(&report.manifest.files[0]).unwrap();
        assert!(!json.contains("cosmetics"));
    }

    #[test]
    fn manifest_includes_demo_chat_messages() {
        let mut parsed = sample_demo();
        parsed.events = vec![
            ParsedGameEvent {
                tick: 120,
                name: "chat_message".to_string(),
                user_steam_id: Some(76561198000000001),
                chat_scope: Some("team".to_string()),
                chat_text: Some("  hello\u{0007} team  ".to_string()),
                ..ParsedGameEvent::default()
            },
            ParsedGameEvent {
                tick: 120,
                name: "chat_message".to_string(),
                user_steam_id: Some(76561198000000001),
                chat_scope: Some("team".to_string()),
                chat_text: Some("hello team".to_string()),
                ..ParsedGameEvent::default()
            },
            ParsedGameEvent {
                tick: 132,
                name: "server_message".to_string(),
                chat_scope: Some("server".to_string()),
                chat_text: Some("admin pause".to_string()),
                ..ParsedGameEvent::default()
            },
        ];

        let (_directory, report) = export_sample(parsed);
        let chat = &report.manifest.rounds[0].chat_messages;

        assert_eq!(chat.len(), 2);
        assert_eq!(chat[0].tick, 120);
        assert_eq!(chat[0].sender_steam_id, 76561198000000001);
        assert_eq!(chat[0].sender_name.as_deref(), Some("alpha"));
        assert_eq!(chat[0].scope, "team");
        assert_eq!(chat[0].text, "hello team");
        assert_eq!(chat[1].tick, 132);
        assert_eq!(chat[1].sender_steam_id, 0);
        assert_eq!(chat[1].scope, "server");
        assert_eq!(chat[1].text, "admin pause");
    }

    #[test]
    fn manifest_skips_invalid_demo_chat_messages() {
        let mut parsed = sample_demo();
        parsed.events = vec![
            ParsedGameEvent {
                tick: 120,
                name: "chat_message".to_string(),
                user_steam_id: None,
                chat_scope: Some("all".to_string()),
                chat_text: Some("orphan".to_string()),
                ..ParsedGameEvent::default()
            },
            ParsedGameEvent {
                tick: 128,
                name: "chat_message".to_string(),
                user_steam_id: Some(76561198000000001),
                chat_scope: Some("all".to_string()),
                chat_text: Some(" \u{0008}\t ".to_string()),
                ..ParsedGameEvent::default()
            },
            ParsedGameEvent {
                tick: 240,
                name: "server_message".to_string(),
                chat_scope: Some("server".to_string()),
                chat_text: Some("after round".to_string()),
                ..ParsedGameEvent::default()
            },
        ];

        let (_directory, report) = export_sample(parsed);

        assert!(report.manifest.rounds[0].chat_messages.is_empty());
    }

    #[test]
    fn manifest_writes_demo_avatar_override_assets() {
        let mut parsed = sample_demo();
        let bytes = b"\x89PNG\r\n\x1a\navatar".to_vec();
        let sha256 = crate::demo_id::sha256_hex(&bytes);
        parsed.avatar_overrides = vec![
            ParsedAvatarOverride {
                steam_id: 76561198000000001,
                format: AvatarImageFormat::Png,
                sha256: sha256.clone(),
                source: "ServerAvatarOverrides".to_string(),
                bytes: bytes.clone(),
            },
            ParsedAvatarOverride {
                steam_id: 76561198000000002,
                format: AvatarImageFormat::Png,
                sha256: sha256.clone(),
                source: "ServerAvatarOverrides".to_string(),
                bytes: bytes.clone(),
            },
        ];

        let (_directory, report) = export_sample(parsed);
        let expected_path = format!("avatars/{sha256}.png");

        assert_eq!(report.manifest.avatar_overrides.len(), 2);
        assert_eq!(
            report.manifest.avatar_overrides[0].steam_id,
            76561198000000001
        );
        assert_eq!(
            report.manifest.avatar_overrides[0].path.as_str(),
            expected_path.as_str()
        );
        assert!(
            String::from_utf8(read_export_resource(&report, "conversion.log"))
                .unwrap()
                .contains("avatar_overrides=2 avatar_assets=1")
        );

        assert_eq!(
            crate::archive::Archive::open(&report.manifest_path)
                .unwrap()
                .entries()
                .keys()
                .filter(|name| name.starts_with("avatars/"))
                .count(),
            1
        );
        assert_eq!(read_export_resource(&report, &expected_path), bytes);
        let manifest_json =
            String::from_utf8(read_export_resource(&report, "manifest.json")).unwrap();
        assert!(manifest_json.contains("\"avatar_overrides\""));
        assert!(manifest_json.contains(&format!("\"path\": \"{expected_path}\"")));
    }

    #[test]
    fn glove_cosmetics_require_item_def_evidence() {
        let mut parsed = sample_demo();
        parsed.rows = vec![
            ParsedPlayerTick {
                glove_item_def_index: None,
                glove_paint_kit: Some(10033),
                glove_paint_seed: None,
                glove_paint_wear: Some(0.382),
                ..sample_row(100)
            },
            ParsedPlayerTick {
                glove_item_def_index: None,
                glove_paint_kit: Some(10033),
                glove_paint_seed: None,
                glove_paint_wear: Some(0.382),
                ..sample_row(164)
            },
        ];

        let (_directory, report) = export_sample_with_cosmetics(parsed);

        assert!(report.manifest.files[0].cosmetics.is_none());
    }

    #[test]
    fn manifest_includes_stable_crosshair_code() {
        let mut parsed = sample_demo();
        parsed.rows = vec![
            ParsedPlayerTick {
                crosshair_code: Some("CSGO-aBcDe-fGhIj-kLmNo-pQrSt-uVwXy".into()),
                ..sample_row(100)
            },
            ParsedPlayerTick {
                crosshair_code: Some(" CSGO-aBcDe-fGhIj-kLmNo-pQrSt-uVwXy ".into()),
                ..sample_row(164)
            },
        ];

        let (_directory, report) = export_sample_with_cosmetics(parsed);
        let view = report.manifest.files[0]
            .view
            .as_ref()
            .expect("expected view metadata");

        assert_eq!(
            view.crosshair_code.as_deref(),
            Some("CSGO-aBcDe-fGhIj-kLmNo-pQrSt-uVwXy")
        );
    }

    #[test]
    fn manifest_preserves_cs_prefixed_crosshair_code() {
        let mut parsed = sample_demo();
        parsed.rows = vec![
            ParsedPlayerTick {
                crosshair_code: Some("CSG4pWURDBtO7JeYvrNjoewqFQ9rGdZuDRmzyy5QLDFNrh".into()),
                ..sample_row(100)
            },
            ParsedPlayerTick {
                crosshair_code: Some(" CSG4pWURDBtO7JeYvrNjoewqFQ9rGdZuDRmzyy5QLDFNrh ".into()),
                ..sample_row(164)
            },
        ];

        let (_directory, report) = export_sample_with_cosmetics(parsed);
        let view = report.manifest.files[0]
            .view
            .as_ref()
            .expect("expected view metadata");

        assert_eq!(
            view.crosshair_code.as_deref(),
            Some("CSG4pWURDBtO7JeYvrNjoewqFQ9rGdZuDRmzyy5QLDFNrh")
        );
    }

    #[test]
    fn conflicting_crosshair_codes_are_skipped() {
        let mut parsed = sample_demo();
        parsed.rows = vec![
            ParsedPlayerTick {
                crosshair_code: Some("CSGO-aaaaa-aaaaa-aaaaa-aaaaa-aaaaa".into()),
                ..sample_row(100)
            },
            ParsedPlayerTick {
                crosshair_code: Some("CSGO-bbbbb-bbbbb-bbbbb-bbbbb-bbbbb".into()),
                ..sample_row(164)
            },
        ];

        let (_directory, report) = export_sample(parsed);

        assert!(report.manifest.files[0].view.is_none());
    }

    #[test]
    fn manifest_includes_stable_viewmodel() {
        let mut parsed = sample_demo();
        parsed.rows = vec![
            ParsedPlayerTick {
                viewmodel_left_handed: Some(false),
                viewmodel_fov: Some(68.0),
                viewmodel_offset_x: Some(2.5),
                viewmodel_offset_y: Some(0.0),
                viewmodel_offset_z: Some(-1.5),
                ..sample_row(100)
            },
            ParsedPlayerTick {
                viewmodel_left_handed: Some(false),
                viewmodel_fov: Some(68.0),
                viewmodel_offset_x: Some(2.5),
                viewmodel_offset_y: Some(-0.0),
                viewmodel_offset_z: Some(-1.5),
                ..sample_row(164)
            },
        ];

        let (_directory, report) = export_sample(parsed);
        let viewmodel = report.manifest.files[0]
            .view
            .as_ref()
            .and_then(|view| view.viewmodel.as_ref())
            .expect("expected viewmodel metadata");

        assert_eq!(viewmodel.left_handed, Some(false));
        assert_eq!(viewmodel.fov.map(f32::to_bits), Some(68.0_f32.to_bits()));
        assert_eq!(
            viewmodel.offset_x.map(f32::to_bits),
            Some(2.5_f32.to_bits())
        );
        assert_eq!(
            viewmodel.offset_y.map(f32::to_bits),
            Some(0.0_f32.to_bits())
        );
        assert_eq!(
            viewmodel.offset_z.map(f32::to_bits),
            Some((-1.5_f32).to_bits())
        );
    }

    #[test]
    fn conflicting_viewmodel_fields_are_skipped() {
        let mut parsed = sample_demo();
        parsed.rows = vec![
            ParsedPlayerTick {
                viewmodel_left_handed: Some(false),
                viewmodel_fov: Some(68.0),
                viewmodel_offset_x: Some(2.5),
                viewmodel_offset_y: Some(0.0),
                viewmodel_offset_z: Some(-1.5),
                ..sample_row(100)
            },
            ParsedPlayerTick {
                viewmodel_left_handed: Some(true),
                viewmodel_fov: Some(60.0),
                viewmodel_offset_x: Some(1.0),
                viewmodel_offset_y: Some(0.0),
                viewmodel_offset_z: Some(-1.5),
                ..sample_row(164)
            },
        ];

        let (_directory, report) = export_sample(parsed);
        let viewmodel = report.manifest.files[0]
            .view
            .as_ref()
            .and_then(|view| view.viewmodel.as_ref())
            .expect("expected partial viewmodel metadata");

        assert_eq!(viewmodel.left_handed, None);
        assert_eq!(viewmodel.fov, None);
        assert_eq!(viewmodel.offset_x, None);
        assert_eq!(
            viewmodel.offset_y.map(f32::to_bits),
            Some(0.0_f32.to_bits())
        );
        assert_eq!(
            viewmodel.offset_z.map(f32::to_bits),
            Some((-1.5_f32).to_bits())
        );
    }

    #[test]
    fn conflicting_cosmetic_evidence_is_skipped() {
        let mut parsed = sample_demo();
        parsed.rows = vec![
            ParsedPlayerTick {
                item_def_idx: 7,
                active_weapon_paint_kit: Some(180),
                active_weapon_paint_seed: Some(12),
                active_weapon_paint_wear: Some(0.125),
                ..sample_row(100)
            },
            ParsedPlayerTick {
                item_def_idx: 7,
                active_weapon_paint_kit: Some(181),
                active_weapon_paint_seed: Some(12),
                active_weapon_paint_wear: Some(0.125),
                ..sample_row(164)
            },
        ];

        let (_directory, report) = export_sample(parsed);

        assert!(report.manifest.files[0].cosmetics.is_none());
    }

    #[test]
    fn conflicting_custom_name_only_skips_custom_name() {
        let mut parsed = sample_demo();
        parsed.rows = vec![
            active_weapon_identity(ParsedPlayerTick {
                item_def_idx: 7,
                active_weapon_paint_kit: Some(180),
                active_weapon_paint_seed: Some(12),
                active_weapon_paint_wear: Some(0.125),
                active_weapon_custom_name: Some("first".into()),
                active_weapon_stickers: Vec::new(),
                ..sample_row(100)
            }),
            active_weapon_identity(ParsedPlayerTick {
                item_def_idx: 7,
                active_weapon_paint_kit: Some(180),
                active_weapon_paint_seed: Some(12),
                active_weapon_paint_wear: Some(0.125),
                active_weapon_custom_name: Some("second".into()),
                active_weapon_stickers: Vec::new(),
                ..sample_row(164)
            }),
        ];

        let (_directory, report) = export_sample_with_cosmetics(parsed);
        let weapon = &report.manifest.files[0]
            .cosmetics
            .as_ref()
            .expect("expected cosmetic evidence")
            .weapons[0];

        assert_eq!(weapon.paint_kit, 180);
        assert!(weapon.custom_name.is_none());
    }

    #[test]
    fn sticker_export_is_default_off_under_cosmetics() {
        let mut parsed = sample_demo();
        parsed.rows = vec![
            active_weapon_identity(ParsedPlayerTick {
                item_def_idx: 7,
                active_weapon_paint_kit: Some(180),
                active_weapon_paint_seed: Some(12),
                active_weapon_paint_wear: Some(0.125),
                active_weapon_stickers: vec![sticker(0, 477, 0.05, 0.1, 0.2)],
                ..sample_row(100)
            }),
            active_weapon_identity(ParsedPlayerTick {
                item_def_idx: 7,
                active_weapon_paint_kit: Some(180),
                active_weapon_paint_seed: Some(12),
                active_weapon_paint_wear: Some(0.125),
                active_weapon_stickers: vec![sticker(0, 477, 0.05, 0.1, 0.2)],
                ..sample_row(164)
            }),
        ];

        let (_directory, report) = export_sample_with_cosmetics(parsed);
        let weapon = &report.manifest.files[0]
            .cosmetics
            .as_ref()
            .expect("expected cosmetic evidence")
            .weapons[0];

        assert!(weapon.stickers.is_empty());
        let json = serde_json::to_string(weapon).unwrap();
        assert!(!json.contains("stickers"));
    }

    #[test]
    fn stable_weapon_stickers_are_serialized_when_enabled() {
        let mut parsed = sample_demo();
        parsed.rows = vec![
            active_weapon_identity(ParsedPlayerTick {
                item_def_idx: 7,
                active_weapon_paint_kit: Some(180),
                active_weapon_paint_seed: Some(12),
                active_weapon_paint_wear: Some(0.125),
                active_weapon_stickers: vec![
                    sticker(2, u32::MAX, 0.0, 0.0, 0.0),
                    sticker(1, 478, 0.0, -0.25, 0.75),
                    sticker_with_transform(0, 477, 0.05, 0.1, 0.2, 1.35, 27.5),
                ],
                ..sample_row(100)
            }),
            active_weapon_identity(ParsedPlayerTick {
                item_def_idx: 7,
                active_weapon_paint_kit: Some(180),
                active_weapon_paint_seed: Some(12),
                active_weapon_paint_wear: Some(0.125),
                active_weapon_stickers: vec![
                    sticker(2, u32::MAX, 0.0, 0.0, 0.0),
                    sticker(1, 478, 0.0, -0.25, 0.75),
                    sticker_with_transform(0, 477, 0.05, 0.1, 0.2, 1.35, 27.5),
                ],
                ..sample_row(164)
            }),
        ];

        let (_directory, report) = export_sample_with_stickers(parsed);
        let stickers = &report.manifest.files[0]
            .cosmetics
            .as_ref()
            .expect("expected cosmetic evidence")
            .weapons[0]
            .stickers;

        assert_eq!(stickers.len(), 2);
        assert_eq!(stickers[0].slot, 0);
        assert_eq!(stickers[0].sticker_id, 477);
        assert_eq!(stickers[0].wear.to_bits(), 0.05_f32.to_bits());
        assert_eq!(stickers[0].offset_x.to_bits(), 0.1_f32.to_bits());
        assert_eq!(stickers[0].offset_y.to_bits(), 0.2_f32.to_bits());
        assert_eq!(stickers[0].scale.unwrap().to_bits(), 1.35_f32.to_bits());
        assert_eq!(stickers[0].rotation.unwrap().to_bits(), 27.5_f32.to_bits());
        assert_eq!(stickers[1].slot, 1);
        assert_eq!(stickers[1].sticker_id, 478);
    }

    #[test]
    fn stable_weapon_charms_are_serialized_when_enabled() {
        let mut parsed = sample_demo();
        parsed.rows = vec![charm_weapon_row(100, true), charm_weapon_row(164, true)];

        let (_directory, report) = export_sample_with_charms(parsed);
        let charms = &report.manifest.files[0]
            .cosmetics
            .as_ref()
            .expect("expected cosmetic evidence")
            .weapons[0]
            .charms;

        assert_eq!(charms.len(), 1);
        assert_eq!(charms[0].slot, 0);
        assert_eq!(charms[0].charm_id, 37);
        assert_eq!(charms[0].offset_x.to_bits(), (-1.25_f32).to_bits());
        assert_eq!(charms[0].offset_y.to_bits(), 0.5_f32.to_bits());
        assert_eq!(charms[0].offset_z.to_bits(), 2.75_f32.to_bits());
        assert_eq!(charms[0].seed, Some(12345));
        assert_eq!(charms[0].sticker_id, Some(68));
    }

    #[test]
    fn charm_export_is_default_off_under_cosmetics() {
        let mut parsed = sample_demo();
        parsed.rows = vec![charm_weapon_row(100, false), charm_weapon_row(164, false)];

        let (_directory, report) = export_sample_with_cosmetics(parsed);
        let weapon = &report.manifest.files[0]
            .cosmetics
            .as_ref()
            .expect("expected cosmetic evidence")
            .weapons[0];

        assert!(weapon.charms.is_empty());
        let json = serde_json::to_string(weapon).unwrap();
        assert!(!json.contains("charms"));
    }

    #[test]
    fn live_start_inventory_weapon_cosmetics_override_active_weapon_cosmetics() {
        let mut parsed = sample_demo();
        parsed.rows = vec![
            ParsedPlayerTick {
                item_def_idx: 16,
                inventory_as_ids: vec![16, 61],
                inventory_weapon_cosmetics: vec![inventory_weapon_cosmetic(
                    16,
                    926,
                    42,
                    0.123,
                    Some("Dove1e"),
                    vec![
                        sticker(0, 225, 0.0, 0.0, 0.0),
                        sticker(3, 7891, 0.0, -0.1, 0.2),
                    ],
                )]
                .into(),
                active_weapon_paint_kit: Some(309),
                active_weapon_paint_seed: Some(7),
                active_weapon_paint_wear: Some(0.4),
                active_weapon_custom_name: None,
                active_weapon_stickers: vec![sticker(0, 60, 0.0, 0.0, 0.0)],
                ..sample_row(100)
            },
            ParsedPlayerTick {
                item_def_idx: 16,
                inventory_as_ids: vec![16, 61],
                active_weapon_paint_kit: Some(309),
                active_weapon_paint_seed: Some(7),
                active_weapon_paint_wear: Some(0.4),
                active_weapon_stickers: vec![sticker(0, 60, 0.0, 0.0, 0.0)],
                ..sample_row(164)
            },
        ];

        let (_directory, report) = export_sample_with_stickers(parsed);
        let weapon = &report.manifest.files[0]
            .cosmetics
            .as_ref()
            .expect("expected cosmetic evidence")
            .weapons[0];

        assert_eq!(weapon.weapon_def_index, 16);
        assert_eq!(weapon.paint_kit, 926);
        assert_eq!(weapon.seed, 42);
        assert_eq!(weapon.wear.to_bits(), 0.123_f32.to_bits());
        assert_eq!(weapon.custom_name.as_deref(), Some("Dove1e"));
        assert_eq!(weapon.stickers.len(), 2);
        assert_eq!(weapon.stickers[0].sticker_id, 225);
        assert_eq!(weapon.stickers[1].sticker_id, 7891);
    }

    #[test]
    fn taser_inventory_cosmetic_is_exported() {
        let item = inventory_weapon_cosmetic(31, 1183, 733, 0.139_071_45, None, Vec::new());

        let cosmetic = inventory_item_cosmetic_evidence(&item)
            .expect("Zeus x27 cosmetic evidence should be exported");

        assert_eq!(cosmetic.weapon_def_index, 31);
        assert_eq!(cosmetic.paint_kit, 1183);
        assert_eq!(cosmetic.seed, 733);
        assert_eq!(cosmetic.wear.to_bits(), 0.139_071_45_f32.to_bits());
    }

    #[test]
    fn inventory_weapon_cosmetics_export_stattrak_evidence() {
        let mut stattrak_without_counter =
            inventory_weapon_cosmetic(61, 1040, 853, 0.099, None, Vec::new());
        stattrak_without_counter.entity_quality = Some(9);
        stattrak_without_counter.stattrak_counter = Some(-1);
        stattrak_without_counter.attributes = vec![stattrak_count_attribute(1923)];
        let mut stattrak_with_counter =
            inventory_weapon_cosmetic(16, 926, 42, 0.123, None, Vec::new());
        stattrak_with_counter.entity_quality = Some(9);
        stattrak_with_counter.stattrak_counter = Some(42);

        let mut parsed = sample_demo();
        parsed.rows = vec![
            ParsedPlayerTick {
                item_def_idx: 61,
                inventory_as_ids: vec![16, 61],
                ..sample_row(100)
            },
            ParsedPlayerTick {
                item_def_idx: 61,
                inventory_as_ids: vec![16, 61],
                inventory_weapon_cosmetics: vec![stattrak_without_counter, stattrak_with_counter]
                    .into(),
                ..sample_row(164)
            },
        ];

        let (_directory, report) = export_sample_with_cosmetics(parsed);
        let cosmetics = report.manifest.files[0]
            .cosmetics
            .as_ref()
            .expect("expected cosmetic evidence");
        let m4a4 = cosmetics
            .weapons
            .iter()
            .find(|weapon| weapon.weapon_def_index == 16)
            .expect("expected counted StatTrak weapon");
        let usps = cosmetics
            .weapons
            .iter()
            .find(|weapon| weapon.weapon_def_index == 61)
            .expect("expected StatTrak weapon");

        assert_eq!(m4a4.quality, Some(9));
        assert_eq!(m4a4.stattrak_counter, Some(42));
        assert_eq!(usps.quality, Some(9));
        assert_eq!(usps.stattrak_counter, Some(1923));
    }

    #[test]
    fn round_inventory_weapon_cosmetics_use_first_stable_weapon_entity() {
        let early = ParsedPlayerTick {
            inventory_weapon_cosmetics: vec![inventory_weapon_cosmetic(
                16,
                926,
                727,
                0.000_518_145_2,
                Some("Dove1e"),
                vec![sticker(0, 225, 0.0, 0.0, 0.0)],
            )]
            .into(),
            ..sample_row(100)
        };
        let later = ParsedPlayerTick {
            inventory_weapon_cosmetics: vec![inventory_weapon_cosmetic(
                16,
                309,
                941,
                0.032_685_65,
                None,
                vec![sticker(0, 60, 0.0, 0.0, 0.0)],
            )]
            .into(),
            ..sample_row(164)
        };
        let rows = vec![&early, &later];

        let weapons = round_inventory_weapon_cosmetics(&rows, true, false)
            .expect("expected inventory weapon evidence");

        assert_eq!(weapons.len(), 1);
        assert_eq!(weapons[0].weapon_def_index, 16);
        assert_eq!(weapons[0].paint_kit, 926);
        assert_eq!(weapons[0].seed, 727);
        assert_eq!(weapons[0].custom_name.as_deref(), Some("Dove1e"));
        assert_eq!(weapons[0].stickers[0].sticker_id, 225);
    }

    #[test]
    fn live_start_inventory_weapon_cosmetics_prevent_freeze_transfer_pollution() {
        let freeze_purchase = ParsedPlayerTick {
            item_def_idx: 2,
            inventory_as_ids: vec![2],
            inventory_weapon_cosmetics: vec![inventory_weapon_cosmetic(
                2,
                747,
                451,
                0.067_470_92,
                None,
                Vec::new(),
            )]
            .into(),
            ..sample_row(100)
        };
        let live_start = ParsedPlayerTick {
            item_def_idx: 61,
            inventory_as_ids: vec![61],
            inventory_weapon_cosmetics: vec![inventory_weapon_cosmetic(
                61,
                1040,
                853,
                0.099,
                None,
                Vec::new(),
            )]
            .into(),
            ..sample_row(164)
        };
        let rows = vec![&freeze_purchase, &live_start];

        let cosmetics = replay_cosmetics_at(&rows, &rows, 1, None, None, true, false)
            .expect("expected live-start cosmetic evidence");

        assert_eq!(cosmetics.weapons.len(), 1);
        assert_eq!(cosmetics.weapons[0].weapon_def_index, 61);
        assert_eq!(cosmetics.weapons[0].paint_kit, 1040);
        assert_eq!(cosmetics.weapons[0].seed, 853);
    }

    #[test]
    fn unpainted_live_start_inventory_blocks_active_weapon_false_positive() {
        let active_false_positive = ParsedPlayerTick {
            item_def_idx: 32,
            inventory_as_ids: vec![32],
            inventory_weapon_cosmetics: vec![inventory_weapon_cosmetic(
                32,
                0,
                0,
                0.0,
                None,
                Vec::new(),
            )]
            .into(),
            active_weapon_paint_kit: Some(339),
            active_weapon_paint_seed: Some(24),
            active_weapon_paint_wear: Some(0.055_136_383),
            ..sample_row(164)
        };
        let rows = vec![&active_false_positive];

        let cosmetics = replay_cosmetics_at(&rows, &rows, 0, None, None, true, false).unwrap();
        assert_eq!(cosmetics.stock_weapons, [32]);
        assert!(cosmetics.weapons.is_empty());
    }

    #[test]
    fn weak_inventory_weapon_identity_does_not_export_weapon_cosmetic() {
        let weak_inventory_false_positive = ParsedInventoryWeaponCosmetic {
            item_def_index: 61,
            item_account_id: Some(1),
            original_owner_xuid: Some(76561198422853814),
            paint_kit: 705,
            paint_seed: 186,
            paint_wear: 0.377_419_86,
            ..Default::default()
        };
        let row = ParsedPlayerTick {
            steam_id: 76561198422853814,
            item_def_idx: 61,
            inventory_as_ids: vec![61],
            inventory_weapon_cosmetics: vec![weak_inventory_false_positive].into(),
            ..sample_row(164)
        };
        let rows = vec![&row];

        let cosmetics = replay_cosmetics_at(&rows, &rows, 0, None, None, true, false);

        assert!(cosmetics.is_none());
    }

    #[test]
    fn weak_active_weapon_identity_does_not_export_weapon_cosmetic() {
        let active_false_positive = ParsedPlayerTick {
            steam_id: 76561198422853814,
            item_def_idx: 61,
            inventory_as_ids: vec![61],
            active_weapon_paint_kit: Some(705),
            active_weapon_paint_seed: Some(186),
            active_weapon_paint_wear: Some(0.377_419_86),
            active_weapon_original_owner_steam_id: Some(76561198422853814),
            active_weapon_item_account_id: Some(1),
            active_weapon_item_id: None,
            ..sample_row(164)
        };
        let rows = vec![&active_false_positive];

        let cosmetics = replay_cosmetics_at(&rows, &rows, 0, None, None, true, false);

        assert!(cosmetics.is_none());
    }

    #[test]
    fn default_knife_paint_false_positive_is_skipped() {
        let steam_id = 76561198169234291;
        let t_default_knife_false_positive = ParsedPlayerTick {
            steam_id,
            team_num: 2,
            item_def_idx: 59,
            active_weapon_paint_kit: Some(38),
            active_weapon_paint_seed: Some(774),
            active_weapon_paint_wear: Some(0.014_620_723),
            active_weapon_original_owner_steam_id: Some(steam_id),
            ..sample_row(164)
        };
        let ct_default_knife_false_positive = ParsedPlayerTick {
            steam_id,
            team_num: 3,
            item_def_idx: 42,
            active_weapon_paint_kit: Some(38),
            active_weapon_paint_seed: Some(774),
            active_weapon_paint_wear: Some(0.014_620_723),
            active_weapon_original_owner_steam_id: Some(steam_id),
            ..sample_row(165)
        };
        let rows = vec![
            &t_default_knife_false_positive,
            &ct_default_knife_false_positive,
        ];

        let cosmetics = replay_cosmetics_at(&rows, &rows, 0, None, None, true, false);

        assert!(cosmetics.is_none());
    }

    #[test]
    fn end_of_match_econ_knife_recovers_missing_live_econ_fields() {
        let naf_steam_id = 76561198001151695;
        let elige_steam_id = 76561198066693739;
        let wear = 0.031_718_593_f32;
        let elige_wear = 0.016_897_384_f32;
        let parsed = ParsedDemo {
            econ_items: vec![
                ParsedEconItem {
                    steam_id: Some(naf_steam_id),
                    item_def_index: Some(507),
                    paint_kit: Some(570),
                    paint_seed: Some(330),
                    paint_wear_raw: Some(wear.to_bits()),
                    paint_wear: Some(wear),
                    ..ParsedEconItem::default()
                },
                ParsedEconItem {
                    steam_id: Some(elige_steam_id),
                    item_def_index: Some(507),
                    paint_kit: Some(570),
                    paint_seed: Some(80),
                    paint_wear_raw: Some(elige_wear.to_bits()),
                    paint_wear: Some(elige_wear),
                    custom_name: Some("player scoped knife".to_string()),
                    ..ParsedEconItem::default()
                },
            ],
            ..ParsedDemo::default()
        };
        let paints = knife_econ_paint_index(&parsed);

        let naf_row = ParsedPlayerTick {
            steam_id: naf_steam_id,
            item_def_idx: 507,
            active_weapon_paint_seed: Some(330),
            active_weapon_paint_wear: Some(wear),
            active_weapon_item_account_id: u32::try_from(naf_steam_id - STEAM_ID64_BASE).ok(),
            ..sample_row(164)
        };
        let naf_rows = vec![&naf_row];
        let naf_cosmetics = replay_cosmetics_at(
            &naf_rows,
            &naf_rows,
            0,
            None,
            paints.get(&naf_steam_id),
            true,
            false,
        )
        .expect("NAF knife should be recovered from player-scoped econ data");
        let knife = naf_cosmetics.knife.expect("NAF knife");
        assert_eq!(knife.item_def_index, Some(507));
        assert_eq!(knife.paint_kit, 570);
        assert_eq!(knife.seed, 330);
        assert_eq!(knife.wear.to_bits(), wear.to_bits());

        let elige_row = ParsedPlayerTick {
            steam_id: elige_steam_id,
            item_def_idx: 507,
            ..sample_row(164)
        };
        let elige_rows = vec![&elige_row];
        let elige_cosmetics = replay_cosmetics_at(
            &elige_rows,
            &elige_rows,
            0,
            None,
            paints.get(&elige_steam_id),
            true,
            false,
        )
        .expect("player-scoped econ knife should fill unavailable live econ fields");
        let elige_knife = elige_cosmetics.knife.expect("player-scoped econ knife");
        assert_eq!(elige_knife.paint_kit, 570);
        assert_eq!(elige_knife.seed, 80);
        assert_eq!(elige_knife.wear.to_bits(), elige_wear.to_bits());
        assert_eq!(
            elige_knife.custom_name.as_deref(),
            Some("player scoped knife")
        );
    }

    #[test]
    fn invalid_weapon_paint_pair_is_skipped_without_inventory_evidence() {
        let active_false_positive = ParsedPlayerTick {
            item_def_idx: 32,
            inventory_as_ids: vec![32],
            active_weapon_paint_kit: Some(339),
            active_weapon_paint_seed: Some(24),
            active_weapon_paint_wear: Some(0.055_136_383),
            ..sample_row(164)
        };
        let rows = vec![&active_false_positive];

        let cosmetics = replay_cosmetics_at(&rows, &rows, 0, None, None, true, false);

        assert!(cosmetics.is_none());
    }

    #[test]
    fn conflicting_weapon_stickers_only_skip_stickers() {
        let mut parsed = sample_demo();
        parsed.rows = vec![
            active_weapon_identity(ParsedPlayerTick {
                item_def_idx: 7,
                active_weapon_paint_kit: Some(180),
                active_weapon_paint_seed: Some(12),
                active_weapon_paint_wear: Some(0.125),
                active_weapon_stickers: vec![sticker(0, 477, 0.05, 0.1, 0.2)],
                ..sample_row(100)
            }),
            active_weapon_identity(ParsedPlayerTick {
                item_def_idx: 7,
                active_weapon_paint_kit: Some(180),
                active_weapon_paint_seed: Some(12),
                active_weapon_paint_wear: Some(0.125),
                active_weapon_stickers: vec![sticker(0, 478, 0.05, 0.1, 0.2)],
                ..sample_row(164)
            }),
        ];

        let (_directory, report) = export_sample_with_stickers(parsed);
        let weapon = &report.manifest.files[0]
            .cosmetics
            .as_ref()
            .expect("expected cosmetic evidence")
            .weapons[0];

        assert_eq!(weapon.paint_kit, 180);
        assert!(weapon.stickers.is_empty());
    }

    #[test]
    fn invalid_weapon_stickers_are_skipped() {
        let mut parsed = sample_demo();
        parsed.rows = vec![
            active_weapon_identity(ParsedPlayerTick {
                item_def_idx: 7,
                active_weapon_paint_kit: Some(180),
                active_weapon_paint_seed: Some(12),
                active_weapon_paint_wear: Some(0.125),
                active_weapon_stickers: vec![
                    sticker(0, 477, 0.05, 0.1, 0.2),
                    sticker(0, 478, 0.05, 0.1, 0.2),
                ],
                ..sample_row(100)
            }),
            active_weapon_identity(ParsedPlayerTick {
                item_def_idx: 7,
                active_weapon_paint_kit: Some(180),
                active_weapon_paint_seed: Some(12),
                active_weapon_paint_wear: Some(0.125),
                active_weapon_stickers: vec![sticker(5, 477, f32::NAN, 0.1, 0.2)],
                ..sample_row(164)
            }),
        ];

        let (_directory, report) = export_sample_with_stickers(parsed);
        let weapon = &report.manifest.files[0]
            .cosmetics
            .as_ref()
            .expect("expected cosmetic evidence")
            .weapons[0];

        assert!(weapon.stickers.is_empty());
    }

    #[test]
    fn missing_weapon_stickers_skip_stickers_only() {
        let mut parsed = sample_demo();
        parsed.rows = vec![
            active_weapon_identity(ParsedPlayerTick {
                item_def_idx: 7,
                active_weapon_paint_kit: Some(180),
                active_weapon_paint_seed: Some(12),
                active_weapon_paint_wear: Some(0.125),
                active_weapon_stickers: vec![sticker(0, 477, 0.05, 0.1, 0.2)],
                ..sample_row(100)
            }),
            active_weapon_identity(ParsedPlayerTick {
                item_def_idx: 7,
                active_weapon_paint_kit: Some(180),
                active_weapon_paint_seed: Some(12),
                active_weapon_paint_wear: Some(0.125),
                active_weapon_stickers: Vec::new(),
                ..sample_row(164)
            }),
        ];

        let (_directory, report) = export_sample_with_stickers(parsed);
        let weapon = &report.manifest.files[0]
            .cosmetics
            .as_ref()
            .expect("expected cosmetic evidence")
            .weapons[0];

        assert_eq!(weapon.paint_kit, 180);
        assert!(weapon.stickers.is_empty());
    }

    #[test]
    fn sticker_only_evidence_does_not_create_weapon_cosmetic() {
        let mut parsed = sample_demo();
        parsed.rows = vec![
            ParsedPlayerTick {
                item_def_idx: 7,
                active_weapon_stickers: vec![sticker(0, 477, 0.05, 0.1, 0.2)],
                ..sample_row(100)
            },
            ParsedPlayerTick {
                item_def_idx: 7,
                active_weapon_stickers: vec![sticker(0, 477, 0.05, 0.1, 0.2)],
                ..sample_row(164)
            },
        ];

        let (_directory, report) = export_sample_with_stickers(parsed);

        assert!(report.manifest.files[0].cosmetics.is_none());
    }

    #[test]
    fn filesystem_export_can_write_to_an_explicit_demo_root() {
        let parsed = sample_demo();
        let temp = tempfile::tempdir().unwrap();
        let explicit_root = temp.path().join(".sample-demo.tmp.test");
        let options = ConvertOptions {
            demo_id: "hifi-demo".to_string(),
            side: Side::Both,
            selected_rounds: Some(BTreeSet::from([1])),
            include_suspicious: true,
            cut_before_bomb_plant: true,
            export_cosmetics: false,
            export_stickers: false,
            export_charms: false,
        };

        let report = export_demo(
            &parsed,
            &analyze_demo(&parsed, AnalysisOptions::default()),
            &options,
            &explicit_root,
            |_| {},
        )
        .unwrap();

        assert_eq!(report.root, explicit_root);
        assert_eq!(report.manifest_path, report.root.join(ARCHIVE_FILE_NAME));
        assert!(report.manifest_path.exists());
        assert!(crate::archive::Archive::open(&report.manifest_path)
            .unwrap()
            .entries()
            .contains_key("conversion.log"));
        assert_eq!(fs::read_dir(&report.root).unwrap().count(), 1);
    }

    #[test]
    fn explicit_root_export_reports_every_artifact_write_failure() {
        let parsed = sample_demo();
        let options = ConvertOptions {
            demo_id: "hifi-demo".to_string(),
            side: Side::Both,
            selected_rounds: Some(BTreeSet::from([1])),
            include_suspicious: true,
            cut_before_bomb_plant: true,
            export_cosmetics: false,
            export_stickers: false,
            export_charms: false,
        };
        let (_directory, _report) = export_to_temp(&parsed, &options).unwrap();
        for path in [ARCHIVE_FILE_NAME] {
            let temp = tempfile::tempdir().unwrap();
            let staging_root = temp.path().join(".sample-demo.tmp.test");
            fs::create_dir_all(staging_root.join(path)).unwrap();

            let result = export_demo(
                &parsed,
                &analyze_demo(&parsed, AnalysisOptions::default()),
                &options,
                &staging_root,
                |_| {},
            );

            assert!(
                result.is_err(),
                "expected write failure for artifact {}",
                path
            );
        }
    }

    #[test]
    fn export_progress_reports_ordered_round_and_player_events() {
        let parsed = sample_demo();
        let options = ConvertOptions {
            demo_id: "hifi-demo".to_string(),
            side: Side::Both,
            selected_rounds: Some(BTreeSet::from([1])),
            include_suspicious: true,
            cut_before_bomb_plant: true,
            export_cosmetics: false,
            export_stickers: false,
            export_charms: false,
        };
        let mut events = Vec::new();

        let directory = tempfile::tempdir().unwrap();
        let analysis = analyze_demo(&parsed, AnalysisOptions::default());
        let report = export_demo(&parsed, &analysis, &options, directory.path(), |event| {
            events.push(event);
        })
        .unwrap();

        assert_eq!(report.files_written, 1);
        assert!(matches!(
            events.first(),
            Some(ConversionProgress::AnalysisFinished {
                selected_rounds: 1,
                estimated_files: 1,
                ..
            })
        ));
        assert!(events
            .iter()
            .any(|event| matches!(event, ConversionProgress::RoundStarted { round: 1, .. })));
        assert!(events.iter().any(|event| matches!(
            event,
            ConversionProgress::PlayerWritten {
                round: 1,
                steam_id: 76561198000000001,
                ..
            }
        )));
        assert!(matches!(
            events.last(),
            Some(ConversionProgress::Finished {
                files_written: 1,
                ..
            })
        ));
    }

    #[test]
    fn export_progress_reports_round_skip_reason() {
        let parsed = sample_demo();
        let options = ConvertOptions {
            demo_id: "hifi-demo".to_string(),
            side: Side::Both,
            selected_rounds: Some(BTreeSet::from([2])),
            include_suspicious: true,
            cut_before_bomb_plant: true,
            export_cosmetics: false,
            export_stickers: false,
            export_charms: false,
        };
        let mut events = Vec::new();

        let directory = tempfile::tempdir().unwrap();
        let analysis = analyze_demo(&parsed, AnalysisOptions::default());
        let report = export_demo(&parsed, &analysis, &options, directory.path(), |event| {
            events.push(event);
        })
        .unwrap();

        assert_eq!(report.files_written, 0);
        assert!(events.iter().any(|event| matches!(
            event,
            ConversionProgress::RoundSkipped { round: 1, reason }
                if reason == "not selected"
        )));
        assert!(
            String::from_utf8(read_export_resource(&report, "conversion.log"))
                .unwrap()
                .contains("skip round 1: not selected")
        );
    }

    #[test]
    #[ignore = "requires DTR_TEST_DEMO pointing to a local match demo"]
    fn real_demo_exports_and_validates() {
        use crate::demo_series::{read_demo_source_with_options, resolve_demo_source};
        let input = std::env::var_os("DTR_TEST_DEMO").expect("DTR_TEST_DEMO");
        let source = resolve_demo_source(Path::new(&input)).unwrap();
        let parsed = read_demo_source_with_options(&source, Default::default()).unwrap();
        let analysis = analyze_demo(&parsed, AnalysisOptions::default());
        let options = ConvertOptions {
            demo_id: "fixture".into(),
            side: Side::Both,
            selected_rounds: None,
            include_suspicious: false,
            cut_before_bomb_plant: false,
            export_cosmetics: false,
            export_stickers: false,
            export_charms: false,
        };
        let directory = tempfile::tempdir().unwrap();
        let report = export_demo(&parsed, &analysis, &options, directory.path(), |_| {}).unwrap();
        assert!(report.files_written >= 9);
        assert_eq!(
            crate::validate::validate_dtr_path(&report.manifest_path).unwrap(),
            report.manifest.files.len()
        );
    }

    #[test]
    fn disconnect_without_a_terminal_snapshot_stops_at_last_live_tick() {
        let live = sample_row(100);
        let mut gone = sample_row(101);
        gone.is_alive = false;
        gone.velocity[2] = f32::NAN;
        let players = recording_rows(&[&live, &gone], 100, 100, 101, Side::Both);
        let ticks: Vec<_> = players[&live.steam_id].iter().map(|r| r.tick).collect();
        assert_eq!(ticks, [100]);
    }

    #[test]
    fn inferred_buttons_are_written_on_post_ticks_with_release_edges() {
        let mut demo = sample_demo();
        let id = demo.rows[0].steam_id;
        for row in &mut demo.rows {
            row.buttons = 0;
            row.buttonstate1 = 0;
            row.buttonstates_present = false;
        }
        demo.inferred_buttons.insert((id, 102), 1);
        let (_dir, report) = export_sample(demo);
        let rec = rec_for_steam(&report, id);
        let actions: Vec<_> = rec
            .command_frames
            .iter()
            .enumerate()
            .filter(|(_, c)| c.fields & crate::model::COMMAND_FIELD_BUTTONS != 0)
            .map(|(i, c)| (i, c.buttons, c.buttons1))
            .collect();
        assert_eq!(actions, [(1, 1, 1), (2, 0, 1)]);
    }

    #[test]
    fn terminal_commands_survive_archive_export_exactly_once() {
        for raw_round_at_end in [1, 2] {
            let mut parsed = sample_demo();
            parsed.rows.clear();
            for steam_id in 1..=10 {
                for tick in 100..=200 {
                    let mut row = sample_row(tick);
                    row.steam_id = steam_id;
                    row.team_num = if steam_id <= 5 { 2 } else { 3 };
                    row.is_alive = steam_id != 2 || tick < 150;
                    row.round_in_progress = tick < 200;
                    if tick == 200 {
                        row.round = raw_round_at_end;
                    }
                    row.buttonstate1 =
                        u64::from((steam_id == 1 && tick == 200) || (steam_id == 2 && tick >= 150));
                    row.buttons = row.buttonstate1;
                    parsed.rows.push(row);
                }
            }
            parsed.events.push(ParsedGameEvent {
                tick: 200,
                name: "round_end".into(),
                ..Default::default()
            });
            parsed.projectiles.push(ParsedProjectile {
                tick: 200,
                steam_id: 1,
                weapon_def_index: 44,
                ..Default::default()
            });
            let (_directory, report) = export_sample(parsed);
            assert_eq!(report.manifest.rounds[0].end_tick, 200);
            for (id, length) in [(1, 100), (2, 50)] {
                let rec = rec_for_steam(&report, id);
                assert_eq!(rec.command_frames.len(), length);
                assert_eq!(
                    rec.command_frames
                        .iter()
                        .filter(|c| c.buttons & 1 != 0)
                        .count(),
                    1
                );
                assert_eq!(rec.command_frames[length - 1].buttons & 1, 1);
                if id == 1 {
                    assert_eq!(rec.projectiles.len(), 1);
                    assert_eq!(rec.projectiles[0].tick_index, 99);
                }
            }
        }
    }

    #[test]
    fn export_rejects_non_consecutive_player_ticks() {
        let mut parsed = sample_demo();
        parsed.rows = vec![sample_row(100), sample_row(102)];

        let error = export_to_temp(
            &parsed,
            &ConvertOptions {
                demo_id: "hifi-demo".to_string(),
                side: Side::Both,
                selected_rounds: Some(BTreeSet::from([1])),
                include_suspicious: true,
                cut_before_bomb_plant: true,
                export_cosmetics: false,
                export_stickers: false,
                export_charms: false,
            },
        )
        .unwrap_err();

        assert!(error.to_string().contains("100 -> 102 (expected 101)"));
    }

    #[test]
    fn freeze_side_switch_exports_only_live_roster_and_matching_scoreboard() {
        let mut parsed = sample_demo();
        parsed.rows.clear();
        for (steam_id, switch_tick, live_side, name) in [(1, 50, 2, "alpha"), (2, 60, 3, "bravo")] {
            for tick in 20..=228 {
                let mut row = if tick < 100 {
                    freeze_row(tick)
                } else {
                    sample_row(tick)
                };
                row.round = 0;
                row.steam_id = steam_id;
                row.name = name.into();
                row.team_num = if tick < switch_tick {
                    5 - live_side
                } else {
                    live_side
                };
                row.team_clan_name = Some(name.into());
                row.team_rounds_total = Some(0);
                row.origin = [row.team_num as f32, 0.0, 0.0];
                row.item_def_idx = if row.team_num == 2 { 4 } else { 61 };
                row.inventory_as_ids = vec![row.item_def_idx];
                parsed.rows.push(row);
            }
        }
        for side in [Side::Both, Side::T, Side::Ct] {
            let (_directory, report) = export_to_temp(
                &parsed,
                &ConvertOptions {
                    demo_id: "hifi-demo".to_string(),
                    side,
                    selected_rounds: Some(BTreeSet::from([0])),
                    include_suspicious: true,
                    cut_before_bomb_plant: false,
                    export_cosmetics: false,
                    export_stickers: false,
                    export_charms: false,
                },
            )
            .unwrap();
            let round = &report.manifest.rounds[0];
            assert_eq!(round.recording_start_tick, 60);
            assert_eq!(round.start_tick, 100);
            assert_eq!(round.freeze_preroll_ticks, 40);
            let scoreboard = round.scoreboard.as_ref().unwrap();
            assert_eq!(scoreboard.t_team_name.as_deref(), Some("alpha"));
            assert_eq!(scoreboard.ct_team_name.as_deref(), Some("bravo"));
            assert_eq!(
                report.manifest.files.len(),
                if side == Side::Both { 2 } else { 1 }
            );
            for file in &report.manifest.files {
                let expected_side = if file.steam_id == 1 { 2 } else { 3 };
                assert!(side.matches_team(expected_side));
                assert_eq!(file.side, Side::team_dir(expected_side));
                assert!(file.path.contains(&format!("/{}/", file.side)));
                assert_eq!(file.play_start_tick_index, 40);
                let rec = rec_for_steam(&report, file.steam_id);
                assert_eq!(rec.header.side, expected_side);
                assert_eq!(rec.header.play_start_tick_index, 40);
                assert_eq!(rec.ticks.len(), 168);
                assert!(rec
                    .ticks
                    .iter()
                    .all(|tick| tick.pre.origin[0] == expected_side as f32));
                assert_eq!(
                    file.loadout.weapon_def_indices,
                    vec![if expected_side == 2 { 4 } else { 61 }]
                );
            }
        }
    }

    #[test]
    fn freeze_preroll_uses_only_the_contiguous_suffix_before_live_start() {
        let mut rows = Vec::new();
        for tick in 100..=199 {
            rows.push(freeze_row(tick));
        }
        for tick in 400..600 {
            rows.push(freeze_row(tick));
        }
        rows.push(sample_row(600));
        let row_refs = rows.iter().collect::<Vec<_>>();

        assert_eq!(recording_start_tick_for_round(&row_refs, 64.0, 600), 400);
    }

    #[test]
    fn freeze_preroll_keeps_its_internal_safety_cap() {
        let cap_ticks = seconds_to_ticks(MAX_FREEZE_PREROLL_SECONDS, 64.0);
        let mut rows = (-cap_ticks - 10..0).map(freeze_row).collect::<Vec<_>>();
        rows.push(sample_row(0));
        let row_refs = rows.iter().collect::<Vec<_>>();

        assert_eq!(
            recording_start_tick_for_round(&row_refs, 64.0, 0),
            -cap_ticks
        );
    }

    #[test]
    fn export_keeps_freeze_tail_after_a_freeze_only_player_leaves() {
        let mut parsed = sample_demo();
        parsed.rows = (60..100).map(freeze_row).collect();
        parsed.rows.extend((60..80).map(|tick| ParsedPlayerTick {
            steam_id: 76561198000000002,
            ..freeze_row(tick)
        }));
        parsed.rows.extend((100..=164).map(sample_row));

        let (_directory, report) = export_to_temp(
            &parsed,
            &ConvertOptions {
                demo_id: "hifi-demo".to_string(),
                side: Side::Both,
                selected_rounds: Some(BTreeSet::from([1])),
                include_suspicious: true,
                cut_before_bomb_plant: true,
                export_cosmetics: false,
                export_stickers: false,
                export_charms: false,
            },
        )
        .unwrap();

        assert_eq!(report.manifest.rounds[0].recording_start_tick, 80);
        assert_eq!(report.manifest.rounds[0].freeze_preroll_ticks, 20);
        assert_eq!(report.manifest.files.len(), 1);
        assert_ne!(report.manifest.files[0].steam_id, 76561198000000002);
        assert_eq!(report.manifest.files[0].play_start_tick_index, 20);
        let rec = read_export_record(&report, &report.manifest.files[0].path).unwrap();
        assert_eq!(rec.header.play_start_tick_index, 20);
        assert_eq!(rec.ticks[0].pre.origin[0], 80.0);
    }

    #[test]
    fn export_ignores_disconnected_freeze_rows_before_pause_tail() {
        let mut parsed = sample_demo();
        parsed.rows = vec![
            freeze_row(-1_000),
            freeze_row(60),
            sample_row(100),
            sample_row(164),
        ];
        densify_test_demo_rows(&mut parsed);

        let (_directory, report) = export_to_temp(
            &parsed,
            &ConvertOptions {
                demo_id: "hifi-demo".to_string(),
                side: Side::Both,
                selected_rounds: Some(BTreeSet::from([1])),
                include_suspicious: true,
                cut_before_bomb_plant: true,
                export_cosmetics: false,
                export_stickers: false,
                export_charms: false,
            },
        )
        .unwrap();

        assert_eq!(report.manifest.rounds[0].recording_start_tick, 60);
        assert_eq!(report.manifest.rounds[0].freeze_preroll_ticks, 40);
        assert_eq!(report.manifest.files[0].play_start_tick_index, 40);

        let rec = read_export_record(&report, &report.manifest.files[0].path).unwrap();
        assert_eq!(rec.ticks[0].pre.origin[0], 60.0);
    }

    #[test]
    fn planted_c4_retains_owner_and_demo_tick() {
        let steam_id = 76561198000000001;
        let mut parsed = sample_demo();
        parsed.rows = vec![
            row_with_inventory(100, steam_id, "alpha", vec![7, 49]),
            row_with_inventory(128, steam_id, "alpha", vec![7]),
        ];
        parsed.events = vec![ParsedGameEvent {
            tick: 124,
            name: "bomb_planted".to_string(),
            user_steam_id: Some(steam_id),
            ..ParsedGameEvent::default()
        }];
        let rec = rec_for_steam(&export_sample(parsed).1, steam_id);
        let planted = rec
            .high_fidelity
            .events
            .iter()
            .find(|event| event.kind == ReplayHifiEventKind::BombPlanted)
            .unwrap();
        assert_eq!(planted.actor_steam_id, Some(steam_id));
        assert_eq!(planted.tick, 124);
        assert_eq!(planted.tick_index, 24);
    }

    #[test]
    fn initial_c4_owner_is_recorded_from_first_visible_inventory() {
        let owner = 76561198000000002;
        let other = 76561198000000003;
        let mut parsed = sample_demo();
        parsed.rows = vec![
            row_with_inventory(100, owner, "owner", vec![7, 49]),
            row_with_inventory(164, owner, "owner", vec![7, 49]),
            row_with_inventory(100, other, "other", vec![7]),
            row_with_inventory(164, other, "other", vec![7]),
        ];

        let owner_rec = rec_for_steam(&export_sample(parsed.clone()).1, owner);
        let other_rec = rec_for_steam(&export_sample(parsed).1, other);

        assert!(owner_rec
            .high_fidelity
            .events
            .iter()
            .any(|event| event.kind == ReplayHifiEventKind::BombInitialOwner
                && event.actor_steam_id == Some(owner)));
        assert!(other_rec
            .high_fidelity
            .events
            .iter()
            .all(|event| event.kind != ReplayHifiEventKind::BombInitialOwner));
    }

    #[test]
    fn initial_c4_owner_falls_back_to_first_bomb_event_actor() {
        let owner = 76561198000000002;
        let mut parsed = sample_demo();
        parsed.rows = vec![
            row_with_inventory(100, owner, "owner", vec![7]),
            row_with_inventory(164, owner, "owner", vec![7]),
        ];
        parsed.events = vec![ParsedGameEvent {
            tick: 120,
            name: "bomb_pickup".to_string(),
            user_steam_id: Some(owner),
            ..ParsedGameEvent::default()
        }];

        let rec = rec_for_steam(&export_sample(parsed).1, owner);

        assert!(rec
            .high_fidelity
            .events
            .iter()
            .any(|event| event.kind == ReplayHifiEventKind::BombInitialOwner
                && event.actor_steam_id == Some(owner)));
    }

    #[test]
    fn inventory_snapshots_are_written_only_when_inventory_changes() {
        let steam_id = 76561198000000001;
        let mut parsed = sample_demo();
        parsed.rows = vec![
            row_with_inventory(100, steam_id, "alpha", vec![7]),
            row_with_inventory(110, steam_id, "alpha", vec![7]),
            row_with_inventory(120, steam_id, "alpha", vec![7, 45]),
            // A post-state-only acquisition must not be moved into the preceding tick.
            row_with_inventory(121, steam_id, "alpha", vec![7, 45, 44]),
        ];

        let rec = rec_for_steam(&export_sample(parsed).1, steam_id);

        assert_eq!(rec.high_fidelity.inventory_snapshots.len(), 2);
        assert_eq!(rec.high_fidelity.inventory_snapshots[0].tick, 100);
        assert_eq!(rec.high_fidelity.inventory_snapshots[1].tick, 120);
        assert_eq!(
            rec.high_fidelity.inventory_snapshots[1].weapon_def_counts,
            vec![
                ReplayInventoryItemCount {
                    weapon_def_index: 7,
                    count: 1,
                    acquired: false,
                },
                ReplayInventoryItemCount {
                    weapon_def_index: 45,
                    count: 1,
                    acquired: true,
                },
            ]
        );
    }

    #[test]
    fn inventory_snapshots_preserve_gear_only_purchases_and_damage() {
        let steam_id = 76561198000000001;
        let mut parsed = sample_demo();
        parsed.rows = vec![
            ParsedPlayerTick {
                armor_value: 0,
                has_helmet: false,
                ..row_with_inventory(100, steam_id, "alpha", vec![7])
            },
            ParsedPlayerTick {
                armor_value: 100,
                has_helmet: true,
                ..row_with_inventory(110, steam_id, "alpha", vec![7])
            },
            ParsedPlayerTick {
                armor_value: 100,
                has_helmet: true,
                has_defuser: true,
                ..row_with_inventory(120, steam_id, "alpha", vec![7])
            },
            ParsedPlayerTick {
                armor_value: 60,
                has_helmet: true,
                has_defuser: true,
                ..row_with_inventory(130, steam_id, "alpha", vec![7])
            },
        ];
        let mut end = parsed.rows.last().unwrap().clone();
        end.tick += 1;
        parsed.rows.push(end);
        let rec = rec_for_steam(&export_sample(parsed).1, steam_id);
        let snapshots = &rec.high_fidelity.inventory_snapshots;
        assert_eq!(snapshots.len(), 4);
        assert_eq!(snapshots[1].tick, 110);
        assert!(snapshots[1].has_helmet);
        assert!(snapshots[2].has_defuser);
        assert_eq!(snapshots[3].armor_value, 60);
        assert_eq!(
            snapshots
                .iter()
                .map(|s| s.gear_acquired)
                .collect::<Vec<_>>(),
            vec![0, 3, 4, 0]
        );
        assert!(snapshots[0].weapon_def_counts[0].acquired);
        assert!(snapshots[1..]
            .iter()
            .all(|s| !s.weapon_def_counts[0].acquired));
    }

    #[test]
    fn round_start_balance_uses_first_live_row_with_evidence() {
        let steam_id = 76561198000000001;
        let mut parsed = sample_demo();
        parsed.rows = vec![
            ParsedPlayerTick {
                account_balance: Some(5_250),
                ..row_with_inventory(100, steam_id, "alpha", vec![7])
            },
            ParsedPlayerTick {
                account_balance: Some(8_500),
                ..row_with_inventory(164, steam_id, "alpha", vec![7])
            },
        ];

        let rec = rec_for_steam(&export_sample(parsed).1, steam_id);

        assert_eq!(
            rec.high_fidelity.schema_version,
            crate::model::HIGH_FIDELITY_SCHEMA_VERSION
        );
        assert_eq!(rec.high_fidelity.round_start_balance, Some(5_250));
    }

    #[test]
    fn round_start_balance_does_not_fall_forward_from_missing_live_evidence() {
        let steam_id = 76561198000000001;
        let mut parsed = sample_demo();
        parsed.rows = vec![
            row_with_inventory(100, steam_id, "alpha", vec![7]),
            ParsedPlayerTick {
                account_balance: Some(8_500),
                ..row_with_inventory(164, steam_id, "alpha", vec![7])
            },
        ];

        let rec = rec_for_steam(&export_sample(parsed).1, steam_id);

        assert_eq!(rec.high_fidelity.round_start_balance, None);
    }

    fn sticker(
        slot: u8,
        sticker_id: u32,
        wear: f32,
        offset_x: f32,
        offset_y: f32,
    ) -> ParsedWeaponSticker {
        ParsedWeaponSticker {
            slot,
            sticker_id,
            wear,
            offset_x,
            offset_y,
            scale: None,
            rotation: None,
        }
    }

    fn sticker_with_transform(
        slot: u8,
        sticker_id: u32,
        wear: f32,
        offset_x: f32,
        offset_y: f32,
        scale: f32,
        rotation: f32,
    ) -> ParsedWeaponSticker {
        ParsedWeaponSticker {
            slot,
            sticker_id,
            wear,
            offset_x,
            offset_y,
            scale: Some(scale),
            rotation: Some(rotation),
        }
    }

    fn charm_weapon_row(tick: i32, include_optional: bool) -> ParsedPlayerTick {
        let mut attributes = vec![
            charm_int_attribute(KEYCHAIN_SLOT_0_ID_ATTR, 37),
            charm_float_attribute(KEYCHAIN_SLOT_0_OFFSET_X_ATTR, -1.25),
            charm_float_attribute(KEYCHAIN_SLOT_0_OFFSET_Y_ATTR, 0.5),
            charm_float_attribute(KEYCHAIN_SLOT_0_OFFSET_Z_ATTR, 2.75),
        ];
        if include_optional {
            attributes.push(charm_int_attribute(KEYCHAIN_SLOT_0_SEED_ATTR, 12345));
            attributes.push(charm_int_attribute(KEYCHAIN_SLOT_0_STICKER_ATTR, 68));
        }

        ParsedPlayerTick {
            item_def_idx: 7,
            inventory_as_ids: vec![7],
            inventory_weapon_cosmetics: vec![inventory_weapon_cosmetic_with_attributes(
                7,
                180,
                12,
                0.125,
                None,
                Vec::new(),
                attributes,
            )]
            .into(),
            ..sample_row(tick)
        }
    }

    fn inventory_weapon_cosmetic(
        item_def_index: i32,
        paint_kit: u32,
        paint_seed: u32,
        paint_wear: f32,
        custom_name: Option<&str>,
        stickers: Vec<ParsedWeaponSticker>,
    ) -> ParsedInventoryWeaponCosmetic {
        inventory_weapon_cosmetic_with_attributes(
            item_def_index,
            paint_kit,
            paint_seed,
            paint_wear,
            custom_name,
            stickers,
            Vec::new(),
        )
    }

    fn inventory_weapon_cosmetic_with_attributes(
        item_def_index: i32,
        paint_kit: u32,
        paint_seed: u32,
        paint_wear: f32,
        custom_name: Option<&str>,
        stickers: Vec<ParsedWeaponSticker>,
        attributes: Vec<crate::model::ParsedInventoryWeaponAttribute>,
    ) -> ParsedInventoryWeaponCosmetic {
        ParsedInventoryWeaponCosmetic {
            item_def_index,
            item_id_high: Some(29),
            item_id_low: Some(u32::try_from(item_def_index).unwrap_or_default()),
            item_account_id: Some(29164525),
            original_owner_xuid: None,
            paint_kit,
            paint_seed,
            paint_wear,
            entity_quality: None,
            stattrak_counter: None,
            attributes,
            custom_name: custom_name.map(str::to_string),
            stickers,
        }
    }

    fn stattrak_count_attribute(count: u32) -> crate::model::ParsedInventoryWeaponAttribute {
        crate::model::ParsedInventoryWeaponAttribute {
            definition_index: 80,
            raw_value: f32::from_bits(count),
            raw_value_bits: count,
        }
    }

    fn charm_int_attribute(
        definition_index: u32,
        value: u32,
    ) -> crate::model::ParsedInventoryWeaponAttribute {
        crate::model::ParsedInventoryWeaponAttribute {
            definition_index,
            raw_value: f32::from_bits(value),
            raw_value_bits: value,
        }
    }

    fn charm_float_attribute(
        definition_index: u32,
        value: f32,
    ) -> crate::model::ParsedInventoryWeaponAttribute {
        crate::model::ParsedInventoryWeaponAttribute {
            definition_index,
            raw_value: value,
            raw_value_bits: value.to_bits(),
        }
    }

    fn export_sample(parsed: ParsedDemo) -> (tempfile::TempDir, ConversionReport) {
        export_sample_with_options(parsed, false, false, false)
    }

    fn export_sample_with_cosmetics(parsed: ParsedDemo) -> (tempfile::TempDir, ConversionReport) {
        export_sample_with_options(parsed, true, false, false)
    }

    fn export_sample_with_stickers(parsed: ParsedDemo) -> (tempfile::TempDir, ConversionReport) {
        export_sample_with_options(parsed, true, true, false)
    }

    fn export_sample_with_charms(parsed: ParsedDemo) -> (tempfile::TempDir, ConversionReport) {
        export_sample_with_options(parsed, true, false, true)
    }

    fn active_weapon_identity(mut row: ParsedPlayerTick) -> ParsedPlayerTick {
        row.active_weapon_item_account_id = Some(29164525);
        row.active_weapon_item_id = Some((8_u64 << 32) | 9);
        row.active_weapon_original_owner_steam_id = Some(row.steam_id);
        row
    }

    fn export_sample_with_options(
        mut parsed: ParsedDemo,
        export_cosmetics: bool,
        export_stickers: bool,
        export_charms: bool,
    ) -> (tempfile::TempDir, ConversionReport) {
        densify_test_demo_rows(&mut parsed);
        export_to_temp(
            &parsed,
            &ConvertOptions {
                demo_id: "hifi-demo".to_string(),
                side: Side::Both,
                selected_rounds: Some(BTreeSet::from([1])),
                include_suspicious: true,
                cut_before_bomb_plant: false,
                export_cosmetics,
                export_stickers,
                export_charms,
            },
        )
        .unwrap()
    }

    fn export_to_temp(
        parsed: &ParsedDemo,
        options: &ConvertOptions,
    ) -> Result<(tempfile::TempDir, ConversionReport)> {
        let directory = tempfile::tempdir().unwrap();
        let analysis = analyze_demo(parsed, AnalysisOptions::default());
        let report = export_demo(parsed, &analysis, options, directory.path(), |_| {})?;
        Ok((directory, report))
    }

    fn rec_for_steam(report: &ConversionReport, steam_id: u64) -> Cs2Rec {
        let file = report
            .manifest
            .files
            .iter()
            .find(|file| file.steam_id == steam_id)
            .unwrap();
        read_export_record(&report, &file.path).unwrap()
    }

    fn sample_demo() -> ParsedDemo {
        let mut parsed = ParsedDemo {
            inferred_buttons: Default::default(),
            source_states: Default::default(),
            path: "<demo.dem>".to_string(),
            stem: "demo".to_string(),
            demo_sha256: "00".repeat(32),
            map: "de_mirage".to_string(),
            demo_patch_version: None,
            demo_version_name: None,
            server_name: None,
            server_info_host_name: None,
            playback_time_seconds: None,
            tick_rate: 64.0,
            round_freeze_end_ticks: Vec::new(),
            bomb_beginplant_ticks: Vec::new(),
            bomb_planted_ticks: Vec::new(),
            rows: vec![sample_row(100), sample_row(164)],
            projectiles: Vec::new(),
            voice_frames: Vec::new(),
            events: Vec::new(),
            server_convars: Vec::new(),
            avatar_overrides: Vec::new(),
            econ_items: Vec::new(),
            weapon_purchases: Vec::new(),
        };
        densify_test_demo_rows(&mut parsed);
        parsed
    }

    fn densify_test_demo_rows(parsed: &mut ParsedDemo) {
        let mut players = BTreeMap::<(u32, u64), Vec<ParsedPlayerTick>>::new();
        for row in std::mem::take(&mut parsed.rows) {
            players
                .entry((row.round, row.steam_id))
                .or_default()
                .push(row);
        }

        for rows in players.values_mut() {
            rows.sort_by_key(|row| row.tick);
        }

        parsed.rows = players
            .into_values()
            .flat_map(|rows| {
                let mut dense: Vec<ParsedPlayerTick> = Vec::new();
                for row in rows {
                    if let Some(previous) = dense.last().cloned() {
                        let gap = i64::from(row.tick) - i64::from(previous.tick);
                        if gap > 1 && gap <= 256 {
                            for tick in previous.tick.saturating_add(1)..row.tick {
                                let mut filler = previous.clone();
                                filler.tick = tick;
                                filler.game_time = Some(tick as f32 / parsed.tick_rate);
                                dense.push(filler);
                            }
                        }
                    }
                    dense.push(row);
                }
                dense
            })
            .collect();
    }

    fn row_with_inventory(
        tick: i32,
        steam_id: u64,
        name: &str,
        inventory_as_ids: Vec<i32>,
    ) -> ParsedPlayerTick {
        ParsedPlayerTick {
            steam_id,
            name: name.into(),
            inventory_as_ids,
            item_def_idx: 7,
            ..sample_row(tick)
        }
    }

    fn sample_row(tick: i32) -> ParsedPlayerTick {
        ParsedPlayerTick {
            source_state_index: None,
            tick,
            steam_id: 76561198000000001,
            name: "alpha".into(),
            team_num: 2,
            is_alive: true,
            round: 1,
            round_in_progress: true,
            is_freeze_period: false,
            game_time: Some(tick as f32 / 64.0),
            origin: [tick as f32, 1.0, 2.0],
            velocity: [1.0, 0.0, 0.0],
            pitch: 3.0,
            yaw: 4.0,
            sensitivity_angles: None,
            buttons: 1,
            buttonstates_present: true,
            buttonstate1: 1,
            buttonstate2: 0,
            buttonstate3: 0,
            usercmd_forward_move: None,
            usercmd_left_move: None,
            usercmd_up_move: None,
            usercmd_pitch: None,
            usercmd_yaw: None,
            usercmd_roll: None,
            usercmd_mouse_dx: None,
            usercmd_mouse_dy: None,
            usercmd_weapon_select: None,
            usercmd_left_hand_desired: None,
            usercmd_client_tick: None,
            usercmd_attack1_start_history_index: -1,
            usercmd_attack2_start_history_index: -1,
            has_input_history: false,
            item_def_idx: 7,
            inventory_as_ids: vec![7],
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
            armor_value: 100,
            has_helmet: true,
            has_defuser: false,
            round_start_equip_value: 2_700,
            equipment_value_total: 2_700,
            money_saved_total: 800,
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

    fn freeze_row(tick: i32) -> ParsedPlayerTick {
        ParsedPlayerTick {
            round_in_progress: false,
            is_freeze_period: true,
            ..sample_row(tick)
        }
    }
}
