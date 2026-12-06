/*---------------------------------------------------------------------------------------------
 * Copyright (c) 2026 unicbm. All rights reserved.
 * Licensed under the GNU Affero General Public License v3.0 only.
 * See LICENSE in the project root for license information.
 *--------------------------------------------------------------------------------------------*/

import assert from "node:assert/strict";
import test from "node:test";
import {
  demoLibraryTimestamp,
  isReusableDemoArchive,
  librarySeriesForManifest,
  mergeLibraryScans,
  refreshBatchScan,
  normalizeSourceLinkNoteDismissed,
} from "./library.ts";
import type { DemoLibraryEntry, DemoLibraryScan } from "./types.ts";

function seriesEntry(
  manifestPath: string,
  seriesId: string | null,
  order = 1,
): DemoLibraryEntry {
  return {
    manifestPath,
    series: seriesId ? {
      id: seriesId,
      order,
      mapCount: 3,
      evidence: "hltvFilenameExactRoster",
    } : null,
  } as DemoLibraryEntry;
}

function scan(entries: DemoLibraryEntry[]): DemoLibraryScan {
  return { root: "C:\\library", entries, skipped: [] };
}

function convertedEntry(overrides: Partial<DemoLibraryEntry> = {}): DemoLibraryEntry {
  return {
    manifestPath: "C:\\library\\match.dtr",
    demoSha256: "ab".repeat(32),
    compatibility: "current",
    modifiedAtMs: 100,
    rounds: 24,
    ...overrides,
  } as DemoLibraryEntry;
}

test("library hides unsupported copies when a compatible demo exists regardless of scan order", () => {
  const current = convertedEntry();
  const legacy = convertedEntry({
    manifestPath: "C:\\library\\match-old\\manifest.json",
    demoSha256: current.demoSha256.toUpperCase(),
    compatibility: "unsupported",
    modifiedAtMs: 200,
    rounds: 25,
  });
  for (const entries of [[legacy, current], [current, legacy]]) {
    assert.deepEqual(mergeLibraryScans([scan(entries)], "C:\\library").entries, [current]);
    const merged = mergeLibraryScans(entries.map((entry) => scan([entry])), "C:\\library");
    assert.deepEqual(merged.entries, [current]);
    // A later progress batch containing the old archive must not restore its row.
    assert.deepEqual(mergeLibraryScans([scan([legacy]), merged], "C:\\library").entries, [current]);
  }
});

test("library preserves every compatible conversion regardless of age or export selection", () => {
  const older = convertedEntry({ manifestPath: "C:\\library\\older.dtr", modifiedAtMs: 50, rounds: 12 });
  const latest = convertedEntry();
  const copy = convertedEntry({ manifestPath: "C:\\other\\match.dtr" });
  const legacy = convertedEntry({
    manifestPath: "C:\\library\\legacy\\manifest.json",
    compatibility: "unsupported",
  });
  for (const entries of [[older, latest, copy], [copy, latest, older]]) {
    assert.deepEqual(mergeLibraryScans([scan([legacy, ...entries])], "C:\\library").entries, entries);
    assert.deepEqual(
      mergeLibraryScans([scan([legacy]), ...entries.map((entry) => scan([entry]))], "C:\\library").entries,
      entries,
    );
  }
});

test("library preserves unsupported copies when no compatible conversion remains on rescan", () => {
  const legacy = convertedEntry({
    manifestPath: "C:\\library\\legacy\\manifest.json",
    compatibility: "unsupported",
  });
  const copy = { ...legacy, manifestPath: "C:\\other\\legacy\\manifest.json" };
  const current = convertedEntry();
  assert.deepEqual(mergeLibraryScans([scan([legacy, copy, current])], "C:\\library").entries, [current]);
  assert.deepEqual(mergeLibraryScans([scan([legacy, copy])], "C:\\library").entries, [legacy, copy]);
});

test("library preserves distinct demos and archives without a valid content hash", () => {
  const entries = [
    convertedEntry(),
    convertedEntry({ manifestPath: "C:\\other\\match.dtr", demoSha256: "cd".repeat(32), compatibility: "unsupported" }),
    convertedEntry({ manifestPath: "C:\\library\\unknown-1.dtr", demoSha256: "" }),
    convertedEntry({ manifestPath: "C:\\library\\unknown-2.dtr", demoSha256: "", compatibility: "unsupported" }),
    convertedEntry({ manifestPath: "C:\\library\\invalid-1.dtr", demoSha256: "invalid" }),
    convertedEntry({ manifestPath: "C:\\library\\invalid-2.dtr", demoSha256: "invalid", compatibility: "unsupported" }),
  ];
  const skipped = [{ path: "C:\\missing", message: "Missing directory" }];
  const merged = mergeLibraryScans([{ ...scan(entries), skipped }], "C:\\library");
  assert.deepEqual(merged.entries, entries);
  assert.deepEqual(merged.skipped, skipped);
});

test("a refreshed path replaces stale scan data before demo deduplication", () => {
  const previous = convertedEntry();
  const refreshed = convertedEntry({
    manifestPath: "c:/library/match.dtr",
    compatibility: "unsupported",
    modifiedAtMs: 50,
  });
  assert.deepEqual(
    mergeLibraryScans([scan([refreshed]), scan([previous])], "C:\\library").entries,
    [refreshed],
  );
});

test("the source-link hint uses a persistent explicit acknowledgement", () => {
  assert.equal(normalizeSourceLinkNoteDismissed("true"), true);
  assert.equal(normalizeSourceLinkNoteDismissed(true), true);
  assert.equal(normalizeSourceLinkNoteDismissed("false"), false);
  assert.equal(normalizeSourceLinkNoteDismissed(null), false);
});

test("library series navigation resolves the active series and sorts by MAP index", () => {
  const entries = [
    seriesEntry("C:\\archive\\map-3\\manifest.json", "series-a", 3),
    seriesEntry("C:\\archive\\map-1\\manifest.json", "series-a", 1),
    seriesEntry("C:\\archive\\map-2\\manifest.json", "series-a", 2),
    seriesEntry("C:\\archive\\single\\manifest.json", null),
  ];

  assert.deepEqual(
    librarySeriesForManifest(entries, "c:/archive/map-2/manifest.json")
      .map((entry) => entry.series?.order),
    [1, 2, 3],
  );
  assert.deepEqual(
    librarySeriesForManifest(entries, "C:\\archive\\single\\manifest.json"),
    [],
  );
});

test("only a healthy archive suppresses re-importing the same demo", () => {
  const healthy = {
    metadataStatus: "current",
    compatibility: "current",
    sourceAvailable: true,
    rounds: 22,
    files: 220,
  } as DemoLibraryEntry;

  assert.equal(isReusableDemoArchive(healthy), true);
  assert.equal(isReusableDemoArchive({ ...healthy, metadataStatus: "stale" }), false);
  assert.equal(isReusableDemoArchive({ ...healthy, compatibility: "unsupported" }), false);
  assert.equal(isReusableDemoArchive({ ...healthy, sourceAvailable: false }), false);
  assert.equal(isReusableDemoArchive({ ...healthy, files: 0 }), false);
});

test("library time prefers parsed match time while preserving legacy archive dates", () => {
  const legacy = {
    sourceModifiedAtMs: 1_750_469_653_000,
    modifiedAtMs: 1_750_500_000_000,
  } as DemoLibraryEntry;

  assert.equal(demoLibraryTimestamp(legacy), 1_750_469_653_000);
  assert.equal(
    demoLibraryTimestamp({ ...legacy, playedAt: "2026-07-22T18:19:28Z" }),
    Date.parse("2026-07-22T18:19:28Z"),
  );
  assert.equal(demoLibraryTimestamp({ ...legacy, playedAt: "invalid" }), 1_750_469_653_000);
  assert.equal(
    demoLibraryTimestamp({ ...legacy, sourceModifiedAtMs: null }),
    1_750_500_000_000,
  );
});

test("batch replacement keeps unrelated roots and updates series peers and failed outputs", async () => {
  const old = convertedEntry({ manifestPath: "C:/lib/a/manifest.json", sourcePath: "m2.dem" });
  const kept = convertedEntry({ manifestPath: "C:/lib/b/replay.dtr", sourcePath: "m1.dem", series: seriesEntry("", "old-series").series });
  const untouched = convertedEntry({ manifestPath: "C:/lib/c/replay.dtr" });
  const fresh = convertedEntry({ manifestPath: "C:/lib/a/replay.dtr" });
  const prior = { ...scan([old, kept, untouched]), skipped: [{ path: "C:/lib/bad", message: "old" }] };
  const paths = [fresh.manifestPath, "C:/lib/bad"];
  const next = await refreshBatchScan(prior, paths, async (changed, peers) => {
    assert.deepEqual(changed, paths);
    assert.deepEqual(peers.map(peer => peer.manifestPath), [kept.manifestPath]);
    return { entries: [fresh], skipped: [{ path: "C:/lib/bad", message: "invalid" }], series: {} };
  });
  assert.ok(next);
  assert.deepEqual(next.entries.map(entry => entry.manifestPath), [fresh.manifestPath, kept.manifestPath, untouched.manifestPath]);
  assert.equal(next.entries[1].series, null);
  assert.equal(next.entries[2], untouched);
  assert.equal(prior.entries[1].series?.id, "old-series");
  assert.deepEqual(next.skipped, [{ path: "C:/lib/bad", message: "invalid" }]);
});
