/*---------------------------------------------------------------------------------------------
 * Copyright (c) 2026 unicbm. All rights reserved.
 * Licensed under the GNU Affero General Public License v3.0 only.
 * See LICENSE in the project root for license information.
 *--------------------------------------------------------------------------------------------*/
import assert from "node:assert/strict";
import { test } from "node:test";
import { hasPlayedDemo, mergePlayedDemoLogs, readPlayedDemos, setDemoPlayed } from "./playedDemos.ts";
import type { AppLogEntry } from "./types";

const hash = "abcdef01".repeat(8);
const log = (timestampMs: number): AppLogEntry => ({
  id: String(timestampMs), timestampMs, level: "info", source: "server:DemoTracer",
  message: `DTR_PLAYED_DEMO_V1 sha256=${hash}`,
});

test("only a successful plugin playback event marks a demo, independent of its path", () => {
  const history = mergePlayedDemoLogs({}, [log(100)]);
  assert.equal(hasPlayedDemo(history, hash.toUpperCase()), true);
  assert.equal(hasPlayedDemo(history, "0".repeat(64)), false);
  assert.equal(mergePlayedDemoLogs(history, [log(100)]), history);
  for (const entry of [
    { ...log(200), source: "gui" },
    { ...log(200), level: "error" as const },
    { ...log(200), message: "dtr: loaded 10 replays" },
    { ...log(200), message: `DTR_PLAYED_DEMO_V1 sha256=${hash}\nfailed` },
  ]) assert.equal(mergePlayedDemoLogs(history, [entry]), history);
});

test("manual clear survives restart and old log replay; a later play marks it again", () => {
  const played = mergePlayedDemoLogs({}, [log(100)]);
  const cleared = setDemoPlayed(played, hash, false, 150);
  const restored = readPlayedDemos({ getItem: () => JSON.stringify(cleared) });
  assert.equal(hasPlayedDemo(restored, hash), false);
  assert.equal(mergePlayedDemoLogs(restored, [log(100), log(149), log(150)]), restored);
  assert.equal(hasPlayedDemo(mergePlayedDemoLogs(restored, [log(151)]), hash), true);
  assert.equal(hasPlayedDemo(setDemoPlayed(restored, hash, true, 150), hash), true);
});
