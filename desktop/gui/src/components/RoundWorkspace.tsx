/*---------------------------------------------------------------------------------------------
 * Copyright (c) 2026 unicbm. All rights reserved.
 * Licensed under the GNU Affero General Public License v3.0 only.
 * See LICENSE in the project root for license information.
 *--------------------------------------------------------------------------------------------*/

import { Alert, Group, Switch, Text } from "@mantine/core";
import type { TextDictionary } from "../i18n";
import type { AnalysisResult, RoundInfo } from "../types";
import { AlertIcon, ClockIcon, ReplayIcon } from "../icons";
import { formatDuration } from "../displayFormat";
import { MapArtwork, mapArtworkStyle, mapChipName } from "./MapArtwork";
import { RoundTable, type RoundTableLabels } from "./RoundTable";
import "./round-workspace.css";

interface RoundWorkspaceProps {
  words: TextDictionary;
  analysis: AnalysisResult;
  selectedRounds: Set<number>;
  allowSuspicious: boolean;
  convertPending: boolean;
  onSelectRounds: (rounds: RoundInfo[], selected: boolean) => void;
  onRestoreRecommended: () => void;
  onClearSelection: () => void;
  onAllowSuspiciousChange: (checked: boolean) => void;
  formatNumber: (value: number) => string;
}

export function RoundWorkspace({
  words,
  analysis,
  selectedRounds,
  allowSuspicious,
  convertPending,
  onSelectRounds,
  onRestoreRecommended,
  onClearSelection,
  onAllowSuspiciousChange,
  formatNumber,
}: RoundWorkspaceProps) {
  const counts = { recommended: 0, partial: 0, suspicious: 0 };
  let duration = 0;
  for (const round of analysis.rounds) {
    counts[round.status]++;
    if (selectedRounds.has(round.round)) duration += round.durationSeconds;
  }
  const labels: RoundTableLabels = {
    caption: words.rounds,
    select: words.selectColumn,
    selectAll: words.selectAvailableRounds,
    round: words.roundColumn,
    duration: words.durationColumn,
    teams: words.teamsColumn,
    status: words.statusColumn,
    problems: words.issuesColumn,
    recommended: words.recommended,
    partial: words.partial,
    suspicious: words.suspicious,
    noProblems: words.noIssues,
    playerDisconnected: words.playerDisconnected,
    rolledBackRound: words.rolledBackRound,
    replayedRound: words.replayedRound,
    suspiciousLocked: words.suspiciousLocked,
  };
  const limitedReplay = analysis.replayInput.status === "limited";
  const missingReplayInputs = [
    analysis.replayInput.commandRows === 0 ? words.limitedReplayMissingCommands : null,
    analysis.replayInput.actionRows === 0 ? words.limitedReplayMissingActions : null,
    analysis.replayInput.subtickRows === 0 ? words.limitedReplayMissingSubticks : null,
    analysis.replayInput.attackHistoryRows === 0 ? words.limitedReplayMissingAttackHistory : null,
  ].filter((label): label is string => Boolean(label));
  return (
    <section className="round-workspace" aria-label={words.rounds}>
      <div className="round-selection-panel">
        <header className="round-selection-heading" style={mapArtworkStyle(analysis.map)}>
          <MapArtwork map={analysis.map} loading="eager" />
          <div className="round-source">
            <h1>{words.roundSelectionTitle}</h1>
            <div>
              <strong>{mapChipName(analysis.map)}</strong>
              <span title={analysis.sourcePath}>{analysis.fileName}</span>
            </div>
          </div>
          <div className="round-summary" aria-live="polite">
            <strong>{words.selectedCount.replace("{count}", formatNumber(selectedRounds.size))}</strong>
            <span><ClockIcon size={14} />{formatDuration(duration)}</span>
          </div>
        </header>

        <div className="round-tools" role="group" aria-label={words.adjustRoundSelection}>
          <button className="secondary-button" type="button" disabled={convertPending} onClick={onRestoreRecommended}>
            <ReplayIcon size={15} />{words.restoreRecommended}
          </button>
          <button className="text-button" type="button" disabled={convertPending || !selectedRounds.size} onClick={onClearSelection}>
            {words.clearSelection}
          </button>
          <div className="round-breakdown">
            <span className="is-recommended">{words.recommended} {formatNumber(counts.recommended)}</span>
            {counts.partial > 0 ? <span className="is-partial">{words.partial} {formatNumber(counts.partial)}</span> : null}
            {counts.suspicious > 0 ? (
              <Switch
                className="app-switch round-suspicious-switch"
                size="sm"
                withThumbIndicator={false}
                color="var(--accent)"
                label={`${words.allowSuspicious} (${formatNumber(counts.suspicious)})`}
                labelPosition="left"
                checked={allowSuspicious}
                disabled={convertPending}
                onChange={(event) => onAllowSuspiciousChange(event.currentTarget.checked)}
              />
            ) : null}
          </div>
        </div>

        <div className="round-list">
          {limitedReplay ? (
            <Alert
              className="round-replay-warning"
              color="yellow"
              variant="light"
              radius="md"
              icon={<AlertIcon size={18} />}
              title={words.limitedReplayTitle}
            >
              <Text size="sm">{words.limitedReplayBody}</Text>
              <Group gap={6} mt="xs" wrap="wrap" aria-label={words.limitedReplayMissingLabel}>
                <Text size="xs" c="dimmed">{words.limitedReplayMissingLabel}:</Text>
                {missingReplayInputs.map((label, index) => (
                  <Group gap={6} wrap="nowrap" key={label}>
                    {index > 0 ? <Text size="xs" c="dimmed" aria-hidden="true">·</Text> : null}
                    <Text size="xs" fw={500}>{label}</Text>
                  </Group>
                ))}
              </Group>
            </Alert>
          ) : null}

          <RoundTable
            key={analysis.analysisId}
            labels={labels}
            rounds={analysis.rounds}
            selectedRounds={selectedRounds}
            allowSuspicious={allowSuspicious}
            disabled={convertPending}
            onSelectRounds={onSelectRounds}
          />
        </div>
      </div>
    </section>
  );
}
