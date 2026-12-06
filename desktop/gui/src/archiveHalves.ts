/*---------------------------------------------------------------------------------------------
 * Copyright (c) 2026 unicbm. All rights reserved.
 * Licensed under the GNU Affero General Public License v3.0 only.
 * See LICENSE in the project root for license information.
 *--------------------------------------------------------------------------------------------*/

interface HalfPlayer {
  steamId: string;
}

interface HalfRound {
  notice?: { matchRound: number; rolledBack: boolean } | null;
  round: number;
  tSteamIds?: readonly string[];
  ctSteamIds?: readonly string[];
}

interface HalfOutcome {
  round: number;
  winnerTeam: string;
}

export type RoundHalfKind = "first" | "second" | "overtime" | "all";

export interface RoundHalfGroup {
  kind: RoundHalfKind;
  /** 1-based overtime period for `overtime` groups. */
  overtimeIndex: number | null;
  rounds: number[];
  /** Side of team A in the group's first round; null when the archive has no side data. */
  teamASide: "t" | "ct" | null;
  /** [team A rounds won, team B rounds won]; null unless every round has a recorded winner. */
  score: [number, number] | null;
}

type Side = "t" | "ct";

function rosterSideInRound(players: readonly HalfPlayer[], round: HalfRound): Side | null {
  const ids = new Set(players.map((player) => player.steamId).filter(Boolean));
  if (ids.size === 0) return null;
  const t = (round.tSteamIds ?? []).filter((id) => ids.has(id)).length;
  const ct = (round.ctSteamIds ?? []).filter((id) => ids.has(id)).length;
  if (t > ct) return "t";
  if (ct > t) return "ct";
  return null;
}

function groupScore(
  rounds: readonly number[],
  winners: ReadonlyMap<number, string>,
): [number, number] | null {
  let a = 0;
  let b = 0;
  for (const round of rounds) {
    const winner = winners.get(round);
    if (winner === "a") a += 1;
    else if (winner === "b") b += 1;
    else if (winner !== "void") return null;
  }
  return [a, b];
}

/**
 * Splits the archive's rounds into halves using only recorded data: a new half
 * starts where team A's side (from each round's T/CT rosters) changes.
 * The first two segments are the regulation halves; every later segment pair
 * (MR3 overtime halves) is merged into one overtime period. Without side data
 * the rounds stay in one ungrouped list.
 */
export function buildRoundHalves(
  rounds: readonly HalfRound[],
  outcomes: readonly HalfOutcome[] | undefined,
  teamA: readonly HalfPlayer[],
): RoundHalfGroup[] {
  const ordered = [...rounds].sort((left, right) => left.round - right.round);
  if (ordered.length === 0) return [];
  const winners = new Map((outcomes ?? []).map((outcome) => [outcome.round, outcome.winnerTeam]));

  for (const round of ordered) {
    if (round.notice) winners.set(round.round, round.notice.rolledBack ? "void" : (outcomes?.find((outcome) => outcome.round === round.notice?.matchRound)?.winnerTeam ?? ""));
  }

  const segments: Array<{ side: Side | null; rounds: number[] }> = [];
  let currentSide: Side | null = null;
  for (const round of ordered) {
    const side = rosterSideInRound(teamA, round);
    const current = segments[segments.length - 1];
    if (!current || (side !== null && currentSide !== null && side !== currentSide)) {
      segments.push({ side, rounds: [round.round] });
    } else {
      current.rounds.push(round.round);
      if (current.side === null) current.side = side;
    }
    if (side !== null) currentSide = side;
  }

  if (ordered[0].round !== 0 || ordered.some((round, index) => round.round !== index) || segments.every((segment) => segment.side === null)) {
    const all = ordered.map((round) => round.round);
    return [{ kind: "all", overtimeIndex: null, rounds: all, teamASide: null, score: groupScore(all, winners) }];
  }

  const groups: RoundHalfGroup[] = [];
  segments.forEach((segment, index) => {
    if (index < 2) {
      groups.push({
        kind: index === 0 ? "first" : "second",
        overtimeIndex: null,
        rounds: segment.rounds,
        teamASide: segment.side,
        score: groupScore(segment.rounds, winners),
      });
      return;
    }
    const period = Math.floor((index - 2) / 2) + 1;
    const last = groups[groups.length - 1];
    if (last && last.kind === "overtime" && last.overtimeIndex === period) {
      last.rounds = [...last.rounds, ...segment.rounds];
      last.score = groupScore(last.rounds, winners);
      return;
    }
    groups.push({
      kind: "overtime",
      overtimeIndex: period,
      rounds: segment.rounds,
      teamASide: segment.side,
      score: groupScore(segment.rounds, winners),
    });
  });
  return groups;
}

/** Score before `round` was played, from recorded winners; null if any earlier round is unrecorded. */
export function scoreBeforeRound(
  round: number,
  rounds: readonly Pick<HalfRound, "round" | "notice">[],
  outcomes: readonly HalfOutcome[] | undefined,
): [number, number] | null {
  const winners = new Map((outcomes ?? []).map((outcome) => [outcome.round, outcome.winnerTeam]));
  if (!Number.isInteger(round) || round < 0) return null;
  const notice = rounds.find((item) => item.round === round)?.notice;
  if (notice) return groupScore(Array.from({ length: notice.matchRound - 1 }, (_, index) => index + 1), winners);
  const earlier = Array.from({ length: round }, (_, index) => index);
  return groupScore(earlier, winners);
}
