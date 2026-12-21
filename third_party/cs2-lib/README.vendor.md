# cs2-lib attribution

`desktop/gui/src/data/cs2-cosmetic-catalog.v1.json` is generated from the item
catalog and English/Simplified Chinese translations maintained by
[`ianlucas/cs2-lib`](https://github.com/ianlucas/cs2-lib).
`server/runtime/common/econ/cs2-lib-econ-index.v1.json` is a smaller cross-runtime projection
of that project's exported item catalog.

The runtime, Randomizer and GUI share the snapshot pinned in
[`source.json`](../../server/runtime/common/tools/cs2-lib-data/source.json).
The lockfile records the archive integrity and the npm package for enum constants.
[`replay-knife-finishes.json`](../../server/runtime/common/tools/cs2-lib-data/replay-knife-finishes.json)
preserves knife pairs and preview paths from cs2-lib revision
`59eabeaf7fba0372c92279808c76ea6cb710df9e` for older demos.
Valve tournament coin definitions and localized names supplement the snapshot.

The GUI catalog retains only identifiers, localized display names,
rarity colors, viewer identifiers, and content-hashed CDN image paths needed
by the desktop evidence viewer. It includes weapon, agent, sticker, charm, and
music-kit lookup entries. No
upstream TypeScript source or image file is bundled. Preview images are loaded
at runtime from `https://cdn.cstrike.app` and are catalog illustrations, not an
exact render of the recorded seed, wear, stickers, or charm placement.

The generator is `desktop/gui/scripts/generate-cosmetic-catalog.mjs`. The retained
upstream MIT license applies to cs2-lib; it does not relicense Counter-Strike 2
artwork or other third-party material referenced by the catalog.

The cross-runtime ID projection generator is
`server/runtime/common/tools/cs2-lib-data/generate-econ-index.mjs`. Its output is derived data, not
an independently maintained DemoTracer item registry.
