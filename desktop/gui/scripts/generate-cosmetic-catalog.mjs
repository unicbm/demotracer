/*---------------------------------------------------------------------------------------------
 * Copyright (c) 2026 unicbm. All rights reserved.
 * Licensed under the GNU Affero General Public License v3.0 only.
 * See LICENSE in the project root for license information.
 *--------------------------------------------------------------------------------------------*/

import { execFileSync } from "node:child_process";
import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { parseArgs } from "node:util";
import {
  eventCoins, knifePreviewCommit, readItemSnapshot, source,
} from "../../../server/runtime/common/tools/cs2-lib-data/item-snapshot.mjs";

const REPOSITORY = "https://github.com/ianlucas/cs2-lib";
const CDN_BASE_URL = "https://cdn.cstrike.app";

const scriptDirectory = dirname(fileURLToPath(import.meta.url));
const desktopDirectory = resolve(scriptDirectory, "..");
const { values, positionals } = parseArgs({ options: { check: { type: "boolean" } }, allowPositionals: true });
if (positionals.length > 1) throw new Error("Expected at most one cs2-lib checkout");
const outputPath = join(
  desktopDirectory,
  "src",
  "data",
  "cs2-cosmetic-catalog.v1.json",
);

function readCheckout(path) {
  const snapshotRoot = resolve(path);
  const commit = execFileSync("git", ["-C", snapshotRoot, "rev-parse", "HEAD"], { encoding: "utf8" }).trim();
  if (commit !== source.itemDataCommit) {
    throw new Error(`Expected cs2-lib ${source.itemDataCommit}, found ${commit}`);
  }
  return { snapshotRoot, ...readItemSnapshot(snapshotRoot) };
}

function readGeneratedTranslation(path, exportName) {
  const source = readFileSync(path, "utf8");
  const marker = `export const ${exportName}: CS2ItemTranslationMap = `;
  const start = source.indexOf(marker);
  const end = source.lastIndexOf(";");
  if (start < 0 || end < start) {
    throw new Error(`Unexpected generated translation format: ${path}`);
  }
  return JSON.parse(source.slice(start + marker.length, end));
}

function numericKeyCompare(left, right) {
  const leftParts = left.split(":").map(Number);
  const rightParts = right.split(":").map(Number);
  for (let index = 0; index < Math.max(leftParts.length, rightParts.length); index += 1) {
    const difference = (leftParts[index] ?? 0) - (rightParts[index] ?? 0);
    if (difference !== 0) return difference;
  }
  return 0;
}

function buildMap(entries) {
  const output = new Map();
  for (const [key, value] of entries) {
    if (output.has(key)) throw new Error(`Duplicate cosmetic catalog key: ${key}`);
    output.set(key, value);
  }
  return Object.fromEntries([...output].sort(([left], [right]) => numericKeyCompare(left, right)));
}

const { CS2_ITEMS: items, english, replayKnives, snapshotRoot } = positionals.length
  ? readCheckout(positionals[0])
  : await import("../../../server/runtime/common/tools/cs2-lib-data/source.mjs");
const schinese = readGeneratedTranslation(
  join(snapshotRoot, "src", "translations", "schinese.ts"),
  "schinese",
);
const itemsById = new Map(items.map((item) => [item.id, item]));

function compactEntry(item) {
  const englishName = english[item.id]?.name;
  const chineseName = schinese[item.id]?.name;
  if (!item.imagePath || !englishName || !chineseName) {
    throw new Error(`Incomplete cosmetic catalog entry for cs2-lib item ${item.id}`);
  }
  return [item.imagePath, englishName, chineseName, item.id, item.rarityColor ?? "#b0b4ba"];
}

const mainTypes = new Set(["weapon", "melee", "glove"]);
const inventorySimulatorTypes = new Set([
  ...mainTypes,
  "agent",
  "sticker",
  "keychain",
  "musickit",
]);

function stickerSchemaCount(item) {
  const parent = itemsById.get(item.parentId) ?? item;
  const count = (item.isLegacyModel ? parent.legacyStickerSchemaCount : undefined)
    ?? parent.stickerSchemaCount
    ?? 5;
  if (!Number.isSafeInteger(count) || count < 1) {
    throw new Error(`Invalid sticker schema count for cs2-lib item ${item.id}`);
  }
  return count;
}

// Empty sticker slabs are tools in the new schema and are the base preview for filled slabs.
const slabToolIds = new Set(items.filter((item) => item.displayedStickerId !== undefined).map((item) => item.parentId));
const isSlabTool = (item) => item.type === "tool" && slabToolIds.has(item.id);

const catalog = {
  schemaVersion: 1,
  source: {
    repository: REPOSITORY,
    commit: source.itemDataCommit,
    version: source.version,
    knifePreviewCommit,
    cdnBaseUrl: CDN_BASE_URL,
  },
  inventorySimulator: {
    freeItemIds: items
      .filter((item) => (inventorySimulatorTypes.has(item.type) && item.isDefault === true) || isSlabTool(item))
      .map((item) => item.id)
      .sort((left, right) => left - right),
    stickerSchemaCountByItemId: buildMap(
      items
        .filter((item) => mainTypes.has(item.type))
        .map((item) => [String(item.id), stickerSchemaCount(item)]),
    ),
  },
  items: buildMap([
    ...items
      .filter((item) => mainTypes.has(item.type))
      .map((item) => [`${item.definitionIndex}:${item.variantIndex ?? 0}`, compactEntry(item)]),
    ...replayKnives.map(({ definitionIndex, variantIndex, viewer, imagePath }) => [
      `${definitionIndex}:${variantIndex}`, compactEntry({ ...viewer, imagePath }),
    ]),
  ]),
  agents: buildMap(
    items
      .filter((item) => item.type === "agent")
      .map((item) => [`${item.definitionIndex}`, compactEntry(item)]),
  ),
  stickers: buildMap(
    items
      .filter((item) => item.type === "sticker")
      .map((item) => [`${item.variantIndex}`, compactEntry(item)]),
  ),
  charms: buildMap(
    items
      .filter((item) => item.type === "keychain" || isSlabTool(item))
      .map((item) => {
        const wrappedSticker = item.displayedStickerId === undefined ? undefined : itemsById.get(item.displayedStickerId);
        if (wrappedSticker !== undefined && wrappedSticker.type !== "sticker") {
          throw new Error(`Keychain ${item.id} wraps non-sticker item ${item.displayedStickerId}`);
        }
        return [`${item.variantIndex}:${wrappedSticker?.variantIndex ?? 0}`, compactEntry(item)];
      }),
  ),
  tournamentCoins: eventCoins,
  musicKits: buildMap(
    items
      .filter((item) => item.type === "musickit")
      .map((item) => [`${item.variantIndex}`, compactEntry(item)]),
  ),
};

const generated = `${JSON.stringify(catalog)}\n`;
if (values.check) {
  if (readFileSync(outputPath, "utf8").replace(/\r\n/g, "\n") !== generated) {
    throw new Error("Desktop cosmetic catalog is stale. Regenerate it with the runtime catalogs.");
  }
} else {
  mkdirSync(dirname(outputPath), { recursive: true });
  writeFileSync(outputPath, generated, "utf8");
}

console.log(
  `${values.check ? "Verified" : "Wrote"} ${outputPath} (${Object.keys(catalog.items).length} items, ` +
    `${Object.keys(catalog.agents).length} agents, ${Object.keys(catalog.stickers).length} stickers, ` +
    `${Object.keys(catalog.charms).length} charms, ${Object.keys(catalog.musicKits).length} music kits).`,
);
