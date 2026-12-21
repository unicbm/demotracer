# GUI catalogs

These generated files are tracked so clean checkouts build without a separate
data checkout. Keep their embedded revisions, checksums and license metadata.

| File | Source |
| --- | --- |
| `cs2-pro-steamid-lib.v1.jsonl` | Pinned [CS2-pro-steamid-lib](../../../../third_party/cs2-pro-steamid-lib/README.vendor.md) snapshot; CC0/CC BY-SA provenance |
| `cs2-cosmetic-catalog.v1.json` | [cs2-lib](../../../../third_party/cs2-lib/README.vendor.md) cosmetic projection |

## Refresh

Run from the repository root. The identity importer requires a clean checkout
of the revision in [`pro-steamid-catalog-source.json`](../../pro-steamid-catalog-source.json):

```powershell
node desktop/gui/scripts/import-pro-steamid-catalog.mjs <cs2-pro-steamid-lib>
```

Refresh cosmetics together with the runtime catalogs using the
[shared updater](../../../../server/runtime/common/tools/cs2-lib-data/README.md).
To verify only the GUI projection, run
`node desktop/gui/scripts/generate-cosmetic-catalog.mjs --check` after installing
the updater dependencies. An optional positional argument selects a local
cs2-lib checkout at the pinned revision.

The identity importer reads committed data offline. The pinned registry is the
only professional identity source; the former BotHider-derived supplement and
its enrichment pipeline are retired. Keep source and license metadata with the
registry. Do not add local paths, raw demos, photos, rankings or market estimates.
