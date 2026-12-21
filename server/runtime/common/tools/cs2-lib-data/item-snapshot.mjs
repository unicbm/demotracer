// Copyright (c) 2026 unicbm. All rights reserved.
// Licensed under the GNU Affero General Public License v3.0 only.
// See LICENSE in the project root for license information.
import { readFileSync } from "node:fs";
import { join } from "node:path";

const read = path => JSON.parse(readFileSync(path, "utf8"));
export const source = read(new URL("source.json", import.meta.url));
export const eventCoins = read(new URL("tournament-coins.json", import.meta.url)).coins;
const historical = read(new URL("replay-knife-finishes.json", import.meta.url));
export const knifePreviewCommit = historical.itemDataCommit;

export function readItemSnapshot(root) {
  const data = join(root, "scripts", "data");
  const CS2_ITEMS = read(join(data, "items.json"));
  const english = read(join(data, "english.json"));
  // cs2-lib #571 merged display entries. Its ID registry still records the exact
  // pairs used in demos. Only the external viewer needs the current family ID.
  const ids = new Set(read(join(data, "items-ids.json")));
  const knives = new Map(CS2_ITEMS.filter(item => item.type === "melee" && item.variantIndex > 0)
    .map(item => [`${item.definitionIndex}:${item.variantIndex}`, item]));
  const replayKnives = [];
  for (const [kit, { viewerPaintKit, images }] of Object.entries(historical.finishes)) {
    for (const [def, imagePath] of Object.entries(images)) {
      const viewer = knives.get(`${def}:${viewerPaintKit}`);
      if (!viewer || !ids.has(`paint_${def}_${kit}`) || knives.has(`${def}:${kit}`) ||
          !/^\/images\/[\w-]+\.webp$/.test(imagePath)) {
        throw new Error(`Review historical knife finish ${def}:${kit} against the pinned snapshot`);
      }
      replayKnives.push({ definitionIndex: Number(def), variantIndex: Number(kit), viewer, imagePath });
    }
  }
  return { CS2_ITEMS, english, replayKnives };
}
