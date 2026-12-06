/*---------------------------------------------------------------------------------------------
 * Copyright (c) 2026 unicbm. All rights reserved.
 * Licensed under the GNU Affero General Public License v3.0 only.
 * See LICENSE in the project root for license information.
 *--------------------------------------------------------------------------------------------*/

import type { TextDictionary } from "./i18n";
import type { RoundNotice, ManifestArchiveRound, PlayerSummary } from "./types";

export function roundNoticeText(notice: RoundNotice | null | undefined, labels: Pick<TextDictionary, "playerDisconnected" | "rolledBackRound" | "replayedRound">): string {
  if (!notice) return "";
  return [notice.disconnected && labels.playerDisconnected, notice.rolledBack && labels.rolledBackRound, notice.replayed && labels.replayedRound].filter(Boolean).join(" · ");
}

export function roundStableScore(
  round: Pick<ManifestArchiveRound, "scoreboard" | "tSteamIds" | "ctSteamIds">,
  teamA: readonly Pick<PlayerSummary, "steamId">[],
  teamB: readonly Pick<PlayerSummary, "steamId">[],
  teamAName: string,
  teamBName: string,
): [number, number] | null {
  const scoreboard = round.scoreboard;
  if (!scoreboard) return null;
  const tIds = new Set(round.tSteamIds);
  const ctIds = new Set(round.ctSteamIds);
  const side = (players: readonly Pick<PlayerSummary, "steamId">[]) => {
    const t = players.some((player) => tIds.has(player.steamId));
    const ct = players.some((player) => ctIds.has(player.steamId));
    return t && ct ? "conflict" : t ? "t" : ct ? "ct" : null;
  };
  const aSide = side(teamA);
  const bSide = side(teamB);
  if (aSide === "conflict" || bSide === "conflict" || (aSide && aSide === bSide)) return null;
  if (aSide === "t" || bSide === "ct") return [scoreboard.tScore, scoreboard.ctScore];
  if (aSide === "ct" || bSide === "t") return [scoreboard.ctScore, scoreboard.tScore];

  // Older archives may lack per-round roster IDs; retain their named-team mapping.
  const first = scoreboard.tTeamName?.trim();
  const second = scoreboard.ctTeamName?.trim();
  if (!first || !second) return null;
  const same = (left: string, right: string) => left.localeCompare(right, undefined, { sensitivity: "base" }) === 0;
  if (same(first, second) || same(teamAName, teamBName)) return null;
  if (same(first, teamAName) && same(second, teamBName)) return [scoreboard.tScore, scoreboard.ctScore];
  if (same(first, teamBName) && same(second, teamAName)) return [scoreboard.ctScore, scoreboard.tScore];
  return null;
}

export function roundReplayWarning(reason: string | null | undefined, words: TextDictionary): string | null {
  if (!reason) return null;
  const plant = /^before_bomb_plant_tick_(\d+)$/.exec(reason);
  return plant
    ? words.roundReplayCutBeforePlant.replace("{tick}", plant[1])
    : words.roundReplayTruncated.replace("{reason}", reason);
}
