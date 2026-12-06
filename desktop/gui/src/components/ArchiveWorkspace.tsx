/*---------------------------------------------------------------------------------------------
 * Copyright (c) 2026 unicbm. All rights reserved.
 * Licensed under the GNU Affero General Public License v3.0 only.
 * See LICENSE in the project root for license information.
 *--------------------------------------------------------------------------------------------*/

import { useEffect, useState, type CSSProperties } from "react";
import { AlertIcon, ChevronIcon, FolderIcon, RefreshIcon } from "../icons";
import type { TextDictionary } from "../i18n";
import { fileName, formatDuration } from "../displayFormat";
import type { InventorySimulatorItem } from "../inventorySimulator";
import { useInventorySimulatorSelection } from "../inventorySimulatorSelection";
import { rosterOpeningSide } from "../openingSide";
import { roundNoticeText, roundReplayWarning, roundStableScore } from "../archiveRoundDisplay";
import { buildRoundHalves, scoreBeforeRound, type RoundHalfGroup } from "../archiveHalves";
import {
  buildReplayRetentionCommand,
  canPrioritizeReplayRoster,
  defaultReplayRetentionOrder,
  moveReplayRetentionPlayer,
  normalizeReplayRetentionOrder,
  orderReplayRoster,
  replayRetentionStorageKey,
  type ReplayRetentionOrders,
} from "../replayRetention";
import type { ConversionSummary, DemoLibraryEntry, Language, ManifestArchive, ManifestArchiveRound, PlayerSummary } from "../types";
import { displayMap, mapArtworkStyle } from "./MapArtwork";
import { useArchiveTeamAvatar } from "./archiveTeamAvatar";
import type { PlaybackPresetOptions } from "../playbackCommand";
import { playbackResultText, type PlaybackResult } from "../playbackResult";
import { PlaybackCommandBuilder } from "./PlaybackCommandBuilder";
import { PlayerAnalysisWorkspace, type PlayerAnalysisTeam } from "./PlayerAnalysisWorkspace";
import { RosterTeam } from "./PlayerRoster";
import type { PlayerSelection } from "../librarySession";
import { SteamAvatar, teamRepresentative, useSteamProfiles } from "./SteamProfile";
import type { CommandMode, CopyTarget } from "./TaskViews";
import { WorkspaceBackButton } from "./WorkspaceBackButton";

interface ArchiveWorkspaceProps {
  playbackResult?: PlaybackResult;
  played: boolean;
  onSetPlayed: (played: boolean) => void;
  words: TextDictionary;
  language: Language;
  archive: ManifestArchive;
  seriesEntries: readonly DemoLibraryEntry[];
  busy: boolean;
  selectedRound: number;
  commandMode: CommandMode;
  playbackPreset: PlaybackPresetOptions;
  copiedTarget: CopyTarget | null;
  selectedPlayer: PlayerSelection | null;
  onSelectRound: (round: number) => void;
  onCommandModeChange: (mode: CommandMode) => void;
  onPlaybackPresetChange: (patch: Partial<PlaybackPresetOptions>) => void;
  onCopy: (value: string, target: CopyTarget) => void;
  onOpenExternal: (url: string) => void;
  onEditCrosshair: (code: string) => void;
  onSyncInventorySimulator: (items: InventorySimulatorItem[], language: Language) => Promise<void>;
  onOpenFolder: () => void;
  onSelectPlayer: (selection: PlayerSelection) => void;
  onClosePlayer: () => void;
  onSelectSeriesMap: (manifestPath: string) => void;
  onBackToLibrary: () => void;
  onReconvert: () => void;
  onAnalyzeSensitivity: () => void;
  analyzingSensitivity: boolean;
}

function sameManifestPath(left: string, right: string): boolean {
  const normalize = (value: string) => value.trim().replace(/\\/g, "/").toLocaleLowerCase();
  return normalize(left) === normalize(right);
}

function formatDate(value: number | null | undefined): string {
  if (!value || !Number.isFinite(value)) return "—";
  return new Intl.DateTimeFormat(document.documentElement.lang || undefined, {
    year: "numeric",
    month: "short",
    day: "numeric",
  }).format(new Date(value));
}

function mapChipName(map: string): string {
  const name = displayMap(map);
  return name.charAt(0) + name.slice(1).toLocaleLowerCase();
}

function platformName(value: string): string {
  return value.toLowerCase() === "faceit" ? "FACEIT" : value;
}

function readReplayRetentionOrders(key: string): Partial<ReplayRetentionOrders> | null {
  try {
    const parsed = JSON.parse(localStorage.getItem(key) || "null") as Partial<ReplayRetentionOrders> | null;
    return parsed && typeof parsed === "object" ? parsed : null;
  } catch {
    return null;
  }
}

function writeReplayRetentionOrders(key: string, value: ReplayRetentionOrders): void {
  try {
    localStorage.setItem(key, JSON.stringify(value));
  } catch {
    // Playback still works when persistent browser storage is unavailable.
  }
}

function cleanTeamName(value: string | null | undefined): string | null {
  const name = value?.trim();
  if (!name) return null;
  const normalized = name.toLowerCase().replace(/[\s_-]+/g, "");
  return ["t", "ct", "terrorist", "terrorists", "counterterrorist", "counterterrorists"].includes(normalized)
    ? null
    : name;
}

function teamNameFromPlayers(archive: ManifestArchive, identity: "a" | "b"): string | null {
  const counts = new Map<string, { name: string; count: number }>();
  for (const player of archive.players) {
    if (player.matchTeam?.toLowerCase() !== identity) continue;
    const name = cleanTeamName(player.teamName);
    if (!name) continue;
    const key = name.toLocaleLowerCase();
    const current = counts.get(key);
    counts.set(key, { name, count: (current?.count ?? 0) + 1 });
  }
  return [...counts.values()].sort((left, right) => right.count - left.count)[0]?.name ?? null;
}

function sameIdentityName(left: string, right: string): boolean {
  return left.localeCompare(right, undefined, { sensitivity: "base" }) === 0;
}

function playerMatchIdentity(
  player: PlayerSummary,
  teamAName: string,
  teamBName: string,
): "a" | "b" | null {
  const explicit = player.matchTeam?.trim().toLowerCase();
  if (explicit === "a" || explicit === "b") return explicit;

  const teamName = cleanTeamName(player.teamName);
  if (!teamName) return null;
  if (sameIdentityName(teamName, teamAName)) return "a";
  if (sameIdentityName(teamName, teamBName)) return "b";
  return null;
}

function adaptArchiveResult(
  archive: ManifestArchive,
  selected: ManifestArchiveRound,
  playableRounds: ManifestArchiveRound[],
  commandRounds: ManifestArchiveRound[],
): ConversionSummary {
  return {
    root: archive.root,
    manifestPath: archive.manifestPath,
    filesWritten: archive.playableFiles,
    validatedFiles: archive.playableFiles,
    outputBytes: archive.outputBytes,
    roundsExported: playableRounds.length,
    voice: {
      requested: archive.voice.sidecars > 0 ? true : archive.voice.requested,
      sidecars: commandRounds.filter((round) => archive.voice.rounds.includes(round.round)).length,
    },
    cosmetics: {
      requested: archive.cosmetics.files > 0 ? true : archive.cosmetics.requested,
      stickerRequested: archive.cosmetics.stickerFiles > 0 ? true : archive.cosmetics.stickerRequested,
      charmRequested: archive.cosmetics.charmFiles > 0 ? true : archive.cosmetics.charmRequested,
      files: commandRounds.reduce((sum, round) => sum + round.cosmeticFiles, 0),
      stickerFiles: commandRounds.reduce((sum, round) => sum + round.stickerFiles, 0),
      charmFiles: commandRounds.reduce((sum, round) => sum + round.charmFiles, 0),
      preset: archive.cosmetics.preset,
    },
    commands: selected.commands,
  };
}

function ArchiveIssues({ archive, words }: { archive: ManifestArchive; words: TextDictionary }) {
  if (archive.issues.length === 0) return null;
  return (
    <details className="archive-issues" open={!archive.playable}>
      <summary>
        <span><AlertIcon size={15} />{words.archiveIssues}</span>
        <strong>{archive.issues.length}</strong>
        <ChevronIcon size={15} />
      </summary>
      <ul>
        {archive.issues.map((issue, index) => (
          <li className={`is-${issue.severity}`} key={`${issue.code}-${issue.round ?? "all"}-${index}`}>
            {issue.round !== undefined && issue.round !== null ? <b>Round {issue.round}</b> : null}
            <span>{issue.message}{issue.path ? <code>{issue.path}</code> : null}</span>
          </li>
        ))}
      </ul>
    </details>
  );
}

export default function ArchiveWorkspace({
  playbackResult,
  played,
  onSetPlayed,
  words,
  language,
  archive,
  seriesEntries,
  busy,
  selectedRound,
  commandMode,
  playbackPreset,
  copiedTarget,
  selectedPlayer,
  onSelectRound,
  onCommandModeChange,
  onPlaybackPresetChange,
  onCopy,
  onOpenExternal,
  onEditCrosshair,
  onSyncInventorySimulator,
  onOpenFolder,
  onSelectPlayer,
  onClosePlayer,
  onSelectSeriesMap,
  onBackToLibrary,
  onReconvert,
  onAnalyzeSensitivity,
  analyzingSensitivity,
}: ArchiveWorkspaceProps) {
  const playableRounds = archive.rounds.filter((round) => round.available);
  const selected = playableRounds.find((round) => round.round === selectedRound) ?? playableRounds[0];
  const selectedIndex = selected
    ? playableRounds.findIndex((round) => round.round === selected.round)
    : -1;
  const sequenceDisabled = Boolean(selected && selected.sequenceLength === 0);
  const effectiveCommandMode: CommandMode = commandMode === "sequence" && (playableRounds.length <= 1 || sequenceDisabled) ? "round" : commandMode;
  const sequenceCount = selected?.sequenceLength ?? 0;
  const commandRounds = selected
    ? effectiveCommandMode === "sequence"
      ? playableRounds.slice(selectedIndex, selectedIndex + sequenceCount)
      : [selected]
    : [];
  const result = selected ? adaptArchiveResult(archive, selected, playableRounds, commandRounds) : null;
  const archiveTitle = archive.displayName || fileName(archive.demoPath) || archive.demoId;
  const currentSeriesEntry = seriesEntries.find((entry) => sameManifestPath(
    entry.manifestPath,
    archive.manifestPath,
  ));
  const teamAName = cleanTeamName(archive.score?.teamA.name) || teamNameFromPlayers(archive, "a") || words.teamA;
  const teamBName = cleanTeamName(archive.score?.teamB.name) || teamNameFromPlayers(archive, "b") || words.teamB;
  const expectedPlayers = Math.max(0, ...playableRounds.map((round) => round.files));
  const rosterPlayers = [...archive.players].sort((left, right) => left.name.localeCompare(right.name));
  const baseTeamARoster = rosterPlayers.filter((player) => playerMatchIdentity(player, teamAName, teamBName) === "a");
  const baseTeamBRoster = rosterPlayers.filter((player) => playerMatchIdentity(player, teamAName, teamBName) === "b");
  const unassignedRoster = rosterPlayers.filter((player) => playerMatchIdentity(player, teamAName, teamBName) === null);
  const matchRounds = archive.score
    ? archive.score.teamA.score + archive.score.teamB.score
    : null;
  const teamASteamIds = defaultReplayRetentionOrder(baseTeamARoster, matchRounds);
  const teamBSteamIds = defaultReplayRetentionOrder(baseTeamBRoster, matchRounds);
  const teamASignature = teamASteamIds.join("|");
  const teamBSignature = teamBSteamIds.join("|");
  const retentionKey = replayRetentionStorageKey(archive.demoSha256 || archive.demoId);
  const [retentionOrders, setRetentionOrders] = useState<ReplayRetentionOrders>({ a: [], b: [] });
  useEffect(() => {
    const stored = readReplayRetentionOrders(retentionKey);
    setRetentionOrders({
      a: normalizeReplayRetentionOrder(teamASteamIds, stored?.a),
      b: normalizeReplayRetentionOrder(teamBSteamIds, stored?.b),
    });
  }, [retentionKey, teamASignature, teamBSignature]);
  const teamARetentionOrder = normalizeReplayRetentionOrder(teamASteamIds, retentionOrders.a);
  const teamBRetentionOrder = normalizeReplayRetentionOrder(teamBSteamIds, retentionOrders.b);
  const teamARoster = orderReplayRoster(baseTeamARoster, teamARetentionOrder);
  const teamBRoster = orderReplayRoster(baseTeamBRoster, teamBRetentionOrder);
  const teamAOpeningSide = rosterOpeningSide(teamARoster, playableRounds);
  const teamBOpeningSide = rosterOpeningSide(teamBRoster, playableRounds);
  const halfGroups = buildRoundHalves(archive.rounds, archive.roundOutcomes, teamARoster);
  const firstHalfGroup = halfGroups.find((group) => group.kind === "first");
  const secondHalfGroup = halfGroups.find((group) => group.kind === "second");
  const scorePair = (pair: readonly [number, number]) => `${pair[0]}:${pair[1]}`;
  const halfScoreFact = firstHalfGroup?.score && secondHalfGroup?.score
    ? `${scorePair(firstHalfGroup.score)} / ${scorePair(secondHalfGroup.score)}`
    : null;
  const sideLabel = (side: "t" | "ct" | null) => side === "t" ? words.t : side === "ct" ? words.ct : null;
  const openingLabel = (side: "t" | "ct" | null) => side === "t" ? words.startsAsT : side === "ct" ? words.startsAsCt : null;
  const firstHalfLine = (team: "a" | "b", side: "t" | "ct" | null): string | null => {
    const label = sideLabel(side);
    const score = firstHalfGroup?.score?.[team === "a" ? 0 : 1];
    return label && score !== undefined
      ? words.firstHalfSummary.replace("{side}", label).replace("{score}", String(score))
      : openingLabel(side);
  };
  const mvpLeader = Math.max(0, ...rosterPlayers.map((player) => player.mvps ?? 0)) || null;
  const adrMax = Math.max(0, ...rosterPlayers.map((player) => {
    const rounds = player.details?.statsRounds ?? matchRounds;
    const damage = player.details?.totalDamage;
    return damage != null && rounds ? damage / rounds : 0;
  })) || null;
  const halfTitle = (group: RoundHalfGroup): string => {
    if (group.kind === "first") return words.firstHalf;
    if (group.kind === "second") return words.secondHalf;
    if (group.kind === "overtime") return words.overtimePeriod.replace("{index}", String(group.overtimeIndex ?? 1));
    return "";
  };
  const setRetentionPriority = (team: "a" | "b", playerIndex: number, priority: number) => {
    const priorityIndex = priority - 1;
    const next: ReplayRetentionOrders = {
      a: team === "a" ? moveReplayRetentionPlayer(teamARetentionOrder, playerIndex, priorityIndex) : teamARetentionOrder,
      b: team === "b" ? moveReplayRetentionPlayer(teamBRetentionOrder, playerIndex, priorityIndex) : teamBRetentionOrder,
    };
    setRetentionOrders(next);
    writeReplayRetentionOrders(retentionKey, next);
  };
  const retentionCommand = buildReplayRetentionCommand({
    a: teamARetentionOrder,
    b: teamBRetentionOrder,
  }, selected ? {
    t: selected.tSteamIds ?? [],
    ct: selected.ctSteamIds ?? [],
  } : null);
  const steamProfiles = useSteamProfiles(rosterPlayers.map((player) => player.steamId));
  const inventorySelection = useInventorySimulatorSelection(
    archive.demoSha256 || archive.demoId,
    onSyncInventorySimulator,
  );
  const teamARepresentative = teamRepresentative(teamAName, teamARoster);
  const teamBRepresentative = teamRepresentative(teamBName, teamBRoster);
  const teamAArchiveAvatar = useArchiveTeamAvatar(currentSeriesEntry, teamARoster, true);
  const teamBArchiveAvatar = useArchiveTeamAvatar(currentSeriesEntry, teamBRoster, true);
  const playerTeams: PlayerAnalysisTeam[] = [
    { id: "a", name: teamAName, players: teamARoster },
    { id: "b", name: teamBName, players: teamBRoster },
    ...(unassignedRoster.length > 0 ? [{ id: "unknown", name: words.unassignedPlayers, players: unassignedRoster }] : []),
  ];

  const renderRoundOption = (round: ManifestArchiveRound) => {
    const active = selected?.round === round.round;
    const winner = round.notice?.rolledBack ? undefined : archive.roundOutcomes?.find((outcome) => outcome.round === (round.notice?.matchRound ?? round.round))?.winnerTeam;
    const hasWinner = winner === "a" || winner === "b";
    const stableScore = roundStableScore(round, baseTeamARoster, baseTeamBRoster, teamAName, teamBName);
    const playableIndex = playableRounds.findIndex((item) => item.round === round.round);
    const continuation = effectiveCommandMode === "sequence"
      && round.available
      && selectedIndex >= 0
      && playableIndex > selectedIndex
      && playableIndex < selectedIndex + sequenceCount;
    const incomplete = round.available && expectedPlayers > 0 && round.files < expectedPlayers;
    const partialText = words.partialRoutes.replace("{count}", String(round.files)).replace("{total}", String(expectedPlayers));
    const stateLabel = active
      ? words.playbackStart
      : continuation
        ? words.inPlaybackRange
        : round.available ? "" : words.unavailable;

    return (
      <button
        className={[
          "archive-round-option",
          active ? "is-start" : "",
          continuation ? "is-continuation" : "",
          round.available ? "" : "is-unavailable",
        ].filter(Boolean).join(" ")}
        type="button"
        aria-pressed={active}
        aria-label={`R${round.round}${stateLabel ? ` · ${stateLabel}` : ""}`}
        title={stableScore ? `${teamAName} ${stableScore[0]} : ${stableScore[1]} ${teamBName}` : undefined}
        disabled={!round.available}
        key={round.round}
        onClick={() => onSelectRound(round.round)}
      >
        <span className="archive-round-number">R{round.notice?.matchRound ?? round.round}</span>
        {roundNoticeText(round.notice, words) && <small>{roundNoticeText(round.notice, words)}</small>}
        {hasWinner ? (
          <span className="archive-round-result" aria-label={winner === "a" ? teamAName : teamBName}>
            <i className={winner === "a" ? "is-winner-a" : ""} />
            <i className={winner === "b" ? "is-winner-b" : ""} />
          </span>
        ) : (
          <span className="archive-round-score" title={stableScore ? `${teamAName} / ${teamBName}` : undefined}>
            {stableScore ? <><b>{stableScore[0]}</b><i>:</i><b>{stableScore[1]}</b></> : "— : —"}
          </span>
        )}
        <span className="archive-round-meta">
          <b>{formatDuration(round.durationSeconds)}</b>
          {round.pistolRound ? <small title={words.pistolRound}>{words.pistolRoundShort}</small> : null}
          {incomplete ? <small className="is-warning" title={partialText}>{round.files}/{expectedPlayers}</small> : null}
        </span>
      </button>
    );
  };

  const previousRound = selectedIndex > 0 ? playableRounds[selectedIndex - 1] : null;
  const nextRound = selectedIndex >= 0 && selectedIndex < playableRounds.length - 1 ? playableRounds[selectedIndex + 1] : null;
  const selectedGroup = selected ? halfGroups.find((group) => group.rounds.includes(selected.round)) : undefined;
  const selectedBefore = selected ? scoreBeforeRound(selected.round, archive.rounds, archive.roundOutcomes) : null;
  const selectedFacts = selected ? [
    selectedGroup && selectedGroup.kind !== "first" && selectedGroup.kind !== "all" && selectedGroup.rounds[0] === selected.round
      ? words.roundFirstOfHalf.replace("{half}", halfTitle(selectedGroup))
      : null,
    formatDuration(selected.durationSeconds),
    selectedBefore ? words.roundScoreBefore.replace("{score}", `${selectedBefore[0]} : ${selectedBefore[1]}`) : null,
  ].filter(Boolean).join(" · ") : "";
  const replayScopeBeforePlant = Boolean(selected?.cutReason && /^before_bomb_plant_tick_\d+$/.test(selected.cutReason));

  if (selectedPlayer !== null) {
    return (
      <PlayerAnalysisWorkspace
        words={words}
        language={language}
        matchTitle={archiveTitle}
        mapName={mapChipName(archive.map)}
        teams={playerTeams}
        steamProfiles={steamProfiles}
        selectedPlayer={selectedPlayer}
        copiedTarget={copiedTarget}
        onSelectPlayer={onSelectPlayer}
        onBack={onClosePlayer}
        onCopy={onCopy}
        onOpenExternal={onOpenExternal}
        onEditCrosshair={onEditCrosshair}
        inventorySelection={inventorySelection}
        onAnalyzeSensitivity={onAnalyzeSensitivity}
        analyzingSensitivity={analyzingSensitivity}
        sensitivityDisabled={busy}
      />
    );
  }

  return (
    <section className="archive-workspace" aria-label={archiveTitle} style={mapArtworkStyle(archive.map)}>
      <header className="archive-toolbar">
        <div className="archive-toolbar-context">
          <WorkspaceBackButton label={words.backToLibrary} onClick={onBackToLibrary} />
          {seriesEntries.length > 1 ? (
            <nav className="archive-series-switcher" aria-label={words.seriesMapNavigation}>
              {seriesEntries.map((entry) => {
                const current = sameManifestPath(entry.manifestPath, archive.manifestPath);
                const mapName = displayMap(entry.map);
                return (
                  <button
                    className={current ? "is-current" : ""}
                    type="button"
                    aria-current={current ? "page" : undefined}
                    aria-label={`${words.openArchive}: ${mapName}`}
                    title={mapName}
                    disabled={busy || current || entry.compatibility === "unsupported"}
                    onClick={() => onSelectSeriesMap(entry.manifestPath)}
                    key={entry.manifestPath}
                  >
                    <strong>{mapName}</strong>
                  </button>
                );
              })}
            </nav>
          ) : null}
        </div>
        <div className="archive-toolbar-actions">
          <button type="button" className="secondary-button" aria-pressed={played}
            title={played ? words.clearDemoPlayed : words.markDemoPlayed} onClick={() => onSetPlayed(!played)}>
            {played ? words.demoPlayed : words.demoNotPlayed}
          </button>
          {!busy ? (
            <details className="archive-actions-menu">
              <summary>
                <span>{words.archiveContextMenu}</span><ChevronIcon size={14} />
              </summary>
              <div>
                <button type="button" onClick={onOpenFolder}>
                  <FolderIcon size={15} /><span>{words.openFolder}</span>
                </button>
                <button type="button" onClick={onReconvert} title={words.reconvertArchiveHelp}>
                  <RefreshIcon size={15} /><span>{words.reconvertArchive}</span>
                </button>
              </div>
            </details>
          ) : null}
        </div>
      </header>

      <section className="archive-match-hero">
        <div className="archive-match-summary">
          <div className={`archive-scoreboard is-${archive.score?.status || "unknown"}`}>
            <div className="archive-score-team is-team-a">
              <div className="archive-team-label"><strong title={teamAName}>{teamAName}</strong>{firstHalfLine("a", teamAOpeningSide) ? <small>{firstHalfLine("a", teamAOpeningSide)}</small> : null}</div>
              {teamARepresentative ? <SteamAvatar overrideUrl={teamAArchiveAvatar} profile={steamProfiles.get(teamARepresentative.steamId)} fallbackName={teamARepresentative.name} playerColor={teamARepresentative.playerColor} size="hero" /> : null}
            </div>
            <div className="archive-scoreline" title={archive.score?.status === "snapshot" ? words.archiveScoreSnapshot : archive.score?.status === "completed" ? words.completedScore : undefined} aria-label={archive.score ? `${teamAName} ${archive.score.teamA.score} : ${archive.score.teamB.score} ${teamBName}` : words.scoreUnavailable}>
              <span className="archive-score-numbers">
                {archive.score ? (
                  <>
                    <b className={archive.score.teamA.score < archive.score.teamB.score ? "is-losing" : undefined}>{archive.score.teamA.score}</b>
                    <i>:</i>
                    <b className={archive.score.teamB.score < archive.score.teamA.score ? "is-losing" : undefined}>{archive.score.teamB.score}</b>
                  </>
                ) : <em>— : —</em>}
              </span>
              {archive.score?.status === "completed" ? <small>{words.scoreAtDemoEnd}</small> : null}
            </div>
            <div className="archive-score-team is-team-b">
              {teamBRepresentative ? <SteamAvatar overrideUrl={teamBArchiveAvatar} profile={steamProfiles.get(teamBRepresentative.steamId)} fallbackName={teamBRepresentative.name} playerColor={teamBRepresentative.playerColor} size="hero" /> : null}
              <div className="archive-team-label"><strong title={teamBName}>{teamBName}</strong>{firstHalfLine("b", teamBOpeningSide) ? <small>{firstHalfLine("b", teamBOpeningSide)}</small> : null}</div>
            </div>
          </div>
          <dl className="archive-match-facts">
            <div><dt>{words.map}</dt><dd>{mapChipName(archive.map)}</dd></div>
            <div><dt>{words.demoSource}</dt><dd>{archive.demoSource ? platformName(archive.demoSource.name) : "—"}</dd></div>
            <div><dt>{words.demoFileTime}</dt><dd>{formatDate(archive.sourceModifiedAtMs)}</dd></div>
            <div><dt>{words.rounds} / {words.demoDuration}</dt><dd>{[words.archiveRoundsShort.replace("{count}", String(matchRounds ?? archive.rounds.length)), formatDuration(archive.durationSeconds)].filter(Boolean).join(" · ")}</dd></div>
            {halfScoreFact ? <div className="is-labeled"><dt>{words.halfScoreFact}</dt><dd>{halfScoreFact}</dd></div> : null}
          </dl>
        </div>
      </section>

      <div className="archive-split-view">
        <div className="archive-detail-main">
      {rosterPlayers.length > 0 ? (
        <section className="archive-roster" aria-label={words.matchRoster}>
          <div className="archive-roster-grid">
            <RosterTeam teamId="a" name={teamAName} players={teamARoster} words={words} mvpLeader={mvpLeader} adrMax={adrMax} matchRounds={matchRounds} steamProfiles={steamProfiles} retentionPriority={canPrioritizeReplayRoster(teamASteamIds)} onSetPlayerPriority={(playerIndex, priority) => setRetentionPriority("a", playerIndex, priority)} onSelectPlayer={onSelectPlayer} onCopy={onCopy} onOpenExternal={onOpenExternal} />
            <RosterTeam teamId="b" name={teamBName} players={teamBRoster} words={words} mvpLeader={mvpLeader} adrMax={adrMax} matchRounds={matchRounds} className="is-team-b" steamProfiles={steamProfiles} retentionPriority={canPrioritizeReplayRoster(teamBSteamIds)} onSetPlayerPriority={(playerIndex, priority) => setRetentionPriority("b", playerIndex, priority)} onSelectPlayer={onSelectPlayer} onCopy={onCopy} onOpenExternal={onOpenExternal} />
            {unassignedRoster.length > 0 ? (
              <RosterTeam teamId="unknown" name={words.unassignedPlayers} players={unassignedRoster} words={words} matchRounds={matchRounds} className="is-unassigned" steamProfiles={steamProfiles} onSelectPlayer={onSelectPlayer} onCopy={onCopy} onOpenExternal={onOpenExternal} />
            ) : null}
          </div>
        </section>
      ) : null}

        <section className="archive-round-pane" aria-label={words.roundTimeline}>
          {archive.roundOutcomes?.some((outcome) => outcome.winnerTeam === "a" || outcome.winnerTeam === "b") ? (
            <div className="archive-round-legend">
              <span className="is-team-a" title={teamAName}>{teamAName}</span>
              <span className="is-team-b" title={teamBName}>{teamBName}</span>
            </div>
          ) : null}

          <div className="archive-round-groups" role="group" aria-label={words.choosePlaybackStart}>
            {halfGroups.map((group) => {
              const byRound = new Map(archive.rounds.map((round) => [round.round, round]));
              return (
                <div className={`archive-round-group is-${group.kind}`} aria-label={halfTitle(group) || undefined} style={{ "--round-count": group.rounds.length } as CSSProperties} key={`${group.kind}-${group.rounds[0]}`}>
                  <div className="archive-round-list">
                    {group.rounds.map((number) => byRound.get(number)).filter((round): round is ManifestArchiveRound => Boolean(round)).map(renderRoundOption)}
                  </div>
                </div>
              );
            })}
            {archive.rounds.length === 0 ? (
              <div className="archive-empty-state">
                <AlertIcon size={18} />
                <span>{words.noArchiveRounds}</span>
              </div>
            ) : null}
          </div>
        </section>


        </div>

        <aside className="archive-playback-pane" aria-label={words.playDemoCommand}>
          {result && selected ? (
            <>
              <PlaybackCommandBuilder
                words={words}
                result={result}
                map={archive.map}
                options={playbackPreset}
                commandMode={effectiveCommandMode}
                sequenceDisabled={sequenceDisabled}
                copied={copiedTarget === "playback"}
                retentionCommand={retentionCommand}
                onOptionsChange={onPlaybackPresetChange}
                onCommandModeChange={onCommandModeChange}
                onCopy={(command) => onCopy(command, "playback")}
                lastResult={playbackResult ? {
                  time: new Date(playbackResult.timestampMs).toLocaleString(language === "zh" ? "zh-CN" : "en-US"),
                  message: playbackResultText(playbackResult, words),
                } : undefined}
                roundPanel={(
                  <div className="archive-round-panel">
                    <div className="archive-selected-round">
                      <div className="archive-selected-round-title">
                        <strong>R{selected.notice?.matchRound ?? selected.round}</strong>
                        {roundNoticeText(selected.notice, words)}
                        {selected.pistolRound ? <span>{words.pistolRound}</span> : null}
                      </div>
                      {selectedFacts ? <p>{selectedFacts}</p> : null}
                    </div>
                    <div className="archive-round-stepper">
                      <button type="button" className="secondary-button" disabled={!previousRound} onClick={() => previousRound && onSelectRound(previousRound.round)}>
                        <span aria-hidden="true">←</span>{words.previousRound}
                      </button>
                      <button type="button" className="secondary-button" disabled={!nextRound} onClick={() => nextRound && onSelectRound(nextRound.round)}>
                        {words.nextRound}<span aria-hidden="true">→</span>
                      </button>
                    </div>
                    {replayScopeBeforePlant ? (
                      <p className="archive-replay-scope"><span>{words.replayScope}</span><b>{words.roundReplayCutBeforePlant}</b></p>
                    ) : null}
                  </div>
                )}
              />

              {selected.cutReason && !replayScopeBeforePlant ? <p className="archive-replay-warning">{roundReplayWarning(selected.cutReason, words)}</p> : null}
              <ArchiveIssues archive={archive} words={words} />

            </>
          ) : (
            <div className="archive-no-playable">
              <AlertIcon size={20} />
              <strong>{archive.compatibility === "unsupported" ? words.archiveVersionUnsupported : words.noPlayableRounds}</strong>
              <p>{words.archivePlaybackRecovery}</p>
              <button className="secondary-button" type="button" disabled={busy} onClick={onReconvert}>
                <RefreshIcon size={15} />{words.reconvertArchive}
              </button>
              <ArchiveIssues archive={archive} words={words} />
            </div>
          )}
        </aside>
      </div>
    </section>
  );
}
