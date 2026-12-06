/*---------------------------------------------------------------------------------------------
 * Copyright (c) 2026 unicbm. All rights reserved.
 * Licensed under the GNU Affero General Public License v3.0 only.
 * See LICENSE in the project root for license information.
 *--------------------------------------------------------------------------------------------*/

import assert from "node:assert/strict";
import { describe, it } from "node:test";
import { roundReplayWarning, roundStableScore } from "./archiveRoundDisplay.ts";
import { TEXT } from "./i18n.ts";

const a = [{ steamId: "1" }, { steamId: "2" }];
const b = [{ steamId: "3" }, { steamId: "4" }];
const scoreboard = { tScore: 8, ctScore: 4, tTeamName: "TERRORIST", ctTeamName: "CT" };

describe("archive round scores", () => {
  it("maps community-server side labels by roster, including halftime swaps", () => {
    assert.deepEqual(roundStableScore({ scoreboard, tSteamIds: ["1", "2"], ctSteamIds: ["3", "4"] }, a, b, "Team A", "Team B"), [8, 4]);
    assert.deepEqual(roundStableScore({ scoreboard, tSteamIds: ["3", "4"], ctSteamIds: ["1", "2"] }, a, b, "Team A", "Team B"), [4, 8]);
  });

  it("keeps zero scores and works with missing names and partial exported rosters", () => {
    assert.deepEqual(roundStableScore({ scoreboard: { tScore: 0, ctScore: 0 }, tSteamIds: ["1"], ctSteamIds: ["3"] }, a, b, "Team A", "Team B"), [0, 0]);
  });

  it("retains name mapping for archives without round rosters", () => {
    assert.deepEqual(roundStableScore({ scoreboard: { ...scoreboard, tTeamName: " Bravo ", ctTeamName: "alpha" } }, [], [], "Alpha", "Bravo"), [4, 8]);
  });

  it("maps scores when only one side was exported", () => {
    assert.deepEqual(roundStableScore({ scoreboard, ctSteamIds: ["1", "2"] }, a, b, "Team A", "Team B"), [4, 8]);
    assert.deepEqual(roundStableScore({ scoreboard, tSteamIds: ["3", "4"] }, a, b, "Team A", "Team B"), [4, 8]);
  });

  it("does not invent scores or guess ambiguous identities", () => {
    assert.equal(roundStableScore({}, a, b, "Team A", "Team B"), null);
    assert.equal(roundStableScore({ scoreboard }, a, b, "Team A", "Team B"), null);
    assert.equal(roundStableScore({ scoreboard, tSteamIds: ["1", "3"], ctSteamIds: ["2", "4"] }, a, b, "Team A", "Team B"), null);
    assert.equal(roundStableScore({ scoreboard: { ...scoreboard, tTeamName: "Team", ctTeamName: "Team" } }, [], [], "Team", "Team"), null);
  });
});

describe("archive replay cut reasons", () => {
  it("labels intentional pre-plant playback without suggesting archive damage", () => {
    for (const language of ["zh", "en"] as const) {
      const text = roundReplayWarning("before_bomb_plant_tick_6442", TEXT[language]);
      assert.equal(text, language === "zh" ? "下包前回放" : "Pre-plant playback");
      assert.ok(!text?.includes("before_bomb_plant_tick_"));
    }
  });

  it("preserves unknown reasons and shows nothing for uncut rounds", () => {
    assert.ok(roundReplayWarning("future_cut_reason", TEXT.zh)?.includes("future_cut_reason"));
    assert.equal(roundReplayWarning(null, TEXT.zh), null);
    assert.equal(roundReplayWarning(undefined, TEXT.en), null);
  });
});
