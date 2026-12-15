/*---------------------------------------------------------------------------------------------
 * Copyright (c) 2026 unicbm. All rights reserved.
 * Licensed under the GNU Affero General Public License v3.0 only.
 * See LICENSE in the project root for license information.
 *--------------------------------------------------------------------------------------------*/

import { useRef } from "react";
import { Checkbox, Table } from "@mantine/core";
import type { RoundInfo } from "../types";
import { roundNoticeText } from "../archiveRoundDisplay";
import { formatDuration } from "../displayFormat";
import { navigateCheckboxes } from "./listNavigation";

export interface RoundTableLabels {
  caption: string;
  select: string;
  selectAll: string;
  round: string;
  duration: string;
  teams: string;
  status: string;
  problems: string;
  recommended: string;
  partial: string;
  suspicious: string;
  noProblems: string;
  playerDisconnected: string;
  rolledBackRound: string;
  replayedRound: string;
  suspiciousLocked: string;
}

interface RoundTableProps {
  labels: RoundTableLabels;
  rounds: RoundInfo[];
  selectedRounds: Set<number>;
  allowSuspicious: boolean;
  disabled: boolean;
  onSelectRounds: (rounds: RoundInfo[], selected: boolean) => void;
}

export function RoundTable({
  labels,
  rounds,
  selectedRounds,
  allowSuspicious,
  disabled,
  onSelectRounds,
}: RoundTableProps) {
  const anchor = useRef<number | null>(null);
  const available = rounds.filter((r) => allowSuspicious || r.status !== "suspicious");
  const checked = available.filter((r) => selectedRounds.has(r.round)).length;
  const allChecked = available.length > 0 && checked === available.length;

  function toggle(round: RoundInfo, extend: boolean) {
    const from = extend ? available.findIndex((r) => r.round === anchor.current) : -1;
    const to = available.indexOf(round);
    if (to < 0 || disabled) return;
    anchor.current = round.round;
    const range = from < 0 ? [round] : available.slice(Math.min(from, to), Math.max(from, to) + 1);
    onSelectRounds(range, !selectedRounds.has(round.round));
  }

  return (
    <Table className="round-mantine-table" tabularNums>
      <Table.Caption className="sr-only">{labels.caption}</Table.Caption>
      <Table.Thead>
        <Table.Tr>
          <Table.Th>
            <Checkbox
              size="sm"
              color="var(--accent)"
              aria-label={labels.selectAll}
              title={labels.selectAll}
              checked={allChecked}
              indeterminate={checked > 0 && !allChecked}
              disabled={disabled || !available.length}
              onChange={(event) => {
                anchor.current = null;
                onSelectRounds(available, event.currentTarget.checked);
              }}
            />
          </Table.Th>
          <Table.Th>{labels.round}</Table.Th>
          <Table.Th>{labels.duration}</Table.Th>
          <Table.Th>{labels.teams}</Table.Th>
          <Table.Th>{labels.status}</Table.Th>
          <Table.Th className="round-issues">{labels.problems}</Table.Th>
        </Table.Tr>
      </Table.Thead>
      <Table.Tbody onKeyDown={navigateCheckboxes}>
        {rounds.map((round) => {
          const notes = [roundNoticeText(round.notice, labels), ...round.problems].filter(Boolean).join(" · ");
          const suspicious = round.status === "suspicious";
          const partial = round.status === "partial";
          const selectionDisabled = suspicious && !allowSuspicious;
          const selected = selectedRounds.has(round.round);
          const statusLabel = suspicious ? labels.suspicious : partial ? labels.partial : labels.recommended;
          const matchRound = round.notice?.matchRound ?? round.round;
          return (
            <Table.Tr
              key={round.round}
              data-selected={selected}
              data-disabled={disabled || selectionDisabled}
              title={selectionDisabled ? labels.suspiciousLocked : undefined}
              onClick={(event) => {
                if (!(event.target instanceof HTMLInputElement)) toggle(round, event.shiftKey);
              }}
            >
              <Table.Td>
                <Checkbox
                  size="sm"
                  color="var(--accent)"
                  data-round-select="true"
                  data-round-number={round.round}
                  checked={selected}
                  disabled={disabled || selectionDisabled}
                  aria-label={`${labels.select} ${labels.round} ${matchRound}, ${statusLabel}${selectionDisabled ? `, ${labels.suspiciousLocked}` : ""}`}
                  title={selectionDisabled ? labels.suspiciousLocked : undefined}
                  onChange={(event) => toggle(round, (event.nativeEvent as MouseEvent).shiftKey)}
                />
              </Table.Td>
              <Table.Th scope="row">
                {String(matchRound).padStart(2, "0")}
              </Table.Th>
              <Table.Td>{formatDuration(round.durationSeconds) ?? "—"}</Table.Td>
              <Table.Td>{round.tPlayers}v{round.ctPlayers}</Table.Td>
              <Table.Td>
                <span className={`round-state is-${round.status}`}>{statusLabel}</span>
                {notes ? <span className="round-inline-issues">{notes}</span> : null}
              </Table.Td>
              <Table.Td className="round-issues">{notes || labels.noProblems}</Table.Td>
            </Table.Tr>
          );
        })}
      </Table.Tbody>
    </Table>
  );
}
