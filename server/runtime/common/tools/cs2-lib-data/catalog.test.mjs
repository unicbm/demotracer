/*---------------------------------------------------------------------------------------------
 * Copyright (c) 2026 unicbm. All rights reserved.
 * Licensed under the GNU Affero General Public License v3.0 only.
 * See LICENSE in the project root for license information.
 *--------------------------------------------------------------------------------------------*/

import assert from "node:assert/strict";
import { test } from "node:test";
import { readFileSync } from "node:fs";
import { source, integrity, itemDataIntegrity, catalogPath, econPath, CS2_ITEMS, replayKnives } from "./source.mjs";

const read = path => JSON.parse(readFileSync(new URL(path, import.meta.url), "utf8"));
const catalog = JSON.parse(readFileSync(catalogPath, "utf8"));
const econ = JSON.parse(readFileSync(econPath, "utf8"));
const gui = read("../../../../../desktop/gui/src/data/cs2-cosmetic-catalog.v1.json");
const policy = read("randomizer-policy.json");
const ids = (type, key) => new Set(CS2_ITEMS.filter(i => i.type === type && i.variantIndex > 0).map(key));
const pair = i => `${i.definitionIndex}:${i.variantIndex}`;

test("desktop and runtime catalogs identify the same pinned item snapshot", () => {
  assert.equal(gui.source.commit, source.itemDataCommit);
  assert.equal(gui.source.version, source.version);
  for (const document of [catalog, econ]) {
    assert.equal(document.source.version, source.version);
    assert.equal(document.source.integrity, integrity);
    assert.equal(document.source.itemDataCommit, source.itemDataCommit);
    assert.equal(document.source.itemDataIntegrity, itemDataIntegrity);
  }
  assert.equal(catalog.source.commit, source.commit);
  assert.deepEqual(catalog.source.proDemo, policy.proDemo);
  assert.deepEqual(catalog.knifeFinishPreferences, policy.knifeFinishPreferences);
});

test("replay accepts the original knife pairs while the viewer uses live item IDs", () => {
  const pairs = new Set(econ.knife_paints.map(p => `${p.weapon_defidx}:${p.paint_kit}`));
  const current = ids("melee", pair);
  assert.equal(pairs.size, econ.knife_paints.length);
  assert.deepEqual(pairs, new Set([...current, ...replayKnives.map(pair)]));
  assert.equal(replayKnives.length, 120);
  for (const knife of replayKnives) {
    const key = pair(knife);
    assert.ok(!current.has(key) && econ.paint_kit_ids.includes(knife.variantIndex), key);
    const preview = gui.items[key];
    assert.equal(preview[0], knife.imagePath);
    assert.deepEqual(preview.slice(1), gui.items[pair(knife.viewer)].slice(1));
    assert.ok(gui.inventorySimulator.stickerSchemaCountByItemId[preview[3]] > 0);
  }
  assert.equal(gui.items["500:1478"][1], "Bayonet | Forest DDPAT");
  assert.ok(!pairs.has("42:1478") && !pairs.has("59:1478"));
});

test("random pools cover every upstream variant without duplicates", () => {
  for (const [type, entries] of [
    ["weapon", catalog.weapons.flatMap(w => w.paints.map(p => `${w.defIndex}:${p.paintKit}`))],
    ["melee", catalog.knives.flatMap(w => w.paints.map(p => `${w.defIndex}:${p.paintKit}`))],
    ["glove", catalog.gloves.map(p => `${p.defIndex}:${p.paintKit}`)],
    ["sticker", catalog.stickerKits.map(p => p.defIndex)],
    ["keychain", catalog.keychainDefinitions],
  ]) {
    assert.equal(new Set(entries).size, entries.length, `${type} duplicates`);
    assert.deepEqual(new Set(entries), ids(type, ["weapon", "melee", "glove"].includes(type) ? pair : i => i.variantIndex));
  }
  assert.deepEqual(new Set(catalog.musicKits), new Set([...ids("musickit", i => i.variantIndex)].filter(id => !policy.excludedMusicKits.includes(id))));
});

test("randomized items are accepted by the replay validator projection", () => {
  assert.deepEqual(new Set(catalog.stickerKits.map(s => s.defIndex)), new Set(econ.sticker_ids));
  assert.deepEqual(new Set(catalog.keychainDefinitions), new Set(econ.keychain_ids));
  assert.deepEqual(new Set(catalog.weapons.flatMap(w => w.paints.map(p => `${w.defIndex}:${p.paintKit}`))), new Set(econ.weapon_paints.map(p => `${p.weapon_defidx}:${p.paint_kit}`)));
  const legacy = new Set(econ.legacy_bodygroup_paints.map(p => `${p.weapon_defidx}:${p.paint_kit}`));
  for (const w of catalog.weapons) for (const p of w.paints) {
    assert.equal(p.legacy, legacy.has(`${w.defIndex}:${p.paintKit}`));
  }
  assert.equal(new Set(catalog.stickerKits.map(s => s.category)).size, catalog.stickerCategories.length);
});

test("Singapore Major weapon stickers, music kits and scoreboard coins are covered", () => {
  const stickers = new Set(econ.sticker_ids);
  for (let id = 11814; id <= 12618; id++) {
    // The 33 team graffiti share Valve's sticker-kit ID space.
    assert.equal(stickers.has(id), id < 11946 || id > 11978, `sticker ${id}`);
  }
  for (let id = 105; id <= 112; id++) assert.ok(catalog.musicKits.includes(id) && econ.music_kit_ids.includes(id));
  for (let id = 5412; id <= 5415; id++) assert.ok(econ.scoreboard_flair_defidx.includes(id));
});

test("Ranked and Champion finishes retain their material class", () => {
  assert.equal(catalog.stickerKits.find(s => s.defIndex === 11813)?.finish, "gold");
  assert.equal(catalog.stickerKits.find(s => s.defIndex === 5877)?.finish, "glitter");
  assert.equal(catalog.stickerKits.find(s => s.defIndex === 5878)?.finish, "holo");
});

test("Singapore champion stickers and slabs are visible and 2027 service medals are recognized", () => {
  const finishes = ["paper", "foil", "holo", "gold"];
  for (let id = 12711; id <= 12730; id++) {
    const sticker = catalog.stickerKits.find(s => s.defIndex === id);
    assert.equal(sticker?.finish, finishes[(id - 12711) % 4]);
    assert.ok(econ.sticker_ids.includes(id));
    const slab = gui.charms[`37:${id}`];
    assert.match(gui.stickers[id][1], /Champion.*Singapore 2026/);
    assert.ok(gui.stickers[id][2] && slab[2]);
    assert.notEqual(slab[3], gui.stickers[id][3]);
  }
  for (let id = 5182; id <= 5187; id++) assert.ok(econ.scoreboard_flair_defidx.includes(id));
});
