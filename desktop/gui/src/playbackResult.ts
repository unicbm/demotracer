/*---------------------------------------------------------------------------------------------
 * Copyright (c) 2026 unicbm. All rights reserved.
 * Licensed under the GNU Affero General Public License v3.0 only.
 * See LICENSE in the project root for license information.
 *--------------------------------------------------------------------------------------------*/

import type { TextDictionary } from "./i18n";
import type { AppLogEntry } from "./types";

const prefix = "DTR_PLAYBACK_RESULT_V1 ";
export interface PlaybackResult {
  logId: string;
  timestampMs: number;
  status: "started" | "no_slots" | "native_only" | "error" | "map_mismatch" | "round_missing" | "sequence_gap" | "warmup" | "no_rounds";
  round: number | null;
  ctRound: number | null;
  map: string;
  detail: string | null;
  started: number | null;
  total: number | null;
}

function pathKey(path: string) {
  return path.replace(/\\/g, "/").toLowerCase();
}

export function mergePlaybackResults(previous: ReadonlyMap<string, PlaybackResult>, entries: readonly AppLogEntry[]) {
  let updated: Map<string, PlaybackResult> | undefined;
  const seen = new Set<string>();
  for (let index = entries.length - 1; index >= 0; index--) {
    const entry = entries[index];
    if (entry.source !== "server:DemoTracer" || entry.level !== "info" || !entry.message.startsWith(prefix)) continue;
    let event;
    try { event = JSON.parse(entry.message.slice(prefix.length)); } catch { continue; }
    if (!event || typeof event.path !== "string" || !event.path || typeof event.map !== "string"
      || !["started", "no_slots", "native_only", "error", "map_mismatch", "round_missing", "sequence_gap", "warmup", "no_rounds"].includes(event.status)
      || (event.detail != null && typeof event.detail !== "string")
      || [event.round, event.ctRound].some(value => value != null && !Number.isSafeInteger(value))
      || (event.status === "started" && (!Number.isInteger(event.started) || event.started <= 0 ||
        !Number.isInteger(event.total) || event.total < event.started || !Number.isInteger(event.round) || !Number.isInteger(event.ctRound)))) continue;
    const key = pathKey(event.path);
    if (seen.has(key)) continue;
    seen.add(key);
    const last = previous.get(key);
    if (last && (last.logId === entry.id || last.timestampMs > entry.timestampMs)) continue;
    if (!updated) updated = new Map(previous);
    updated.set(key, { ...event, logId: entry.id, timestampMs: entry.timestampMs });
  }
  return updated ?? previous;
}

export function playbackResultFor(history: ReadonlyMap<string, PlaybackResult>, path: string) {
  return history.get(pathKey(path));
}

export function playbackResultText(result: PlaybackResult, words: TextDictionary): string {
  switch (result.status) {
    case "started": {
      const rounds = result.round === result.ctRound ? `R${result.round}`
        : [result.round! >= 0 && `T R${result.round}`, result.ctRound! >= 0 && `CT R${result.ctRound}`].filter(Boolean).join(" / ");
      return words.playbackStarted.replace("{map}", result.map).replace("{round}", rounds)
        .replace("{started}", String(result.started)).replace("{total}", String(result.total));
    }
    case "native_only": return words.playbackNativeOnly;
    case "no_slots": return words.playbackNoSlots;
    case "map_mismatch": return words.playbackWrongMap.replace("{map}", result.map).replace("{expected}", result.detail ?? "");
    case "round_missing": return words.playbackMissingRound.replace("{round}", result.detail ?? String(result.round));
    case "sequence_gap": return words.playbackSequenceGap.replace("{round}", String(result.round));
    case "warmup": return words.playbackWarmup;
    case "no_rounds": return words.playbackNoRounds;
    case "error": return result.detail ?? words.playbackNoSlots;
  }
}
