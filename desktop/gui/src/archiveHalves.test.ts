/*---------------------------------------------------------------------------------------------
 * Copyright (c) 2026 unicbm. All rights reserved.
 * Licensed under the GNU Affero General Public License v3.0 only.
 * See LICENSE in the project root for license information.
 *--------------------------------------------------------------------------------------------*/

import assert from "node:assert/strict";
import test from "node:test";
import { buildRoundHalves, scoreBeforeRound } from "./archiveHalves.ts";

const teamA = ["1", "2", "3", "4", "5"].map((steamId) => ({ steamId }));
const teamB = ["6", "7", "8", "9", "10"];

function makeRounds(count: number, sideOf: (round: number) => "t" | "ct" | null) {
  return Array.from({ length: count }, (_, round) => {
    const side = sideOf(round);
    const a = teamA.map((player) => player.steamId);
    return {
      round,
      tSteamIds: side === "t" ? a : side === "ct" ? teamB : undefined,
      ctSteamIds: side === "t" ? teamB : side === "ct" ? a : undefined,
    };
  });
}

const regulationSide = (round: number) => (round < 12 ? "t" : "ct");

test("splits a regulation match at the recorded side swap", () => {
  const rounds = makeRounds(22, regulationSide);
  const outcomes = rounds.map((round) => ({ round: round.round, winnerTeam: round.round % 2 === 0 ? "a" : "b" }));
  const groups = buildRoundHalves(rounds, outcomes, teamA);
  assert.deepEqual(groups.map((group) => [group.kind, group.rounds.length, group.teamASide]), [
    ["first", 12, "t"],
    ["second", 10, "ct"],
  ]);
  assert.deepEqual(groups[0].score, [6, 6]);
  assert.deepEqual(groups[1].score, [5, 5]);
});

test("merges overtime halves into one period and keeps 24 regulation rounds", () => {
  const rounds = makeRounds(30, (round) => {
    if (round < 12) return "t";
    if (round < 24) return "ct";
    return Math.floor((round - 24) / 3) % 2 === 0 ? "t" : "ct";
  });
  const outcomes = rounds.map((round) => ({ round: round.round, winnerTeam: "a" }));
  const groups = buildRoundHalves(rounds, outcomes, teamA);
  assert.deepEqual(groups.map((group) => [group.kind, group.overtimeIndex, group.rounds.length]), [
    ["first", null, 12],
    ["second", null, 12],
    ["overtime", 1, 6],
  ]);
  assert.deepEqual(groups[2].score, [6, 0]);
});

test("does not invent halves or scores when side or outcome data is missing", () => {
  const noSides = makeRounds(10, () => null);
  const [only] = buildRoundHalves(noSides, undefined, teamA);
  assert.equal(only.kind, "all");
  assert.equal(only.score, null);

  const rounds = makeRounds(14, regulationSide);
  const partial = rounds.slice(0, 13).map((round) => ({ round: round.round, winnerTeam: "a" }));
  const groups = buildRoundHalves(rounds, partial, teamA);
  assert.deepEqual(groups[0].score, [12, 0]);
  assert.equal(groups[1].score, null);
});

test("scoreBeforeRound only reports scores backed by every earlier outcome", () => {
  const rounds = makeRounds(5, regulationSide);
  const outcomes = [
    { round: 0, winnerTeam: "a" },
    { round: 1, winnerTeam: "b" },
    { round: 2, winnerTeam: "a" },
  ];
  assert.deepEqual(scoreBeforeRound(0, rounds, outcomes), [0, 0]);
  assert.deepEqual(scoreBeforeRound(3, rounds, outcomes), [2, 1]);
  assert.equal(scoreBeforeRound(4, rounds, outcomes), null);
});

 test("partial archives do not invent a first half or reset the score", () => {
  const rounds = makeRounds(14, regulationSide);
  const outcomes = rounds.map(({round}) => ({round, winnerTeam: round < 8 ? "a" : "b"}));
  const partial = rounds.slice(12);
  assert.equal(buildRoundHalves(partial, outcomes, teamA)[0].kind, "all");
  assert.deepEqual(scoreBeforeRound(12, partial, outcomes), [8, 4]);
  assert.equal(scoreBeforeRound(12, partial, outcomes.slice(12)), null);
});

test("both attempts stay visible and only the replay adds a point", () => {
  const rounds = makeRounds(4, () => "t").map((round, index) => ({
    ...round,
    notice: { matchRound: [1, 2, 2, 3][index], rolledBack: index === 1 },
  }));
  const outcomes = [
    { round: 1, winnerTeam: "b" },
    { round: 2, winnerTeam: "a" },
    { round: 3, winnerTeam: "a" },
  ];
  const [half] = buildRoundHalves(rounds, outcomes, teamA);
  assert.deepEqual(half.rounds, [0, 1, 2, 3]);
  assert.deepEqual(half.score, [2, 1]);
  assert.deepEqual(scoreBeforeRound(1, rounds, outcomes), [0, 1]);
  assert.deepEqual(scoreBeforeRound(2, rounds, outcomes), [0, 1]);
});
