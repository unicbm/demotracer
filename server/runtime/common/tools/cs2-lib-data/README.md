# cs2-lib data projection

The locked cs2-lib source archive supplies item records and translations. The
published npm package supplies enum constants. Valve scoreboard coin definitions
omitted by cs2-lib are recorded with provenance in `tournament-coins.json`.
One update generates the replay index and Randomizer catalog in `../../econ/`
and the [GUI catalog](../../../../../desktop/gui/src/data/README.md).
The local `.npmrc` permits direct tarball dependencies for the pinned GitHub
archive. No game files or demos are needed.

`replay-knife-finishes.json` preserves the original knife and paint-kit pairs
and preview paths for finishes consolidated upstream. Generation checks each
pair against the upstream ID registry. Replay keeps the recorded paint kit.
External previews use the corresponding current item ID. Only current variants
enter the random pool.

```powershell
npm.cmd ci --ignore-scripts
npm.cmd run check
npm.cmd test
```

Run `node update.mjs --check-only` to inspect the latest stable
package without modifying files. To prepare a candidate, omit `--check-only`, or
pass `--version 9.13.0` to select a specific published version. The script pins
the npm version and source commit, disables package lifecycle scripts, and
generates and checks all three outputs. Rerun the same version to recover
from an interrupted generation. Use `npm.cmd run generate` to regenerate
from an installed snapshot without changing pins.

Review `source.json`, `package.json`, `package-lock.json` and the three outputs
together. Run the affected converter, GUI and playback checks before committing.

`randomizer-policy.json` retains aggregate knife preferences, historical demo
provenance, and default music-kit exclusions. Updating item availability does
not recompute those policies. `source.json.randomizerCommit` records the
historically reviewed provider source; the data updater neither queries nor
tracks the original Randomizer repository. Engine signatures, agent model
mappings, charm placements, and new cosmetic mechanics require separate
review in the maintained provider repository.

`layout.json` selects output locations only. Normal CI checks reproducibility
and catalog coverage against the locked upstream data. Do not hand-edit
generated JSON or add fallback item identifiers. Consumer runtime smoke tests
remain necessary when shipping new item availability or cosmetic behavior.
