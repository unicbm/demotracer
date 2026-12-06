/*---------------------------------------------------------------------------------------------
 * Copyright (c) 2026 unicbm. All rights reserved.
 * Licensed under the GNU Affero General Public License v3.0 only.
 * See LICENSE in the project root for license information.
 *--------------------------------------------------------------------------------------------*/
import assert from "node:assert/strict";
import { test } from "node:test";
import { readFileSync } from "node:fs";
import { TEXT } from "./i18n.ts";
import { mergePlaybackResults, playbackResultFor, playbackResultText } from "./playbackResult.ts";
import type { AppLogEntry } from "./types";

const contract = JSON.parse(readFileSync(new URL("../../../shared/contracts/playback-contract.v1.json", import.meta.url), "utf8")).playback_result;
const path = "C:/回放/one/replay.dtr";
function log(id: string, time: number, status: string, fields = {}): AppLogEntry {
  return { id, timestampMs: time, source: "server:" + contract.source, level: "info",
    message: contract.log_prefix + JSON.stringify({ path, status, round: 0, ctRound: 0, started: 9, total: 10,
      map: "de_dust2", detail: null, ...fields }) };
}

test("local results track actual archive paths, partial starts, map failures and retries", () => {
  const fail = log("1", 100, "map_mismatch", { detail: "de_nuke" });
  const partial = log("2", 100, "started");
  const second = log("3", 110, "sequence_gap", { path: "C:/other/replay.dtr", round: 7 });
  const all = mergePlaybackResults(new Map(), [fail, partial, second]);
  assert.equal(playbackResultText(playbackResultFor(all, path)!, TEXT.zh), "de_dust2 · R0，已启动 9/10 个槽位");
  assert.equal(playbackResultFor(all, "c:\\other\\replay.dtr")?.status, "sequence_gap");
  assert.equal(mergePlaybackResults(all, [fail, partial, second]), all);
  const retry = mergePlaybackResults(all, [{ ...fail, id: "4", timestampMs: 200 }]);
  assert.match(playbackResultText(playbackResultFor(retry, path)!, TEXT.en), /de_dust2.*de_nuke/);
  assert.equal(mergePlaybackResults(retry, [partial]), retry);
});

test("only valid plugin events are displayed and every declared status has localized text", () => {
  const event = log("1", 100, "started");
  assert.equal(mergePlaybackResults(new Map(), [{ ...event, source: "gui" }, { ...event, message: "copied" },
    { ...event, message: contract.log_prefix + "{" }, log("2", 200, "started", { started: 0 }), log("3", 200, "unknown")]).size, 0);
  for (const status of contract.statuses) {
    const [result] = mergePlaybackResults(new Map(), [log("5", 1, status, { detail: "reason" })]).values();
    assert.ok(playbackResultText(result, TEXT.zh));
    assert.ok(playbackResultText(result, TEXT.en));
  }
});
