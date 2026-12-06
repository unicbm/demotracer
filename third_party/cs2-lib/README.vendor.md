# cs2-lib attribution

`desktop/gui/src/data/cs2-cosmetic-catalog.v1.json` is generated from the item
catalog and English/Simplified Chinese translations maintained by
[`ianlucas/cs2-lib`](https://github.com/ianlucas/cs2-lib).
`server/runtime/common/econ/cs2-lib-econ-index.v1.json` is a smaller cross-runtime projection
of that project's exported item catalog.

The runtime and GUI item projections use the CS2 build 2000946 item snapshot
`59eabeaf7fba0372c92279808c76ea6cb710df9e`. The runtime generator locks the
archive integrity and uses the published npm package for enum constants.
Valve tournament coin definitions and localized names supplement this snapshot.

The generated file retains only identifiers, localized display names,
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
