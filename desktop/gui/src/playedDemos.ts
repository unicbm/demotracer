/*---------------------------------------------------------------------------------------------
 * Copyright (c) 2026 unicbm. All rights reserved.
 * Licensed under the GNU Affero General Public License v3.0 only.
 * See LICENSE in the project root for license information.
 *--------------------------------------------------------------------------------------------*/
import type { AppLogEntry } from "./types";

export const PLAYED_DEMOS_STORAGE_KEY = "demotracer.played-demos.v1";
export type PlayedDemos = Record<string, { playedAt: number; clearedAt: number }>;

export function readPlayedDemos(storage: Pick<Storage, "getItem">): PlayedDemos {
  const raw = storage.getItem(PLAYED_DEMOS_STORAGE_KEY);
  if (!raw) return {};
  const value: unknown = JSON.parse(raw);
  if (!value || typeof value !== "object" || Array.isArray(value)) throw new Error("Invalid played demo history");
  for (const [hash, record] of Object.entries(value)) {
    if (!/^[a-f0-9]{64}$/.test(hash) || !record || typeof record !== "object"
      || !Number.isFinite(record.playedAt) || record.playedAt < 0
      || !Number.isFinite(record.clearedAt) || record.clearedAt < 0) throw new Error("Invalid played demo history entry");
  }
  return value as PlayedDemos;
}

export function hasPlayedDemo(history: PlayedDemos, hash: string): boolean {
  const record = history[hash.toLowerCase()];
  return Boolean(record && record.playedAt > record.clearedAt);
}

export function setDemoPlayed(history: PlayedDemos, hash: string, played: boolean, now: number): PlayedDemos {
  const key = hash.toLowerCase();
  if (!/^[a-f0-9]{64}$/.test(key)) throw new Error("Demo SHA-256 is required for playback history");
  const previous = history[key] ?? { playedAt: 0, clearedAt: 0 };
  return { ...history, [key]: played
    ? { ...previous, playedAt: Math.max(now, previous.clearedAt + 1) }
    : { ...previous, clearedAt: Math.max(now, previous.playedAt) } };
}

export function mergePlayedDemoLogs(history: PlayedDemos, entries: readonly AppLogEntry[]): PlayedDemos {
  let next = history;
  for (const entry of entries) {
    if (entry.source !== "server:DemoTracer" || entry.level !== "info") continue;
    const match = /^DTR_PLAYED_DEMO_V1 sha256=([a-f0-9]{64})$/.exec(entry.message);
    if (!match || !Number.isFinite(entry.timestampMs) || entry.timestampMs <= 0) continue;
    const hash = match[1];
    const previous = next[hash] ?? { playedAt: 0, clearedAt: 0 };
    // Re-reading the log tail must not undo a manual reset, including after restart.
    if (entry.timestampMs <= Math.max(previous.playedAt, previous.clearedAt)) continue;
    if (next === history) next = { ...history };
    next[hash] = { ...previous, playedAt: entry.timestampMs };
  }
  return next;
}
