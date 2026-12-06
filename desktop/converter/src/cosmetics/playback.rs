/*---------------------------------------------------------------------------------------------
 * Copyright (c) 2026 unicbm. All rights reserved.
 * Licensed under the GNU Affero General Public License v3.0 only.
 * See LICENSE in the project root for license information.
 *--------------------------------------------------------------------------------------------*/

//! Round-scoped replay selection. A known start inventory (even unpainted)
//! takes precedence over later observations; active weapons are a fallback.

use super::*;
use crate::inspect_link::{item_inspect, weapon_inspect};
use crate::model::{
    ReplayAgentCosmetic, ReplayCosmetics, ReplayItemCosmetic, ReplayScoreboardFlair,
};

pub(crate) fn replay_cosmetics_at(
    rows: &[&ParsedPlayerTick],
    cosmetic_rows: &[&ParsedPlayerTick],
    play_start_tick_index: u32,
    econ_glove_seeds: Option<&EconGloveSeedMap>,
    econ_knife_paints: Option<&EconKnifePaintMap>,
    export_stickers: bool,
    export_charms: bool,
) -> Option<ReplayCosmetics> {
    let play_start = (play_start_tick_index as usize).min(rows.len().saturating_sub(1));
    let active_rows = rows.get(play_start..).unwrap_or(rows);
    // Some(empty) is authoritative: an unpainted start inventory must suppress
    // later pickups. Only absent inventory evidence permits the active fallback.
    let start = live_start_inventory_cosmetic_row(rows, play_start_tick_index);
    let inventory_weapons = start
        .map(|row| {
            inventory_weapon_cosmetics_for_row(row, export_stickers, export_charms)
                .unwrap_or_default()
        })
        .or_else(|| {
            round_inventory_weapon_cosmetics(cosmetic_rows, export_stickers, export_charms)
        });
    let mut cosmetics = replay_active_cosmetics(
        active_rows,
        econ_glove_seeds,
        econ_knife_paints,
        export_stickers,
        inventory_weapons.is_none(),
    )
    .unwrap_or_default();
    if let Some(knife) = start.and_then(inventory_knife_cosmetic) {
        cosmetics.knife = Some(knife);
    }
    if let Some(agent) = replay_agent_cosmetic(rows) {
        cosmetics.agent = Some(agent);
    }
    if let Some(weapons) = inventory_weapons {
        cosmetics.weapons = weapons;
    }
    let first_live = active_rows
        .iter()
        .copied()
        .find(|row| row.is_alive && row.steam_id != 0);
    let start_knives: BTreeSet<_> = start
        .or(first_live)
        .into_iter()
        .flat_map(|row| {
            row.inventory_as_ids.iter().copied().chain(
                row.inventory_weapon_cosmetics
                    .iter()
                    .map(|item| item.item_def_index),
            )
        })
        .filter(|def| valid_knife_item_def_index(*def))
        .collect();
    cosmetics.stock_knife = match start_knives.len() {
        1 => start_knives.iter().all(|def| matches!(def, 42 | 59)),
        0 => {
            let mut held = Unique::Missing;
            for row in active_rows.iter().filter(|row| {
                row.is_alive && row.steam_id != 0 && valid_knife_item_def_index(row.item_def_idx)
            }) {
                held.observe(
                    matches!(row.item_def_idx, 42 | 59)
                        && row.active_weapon_paint_kit.unwrap_or_default() == 0,
                );
            }
            held.into_value() == Some(true) && cosmetics.knife.is_none()
        }
        _ => false,
    };
    if cosmetics.stock_knife {
        cosmetics.knife = None;
    }
    cosmetics.stock_weapons = stock_inventory_weapons(start, cosmetic_rows, &cosmetics.weapons);
    cosmetics
        .weapons
        .sort_by_key(|weapon| weapon.weapon_def_index);
    populate_cosmetic_inspect(&mut cosmetics);
    (!cosmetics.is_empty()).then_some(cosmetics)
}

fn populate_cosmetic_inspect(cosmetics: &mut ReplayCosmetics) {
    for weapon in &mut cosmetics.weapons {
        let rarity = weapon_cosmetic_rarity(weapon.weapon_def_index, weapon.paint_kit);
        let inspect = weapon_inspect(weapon, rarity);
        weapon.inspect = inspect;
    }
    if let Some(knife) = cosmetics.knife.as_mut() {
        let inspect = item_inspect(knife, Some(6));
        knife.inspect = inspect;
    }
    if let Some(glove) = cosmetics.glove.as_mut() {
        let inspect = item_inspect(glove, Some(6));
        glove.inspect = inspect;
    }
}

const AGENT_MODEL_FAMILIES: &[&str] = &[
    "ctm_diver",
    "ctm_fbi",
    "ctm_gendarmerie",
    "ctm_gign",
    "ctm_gsg9",
    "ctm_heavy",
    "ctm_idf",
    "ctm_sas",
    "ctm_st6",
    "ctm_swat",
    "tm_anarchist",
    "tm_balkan",
    "tm_jungle_raider",
    "tm_jumpsuit",
    "tm_leet",
    "tm_phoenix_heavy",
    "tm_phoenix",
    "tm_pirate",
    "tm_professional",
    "tm_separatist",
];

fn replay_agent_cosmetic(rows: &[&ParsedPlayerTick]) -> Option<ReplayAgentCosmetic> {
    let mut item_defs = BTreeSet::new();
    let mut names = BTreeSet::new();
    let mut model_paths = BTreeSet::new();

    for row in rows {
        if row.steam_id == 0 {
            continue;
        }
        let Some(item_def) = row.agent_item_def_index.filter(|value| *value != 0) else {
            continue;
        };
        if !valid_agent_item_def_index(item_def) {
            continue;
        }
        let Some(name) = row.agent_skin.as_deref() else {
            continue;
        };
        let Some(model_path) = agent_model_path_from_name(name) else {
            continue;
        };
        item_defs.insert(item_def);
        names.insert(name.to_string());
        model_paths.insert(model_path);
    }

    if item_defs.len() != 1 || model_paths.len() != 1 {
        return None;
    }

    Some(ReplayAgentCosmetic {
        item_def_index: *item_defs.iter().next()?,
        model_path: model_paths.into_iter().next()?,
        name: (names.len() == 1)
            .then(|| names.into_iter().next())
            .flatten(),
    })
}

pub(crate) fn agent_model_path_from_name(name: &str) -> Option<String> {
    let normalized = name.trim().to_ascii_lowercase();
    let stem = normalized.strip_prefix("customplayer_")?;
    if stem == "t_map_based" || stem == "ct_map_based" {
        return None;
    }
    if !stem
        .chars()
        .all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
    {
        return None;
    }

    let family = AGENT_MODEL_FAMILIES
        .iter()
        .filter(|family| stem == **family || stem.starts_with(&format!("{family}_")))
        .max_by_key(|family| family.len())?;
    Some(format!("agents\\models\\{family}\\{stem}.vmdl"))
}

#[derive(Clone, Copy, Debug)]
struct ObservedGloveSpec {
    key: EconGloveKey,
    seed: Option<u32>,
}

fn replay_active_cosmetics(
    rows: &[&ParsedPlayerTick],
    econ_glove_seeds: Option<&EconGloveSeedMap>,
    econ_knife_paints: Option<&EconKnifePaintMap>,
    export_stickers: bool,
    collect_weapons: bool,
) -> Option<ReplayCosmetics> {
    let mut weapons = BTreeMap::<i32, WeaponEvidence>::new();
    let mut knife_specs = BTreeSet::new();
    let mut knife_custom_names = BTreeSet::new();
    let mut glove = None;
    let mut stock_gloves = Unique::Missing;

    for row in rows {
        if !row.is_alive || row.steam_id == 0 {
            continue;
        }

        let raw_def = row.item_def_idx;
        if is_knife_cosmetic_def_index(raw_def) {
            let active_spec = active_knife_paint_spec(row);
            let econ_paint = matching_active_econ_knife_paint(econ_knife_paints, row);
            let econ_spec = econ_paint.as_ref().map(|paint| CosmeticPaintSpec {
                paint_kit: paint.paint_kit,
                seed: paint.seed,
                wear_bits: paint.wear_bits,
            });
            if let Some(spec) = active_spec.or(econ_spec) {
                knife_specs.insert((raw_def, spec));
            }
            if active_cosmetic_owned_by(row) || has_trusted_active_weapon_cosmetic_identity(row) {
                if let Some(name) = active_cosmetic_custom_name(row) {
                    knife_custom_names.insert((raw_def, name));
                }
            }
            if let Some(name) = econ_paint.and_then(|paint| paint.custom_name) {
                knife_custom_names.insert((raw_def, name));
            }
        } else if collect_weapons {
            let def = normalize_weapon_def_index(raw_def);
            if is_weapon_cosmetic_def_index(def) && has_trusted_active_weapon_cosmetic_identity(row)
            {
                let evidence = weapons.entry(def).or_default();
                if let Some(spec) = cosmetic_paint_spec(
                    row.active_weapon_paint_kit,
                    row.active_weapon_paint_seed,
                    row.active_weapon_paint_wear,
                )
                .filter(|spec| valid_weapon_cosmetic_paint(def, spec.paint_kit))
                {
                    evidence.paint.observe(spec);
                }
                evidence
                    .name
                    .observe_option(active_cosmetic_custom_name(row));
                evidence.owner.observe_option(
                    row.active_weapon_original_owner_steam_id
                        .filter(|v| *v != 0),
                );
                evidence
                    .account
                    .observe_option(row.active_weapon_item_account_id.filter(|v| *v > 1));
                evidence
                    .item_id
                    .observe_option(row.active_weapon_item_id.filter(|v| *v != 0));
                if export_stickers {
                    match active_cosmetic_sticker_set(row) {
                        Some(stickers) => evidence.stickers.observe(stickers),
                        // Active-weapon evidence requires every observation to
                        // contain the same attachment set; absence is not proof.
                        None => evidence.stickers = Unique::Conflict,
                    }
                }
            }
        }

        if row.glove_paint_kit.is_some_and(|kit| kit != 0)
            || row.glove_paint_seed.is_some_and(|seed| seed != 0)
            || row
                .glove_paint_wear
                .is_some_and(|wear| !matches!(wear, 0.0 | -1.0))
        {
            stock_gloves.observe(false);
        } else if let Some(def) = row.glove_item_def_index {
            stock_gloves.observe(matches!(def, 0 | 5028 | 5029));
        }
        if glove.is_none_or(|spec: ObservedGloveSpec| spec.seed.is_none()) {
            if let Some(candidate) = observed_glove_spec(row, econ_glove_seeds) {
                match &mut glove {
                    None => glove = Some(candidate),
                    Some(current)
                        if current.seed.is_none()
                            && candidate.seed.is_some()
                            && current.key == candidate.key =>
                    {
                        current.seed = candidate.seed;
                    }
                    Some(_) => {}
                }
            }
        }
    }

    let mut cosmetics = ReplayCosmetics::default();
    cosmetics.stock_gloves = stock_gloves.into_value() == Some(true);
    cosmetics.weapons = weapons
        .into_iter()
        .filter_map(|(def, evidence)| evidence.finish(def))
        .collect();

    if knife_specs.len() == 1 {
        if let Some((item_def_index, spec)) = knife_specs.iter().next().copied() {
            cosmetics.knife = Some(ReplayItemCosmetic {
                item_def_index: Some(item_def_index),
                paint_kit: spec.paint_kit,
                seed: spec.seed,
                seed_known: None,
                wear: f32::from_bits(spec.wear_bits),
                custom_name: stable_knife_custom_name(&knife_custom_names, item_def_index),
                inspect: None,
            });
        }
    }

    if let Some(glove) = glove {
        let seed_known = glove.seed.is_some();
        cosmetics.glove = Some(ReplayItemCosmetic {
            item_def_index: Some(glove.key.item_def_index),
            paint_kit: glove.key.paint_kit,
            seed: glove.seed.unwrap_or_default(),
            seed_known: (!seed_known).then_some(false),
            wear: f32::from_bits(glove.key.wear_bits),
            custom_name: None,
            inspect: None,
        });
    }

    cosmetics
        .weapons
        .sort_by_key(|weapon| weapon.weapon_def_index);
    (!cosmetics.is_empty()).then_some(cosmetics)
}

fn stock_inventory_weapons(
    start: Option<&ParsedPlayerTick>,
    rows: &[&ParsedPlayerTick],
    cosmetics: &[ReplayWeaponCosmetic],
) -> Vec<i32> {
    let mut observed = BTreeMap::new();
    let mut snapshots = inventory::InventorySnapshotTracker::default();
    // Later acquisitions establish only definitions absent from the start inventory.
    for row in rows
        .iter()
        .copied()
        .filter(|row| row.is_alive && row.steam_id != 0)
    {
        if snapshots.changed(row) {
            observe_stock_weapons(row, &mut observed);
        }
    }
    if let Some(row) = start {
        let mut initial = BTreeMap::new();
        observe_stock_weapons(row, &mut initial);
        observed.extend(initial);
    }
    for weapon in cosmetics {
        observed.remove(&weapon.weapon_def_index);
    }
    observed
        .into_iter()
        .filter_map(|(def, stock)| stock.then_some(def))
        .collect()
}

fn observe_stock_weapons(row: &ParsedPlayerTick, observed: &mut BTreeMap<i32, bool>) {
    for item in row.inventory_weapon_cosmetics.iter() {
        let def = normalize_weapon_def_index(item.item_def_index);
        if !is_weapon_cosmetic_def_index(def) {
            continue;
        }
        let stock = (has_trusted_inventory_weapon_cosmetic_identity(item)
            || (combine_item_id(item.item_id_high, item.item_id_low) == Some(0)
                && item.item_account_id == Some(0)
                && item.entity_quality == Some(0)))
            && item.paint_kit == 0
            && item.paint_seed == 0
            && matches!(item.paint_wear, -1.0 | 0.0)
            && item.attributes.is_empty()
            && item.stickers.is_empty()
            && item.custom_name.as_deref().is_none_or(str::is_empty)
            && item.entity_quality != Some(9)
            && matches!(item.stattrak_counter, None | Some(-1));
        *observed.entry(def).or_insert(true) &= stock;
    }
}

fn inventory_knife_cosmetic(row: &ParsedPlayerTick) -> Option<ReplayItemCosmetic> {
    let mut knives = row
        .inventory_weapon_cosmetics
        .iter()
        .filter(|item| is_knife_cosmetic_def_index(item.item_def_index));
    let item = knives.next()?;
    if knives.next().is_some() || !has_trusted_inventory_weapon_cosmetic_identity(item) {
        return None;
    }
    let spec = inventory_cosmetic_paint_spec(item)?;
    Some(ReplayItemCosmetic {
        item_def_index: Some(item.item_def_index),
        paint_kit: spec.paint_kit,
        seed: spec.seed,
        seed_known: None,
        wear: f32::from_bits(spec.wear_bits),
        custom_name: cosmetic_custom_name_value(item.custom_name.as_deref()),
        inspect: None,
    })
}

pub(crate) fn round_inventory_weapon_cosmetics(
    rows: &[&ParsedPlayerTick],
    export_stickers: bool,
    export_charms: bool,
) -> Option<Vec<ReplayWeaponCosmetic>> {
    let mut by_def = BTreeMap::new();
    let mut snapshots = inventory::InventorySnapshotTracker::default();
    for row in rows {
        if !row.is_alive || row.steam_id == 0 || !snapshots.changed(row) {
            continue;
        }
        let Some(weapons) = inventory_weapon_cosmetics_for_row(row, export_stickers, export_charms)
        else {
            continue;
        };
        for weapon in weapons {
            by_def.entry(weapon.weapon_def_index).or_insert(weapon);
        }
    }
    let weapons = by_def.into_values().collect::<Vec<_>>();
    (!weapons.is_empty()).then_some(weapons)
}

fn live_start_inventory_cosmetic_row<'a>(
    rows: &[&'a ParsedPlayerTick],
    play_start_tick_index: u32,
) -> Option<&'a ParsedPlayerTick> {
    if rows.is_empty() {
        return None;
    }
    let center = (play_start_tick_index as usize).min(rows.len().saturating_sub(1));
    let mut candidates = Vec::with_capacity(5);
    candidates.push(center);
    for offset in 1..=2 {
        if center + offset < rows.len() {
            candidates.push(center + offset);
        }
    }
    for offset in 1..=2 {
        if let Some(idx) = center.checked_sub(offset) {
            candidates.push(idx);
        }
    }
    candidates
        .into_iter()
        .map(|idx| rows[idx])
        .find(|row| row.is_alive && row.steam_id != 0 && !row.inventory_weapon_cosmetics.is_empty())
}

fn inventory_weapon_cosmetics_for_row(
    row: &ParsedPlayerTick,
    export_stickers: bool,
    export_charms: bool,
) -> Option<Vec<ReplayWeaponCosmetic>> {
    let mut weapons = BTreeMap::<i32, WeaponEvidence>::new();
    for item in row.inventory_weapon_cosmetics.iter() {
        let def = normalize_weapon_def_index(item.item_def_index);
        if !is_weapon_cosmetic_def_index(def)
            || !has_trusted_inventory_weapon_cosmetic_identity(item)
        {
            continue;
        }
        let evidence = weapons.entry(def).or_default();
        if let Some(spec) = inventory_cosmetic_paint_spec(item)
            .filter(|spec| valid_weapon_cosmetic_paint(def, spec.paint_kit))
        {
            evidence.paint.observe(spec);
        }
        evidence
            .name
            .observe_option(cosmetic_custom_name_value(item.custom_name.as_deref()));
        evidence
            .quality
            .observe_option((item.entity_quality == Some(9)).then_some(9));
        evidence
            .stattrak
            .observe_option(inventory_stattrak_counter(item));
        evidence
            .owner
            .observe_option(item.original_owner_xuid.filter(|v| *v != 0));
        evidence
            .account
            .observe_option(item.item_account_id.filter(|v| *v != 0));
        evidence.item_id.observe_option(
            combine_item_id(item.item_id_high, item.item_id_low).filter(|v| *v != 0),
        );
        if export_stickers {
            evidence
                .stickers
                .observe_option(cosmetic_sticker_set_from_slice(&item.stickers));
        }
        if export_charms {
            evidence
                .charms
                .observe_option(cosmetic_charm_set_from_attributes(&item.attributes));
        }
    }
    let weapons: Vec<_> = weapons
        .into_iter()
        .filter_map(|(def, evidence)| evidence.finish(def))
        .collect();
    (!weapons.is_empty()).then_some(weapons)
}

pub(crate) fn stable_music_kit_id(rows: &[&ParsedPlayerTick]) -> Option<u32> {
    let mut values = BTreeSet::new();
    for row in rows {
        if let Some(value) = row.music_kit_id.filter(|value| valid_music_kit_id(*value)) {
            values.insert(value);
        }
    }
    if values.len() == 1 {
        values.iter().next().copied()
    } else {
        None
    }
}

pub(crate) fn stable_scoreboard_flair(rows: &[&ParsedPlayerTick]) -> Option<ReplayScoreboardFlair> {
    let mut values = BTreeSet::new();
    for row in rows {
        let Some(flair) = row.scoreboard_flair else {
            continue;
        };
        if !valid_scoreboard_flair_item_def(flair.item_def_index) {
            continue;
        }
        values.insert(ReplayScoreboardFlair {
            item_def_index: flair.item_def_index,
        });
    }

    if values.len() == 1 {
        values.iter().next().copied()
    } else {
        None
    }
}

fn stable_knife_custom_name(
    names: &BTreeSet<(i32, String)>,
    item_def_index: i32,
) -> Option<String> {
    let mut matching = names
        .iter()
        .filter_map(|(def, name)| (*def == item_def_index).then_some(name.clone()))
        .collect::<BTreeSet<_>>();
    if matching.len() == 1 {
        matching.pop_first()
    } else {
        None
    }
}

fn active_cosmetic_sticker_set(row: &ParsedPlayerTick) -> Option<Vec<CosmeticStickerSpec>> {
    cosmetic_sticker_set_from_slice(&row.active_weapon_stickers)
}

fn observed_glove_spec(
    row: &ParsedPlayerTick,
    econ_glove_seeds: Option<&EconGloveSeedMap>,
) -> Option<ObservedGloveSpec> {
    let item_def_index = row
        .glove_item_def_index
        .filter(|value| valid_glove_item_def_index(*value))?;
    let paint_kit = row
        .glove_paint_kit
        .filter(|value| valid_paint_kit(*value))?;
    let wear = row.glove_paint_wear?;
    if !wear.is_finite() || !(0.0..=1.0).contains(&wear) {
        return None;
    }
    let wear_bits = wear.to_bits();
    Some(ObservedGloveSpec {
        key: EconGloveKey {
            item_def_index,
            paint_kit,
            wear_bits,
        },
        seed: row.glove_paint_seed.or_else(|| {
            matching_econ_glove_seed(econ_glove_seeds, item_def_index, paint_kit, wear_bits)
        }),
    })
}

/// Only uniqueness matters to replay output. Conflict is sticky, and missing
/// evidence is distinct from disagreement; no set of discarded values is needed.
enum Unique<T> {
    Missing,
    Value(T),
    Conflict,
}

impl<T> Default for Unique<T> {
    fn default() -> Self {
        Self::Missing
    }
}

impl<T: PartialEq> Unique<T> {
    fn observe(&mut self, value: T) {
        match self {
            Self::Missing => *self = Self::Value(value),
            Self::Value(previous) if *previous != value => *self = Self::Conflict,
            _ => {}
        }
    }

    fn observe_option(&mut self, value: Option<T>) {
        if let Some(value) = value {
            self.observe(value);
        }
    }

    fn into_value(self) -> Option<T> {
        match self {
            Self::Value(value) => Some(value),
            _ => None,
        }
    }
}

#[derive(Default)]
struct WeaponEvidence {
    paint: Unique<CosmeticPaintSpec>,
    name: Unique<String>,
    quality: Unique<i32>,
    stattrak: Unique<i32>,
    owner: Unique<u64>,
    account: Unique<u32>,
    item_id: Unique<u64>,
    stickers: Unique<Vec<CosmeticStickerSpec>>,
    charms: Unique<Vec<CosmeticCharmSpec>>,
}

impl WeaponEvidence {
    fn finish(self, weapon_def_index: i32) -> Option<ReplayWeaponCosmetic> {
        let paint = self.paint.into_value()?;
        let cosmetic = ReplayWeaponCosmetic {
            weapon_def_index,
            paint_kit: paint.paint_kit,
            seed: paint.seed,
            wear: f32::from_bits(paint.wear_bits),
            quality: self.quality.into_value(),
            stattrak_counter: self.stattrak.into_value(),
            original_owner_steam_id: self.owner.into_value(),
            item_account_id: self.account.into_value(),
            item_id: self.item_id.into_value(),
            custom_name: self.name.into_value(),
            stickers: self
                .stickers
                .into_value()
                .unwrap_or_default()
                .into_iter()
                .map(Into::into)
                .collect(),
            charms: self
                .charms
                .into_value()
                .unwrap_or_default()
                .into_iter()
                .map(Into::into)
                .collect(),
            inspect: None,
        };
        (cosmetic.paint_kit != 0
            || cosmetic.custom_name.is_some()
            || !cosmetic.stickers.is_empty()
            || !cosmetic.charms.is_empty())
        .then_some(cosmetic)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stock_loadout_and_custom_knife_with_stock_gloves_survive_manifest_roundtrip() {
        let pistol = ParsedInventoryWeaponCosmetic {
            item_def_index: 4,
            item_id_high: Some(0),
            item_id_low: Some(0),
            item_account_id: Some(0),
            entity_quality: Some(0),
            stattrak_counter: Some(-1),
            paint_wear: -1.0,
            ..Default::default()
        };
        for knife in [59, 507] {
            let row = ParsedPlayerTick {
                steam_id: STEAM_ID64_BASE + 123,
                is_alive: true,
                team_num: 2,
                glove_item_def_index: Some(0),
                inventory_as_ids: vec![knife, 4],
                inventory_weapon_cosmetics: vec![
                    pistol.clone(),
                    ParsedInventoryWeaponCosmetic {
                        item_def_index: knife,
                        item_account_id: Some(123),
                        paint_kit: if knife == 507 { 38 } else { 0 },
                        paint_seed: 0,
                        paint_wear: if knife == 507 { 0.1 } else { -1.0 },
                        ..Default::default()
                    },
                ]
                .into(),
                ..Default::default()
            };
            let cosmetics =
                replay_cosmetics_at(&[&row], &[&row], 0, None, None, true, true).unwrap();
            let json = serde_json::to_vec(&cosmetics).unwrap();
            let saved: ReplayCosmetics = serde_json::from_slice(&json).unwrap();
            assert!(saved.stock_gloves);
            assert_eq!(saved.stock_weapons, [4]);
            assert_eq!(saved.stock_knife, knife == 59);
            assert_eq!(
                saved.knife.and_then(|item| item.item_def_index),
                (knife == 507).then_some(507)
            );
        }

        let missing = ParsedPlayerTick {
            steam_id: STEAM_ID64_BASE + 123,
            is_alive: true,
            ..Default::default()
        };
        let stock = ParsedPlayerTick {
            glove_item_def_index: Some(5028),
            ..missing.clone()
        };
        let partial = ParsedPlayerTick {
            glove_item_def_index: Some(5030),
            ..missing.clone()
        };
        for rows in [vec![&missing], vec![&stock, &partial]] {
            assert!(replay_cosmetics_at(&rows, &rows, 0, None, None, true, true).is_none());
        }
        let old: ReplayCosmetics = serde_json::from_str("{}").unwrap();
        assert!(old.is_empty());
    }

    #[test]
    fn knife_replay_uses_start_inventory_even_when_a_community_given_knife_changes_later() {
        let steam_id = STEAM_ID64_BASE + 123;
        let own_knife = ParsedInventoryWeaponCosmetic {
            item_def_index: 507,
            item_account_id: Some(123),
            item_id_high: Some(0),
            item_id_low: Some(100),
            paint_kit: 43,
            paint_seed: 711,
            paint_wear: 0.409,
            ..Default::default()
        };
        let given_knife = ParsedInventoryWeaponCosmetic {
            item_def_index: 515,
            item_account_id: Some(456),
            original_owner_xuid: Some(steam_id),
            item_id_low: Some(200),
            paint_kit: 38,
            paint_seed: 42,
            paint_wear: 0.017,
            custom_name: Some("another player's knife".into()),
            ..own_knife.clone()
        };
        for (start, later) in [(&own_knife, &given_knife), (&given_knife, &own_knife)] {
            // The start knife need not be drawn. Ownership belongs to the
            // collection, while playback preserves what was actually equipped.
            let start_row = ParsedPlayerTick {
                steam_id,
                is_alive: true,
                item_def_idx: 7,
                inventory_weapon_cosmetics: vec![start.clone()].into(),
                ..Default::default()
            };
            let later_row = ParsedPlayerTick {
                tick: 100,
                item_def_idx: later.item_def_index,
                active_weapon_item_account_id: later.item_account_id,
                active_weapon_original_owner_steam_id: Some(steam_id),
                active_weapon_item_id: combine_item_id(later.item_id_high, later.item_id_low),
                active_weapon_paint_kit: Some(later.paint_kit),
                active_weapon_paint_seed: Some(later.paint_seed),
                active_weapon_paint_wear: Some(later.paint_wear),
                active_weapon_custom_name: later.custom_name.as_deref().map(Into::into),
                inventory_weapon_cosmetics: vec![later.clone()].into(),
                ..start_row.clone()
            };
            let freeze_row = ParsedPlayerTick {
                is_freeze_period: true,
                ..later_row.clone()
            };
            let rows = [&freeze_row, &start_row, &later_row];
            let knife = replay_cosmetics_at(&rows, &rows, 1, None, None, true, true)
                .and_then(|cosmetics| cosmetics.knife)
                .expect("start knife");
            assert_eq!(knife.item_def_index, Some(start.item_def_index));
            assert_eq!(knife.paint_kit, start.paint_kit);
            assert_eq!(knife.seed, start.paint_seed);
            assert_eq!(knife.wear, start.paint_wear);
            assert_eq!(knife.custom_name, start.custom_name);

            let active_only = ParsedPlayerTick {
                inventory_weapon_cosmetics: Default::default(),
                ..later_row
            };
            let knife = replay_cosmetics_at(&[&active_only], &[], 0, None, None, true, true)
                .and_then(|cosmetics| cosmetics.knife)
                .expect("held knife remains replayable without start inventory");
            assert_eq!(knife.item_def_index, Some(later.item_def_index));
            assert_eq!(knife.paint_kit, later.paint_kit);
            assert_eq!(knife.custom_name, later.custom_name);
        }
    }

    #[test]
    fn unpainted_inventory_keeps_attachments_and_named_knife() {
        let sticker = ParsedWeaponSticker {
            slot: 0,
            sticker_id: 8065,
            wear: 0.0,
            offset_x: -0.3,
            offset_y: -0.083866596,
            scale: None,
            rotation: None,
        };
        let mut gun = ParsedInventoryWeaponCosmetic {
            item_def_index: 9,
            item_id_high: Some(1),
            item_id_low: Some(2),
            item_account_id: Some(123),
            paint_kit: 0,
            paint_seed: 0,
            paint_wear: -1.0,
            stickers: vec![sticker],
            ..Default::default()
        };
        let knife = ParsedInventoryWeaponCosmetic {
            item_def_index: 519,
            item_id_low: Some(3),
            stickers: vec![],
            custom_name: Some("没有潮汐的夢。".into()),
            ..gun.clone()
        };
        let row = ParsedPlayerTick {
            steam_id: STEAM_ID64_BASE + 123,
            is_alive: true,
            team_num: 2,
            item_def_idx: 519,
            active_weapon_item_account_id: Some(123),
            active_weapon_item_id: Some((1_u64 << 32) | 3),
            active_weapon_custom_name: knife.custom_name.as_deref().map(Into::into),
            inventory_weapon_cosmetics: vec![gun.clone(), knife].into(),
            ..Default::default()
        };
        let cosmetics = replay_cosmetics_at(&[&row], &[&row], 0, None, None, true, true).unwrap();
        let weapon = &cosmetics.weapons[0];
        assert_eq!((weapon.paint_kit, weapon.seed, weapon.wear), (0, 0, 0.0));
        assert_eq!(weapon.stickers.len(), 1);
        assert_eq!(weapon.stickers[0].offset_y, sticker.offset_y);
        assert!(weapon.inspect.is_some());
        let knife = cosmetics.knife.unwrap();
        assert_eq!(knife.item_def_index, Some(519));
        assert_eq!((knife.paint_kit, knife.seed, knife.wear), (0, 0, 0.0));
        assert_eq!(knife.custom_name.as_deref(), Some("没有潮汐的夢。"));
        assert!(knife.inspect.is_some());
        assert!(inventory_weapon_cosmetics_for_row(&row, false, false).is_none());
        gun.paint_wear = -0.083866596;
        assert!(inventory_item_cosmetic_evidence(&gun).is_none());
        gun.paint_wear = -1.0;
        gun.attributes.push(ParsedInventoryWeaponAttribute {
            definition_index: 6,
            raw_value: 282.5,
            raw_value_bits: 282.5_f32.to_bits(),
        });
        assert!(inventory_item_cosmetic_evidence(&gun).is_none());
        gun.attributes.clear();
        gun.item_id_high = None;
        gun.item_id_low = None;
        gun.item_account_id = None;
        assert!(inventory_item_cosmetic_evidence(&gun).is_none());
    }

    #[test]
    fn inventory_conflicts_are_sticky_and_do_not_remove_independent_evidence() {
        let first = ParsedInventoryWeaponCosmetic {
            item_def_index: 16,
            paint_kit: 926,
            paint_seed: 42,
            paint_wear: 0.123,
            item_account_id: Some(123),
            entity_quality: Some(9),
            stattrak_counter: Some(1),
            custom_name: Some("first".to_string()),
            stickers: vec![ParsedWeaponSticker {
                slot: 0,
                sticker_id: 225,
                wear: 0.1,
                offset_x: 0.0,
                offset_y: 0.0,
                scale: None,
                rotation: None,
            }],
            ..ParsedInventoryWeaponCosmetic::default()
        };
        let mut conflicting = first.clone();
        conflicting.custom_name = Some("other".to_string());
        conflicting.stattrak_counter = Some(2);
        conflicting.stickers[0].sticker_id = 7891;
        let row = ParsedPlayerTick {
            inventory_weapon_cosmetics: vec![first.clone(), conflicting.clone(), first.clone()]
                .into(),
            ..ParsedPlayerTick::default()
        };
        let weapons = inventory_weapon_cosmetics_for_row(&row, true, true).unwrap();
        assert_eq!(weapons.len(), 1);
        let weapon = &weapons[0];
        assert_eq!(weapon.paint_kit, 926);
        assert_eq!(weapon.wear.to_bits(), first.paint_wear.to_bits());
        assert_eq!(weapon.item_account_id, Some(123));
        assert_eq!(weapon.quality, Some(9));
        assert_eq!(weapon.custom_name, None);
        assert_eq!(weapon.stattrak_counter, None);
        assert!(weapon.stickers.is_empty());

        conflicting.paint_kit = 309;
        let row = ParsedPlayerTick {
            inventory_weapon_cosmetics: vec![first.clone(), conflicting, first].into(),
            ..row
        };
        assert!(inventory_weapon_cosmetics_for_row(&row, true, true).is_none());
    }
}
