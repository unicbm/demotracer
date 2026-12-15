/*---------------------------------------------------------------------------------------------
 * Copyright (c) 2026 unicbm. All rights reserved.
 * Licensed under the GNU Affero General Public License v3.0 only.
 * See LICENSE in the project root for license information.
 *--------------------------------------------------------------------------------------------*/

import {
  type KeyboardEvent as ReactKeyboardEvent,
  type MouseEvent as ReactMouseEvent,
  type ReactNode,
  type RefObject,
  memo,
  useDeferredValue,
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
} from "react";
import {
  AlertIcon, CheckIcon, ChevronIcon, ClockIcon, CloseIcon, CopyIcon, DisplayIcon, FolderIcon,
  MapIcon, MoreIcon, NoteIcon, PlusIcon, RefreshIcon, ReplayIcon, SearchIcon, SortIcon, TraceMark, TrashIcon,
} from "../icons";
import { SearchField } from "./SearchField";
import { SelectControl } from "./SelectControl";
import type { TextDictionary } from "../i18n";
import { formatBytes, formatDuration } from "../displayFormat";
import {
  demoLibraryTimestamp,
  normalizeSourceLinkNoteDismissed,
  SOURCE_LINK_NOTE_DISMISSED_STORAGE_KEY,
} from "../library";
import { useProfessionalPlayers, type ProfessionalPlayers } from "../professionalPlayers";
import { CatalogLoadStatus } from "./CatalogLoadStatus";
import type { DemoLibraryEntry, DemoLibraryScan, Language, LibraryPlayerSummary, ManifestArchive } from "../types";
import { displayMap, MapArtwork, mapArtworkStyle, mapChipName } from "./MapArtwork";
import { useArchiveTeamAvatar } from "./archiveTeamAvatar";
import { ListPagination, PAGE_SIZE } from "./ListPagination";
import { ContextMenu, type ContextMenuState } from "./ContextMenu";
import { DialogPrimitive } from "./Dialog";
import { SteamAvatar, teamAvatarName, teamRepresentative, useSteamProfiles } from "./SteamProfile";
import { hasPlayedDemo, type PlayedDemos } from "../playedDemos";

export type LibrarySort = "recent" | "map" | "platform";

interface LibraryWorkspaceProps {
  positionRef: RefObject<{ filter: string; page: number; top: number; focusIndex: number }>;
  playedDemos: PlayedDemos;
  onSetPlayed: (entry: DemoLibraryEntry, played: boolean) => void;
  words: TextDictionary;
  language: Language;
  exportRoot: string;
  roots: string[];
  scan: DemoLibraryScan | null;
  loading: boolean;
  taskBusy: boolean;
  archiveOpenDisabled: boolean;
  repairingManifest: string;
  repairingLibrary: boolean;
  importingArchives: boolean;
  notice: string;
  query: string;
  mapFilter: string;
  platformFilter: string;
  sort: LibrarySort;
  onQueryChange: (value: string) => void;
  onMapFilterChange: (value: string) => void;
  onPlatformFilterChange: (value: string) => void;
  onSortChange: (value: LibrarySort) => void;
  onAddRoot: () => void;
  onRemoveRoot: (root: string) => void;
  onChooseExportRoot: () => void;
  onRefresh: () => void;
  onImportArchives: () => void;
  onRepairLibrary: () => void;
  onConvert: () => void;
  onOpenEntry: (entry: DemoLibraryEntry) => void;
  onInspectEntry: (entry: DemoLibraryEntry) => Promise<ManifestArchive>;
  onRepairEntry: (entry: DemoLibraryEntry) => void;
  onRevealManifest: (entry: DemoLibraryEntry) => void;
  onRevealDemo: (entry: DemoLibraryEntry) => void;
  onCopyManifestPath: (entry: DemoLibraryEntry) => void;
  onCopyDemoPath: (entry: DemoLibraryEntry) => void;
  onSaveNote: (entry: DemoLibraryEntry, note: string) => Promise<boolean>;
  onReparseEntry: (entry: DemoLibraryEntry) => void;
  onDeleteEntry: (entry: DemoLibraryEntry) => void;
}

const dateFormatters = {
  zh: new Intl.DateTimeFormat("zh-CN", { year: "numeric", month: "short", day: "numeric" }),
  en: new Intl.DateTimeFormat("en-US", { year: "numeric", month: "short", day: "numeric" }),
};
const timeFormatters = {
  zh: new Intl.DateTimeFormat("zh-CN", { hour: "2-digit", minute: "2-digit" }),
  en: new Intl.DateTimeFormat("en-US", { hour: "2-digit", minute: "2-digit" }),
};

function formatDateParts(value: number, language: Language): { date: string; time: string; iso?: string } {
  if (!Number.isFinite(value) || value <= 0) return { date: "—", time: "" };
  return { date: dateFormatters[language].format(value), time: timeFormatters[language].format(value), iso: new Date(value).toISOString() };
}

function playedAtTimestamp(value: string | null | undefined): number {
  if (!value?.trim()) return 0;
  const timestamp = Date.parse(value);
  return Number.isFinite(timestamp) ? timestamp : 0;
}

function formatTickRate(value: number): string {
  return Number.isInteger(value) ? String(value) : value.toFixed(2);
}

function formatMessage(
  template: string,
  values: Record<string, string | number>,
): string {
  return Object.entries(values).reduce(
    (message, [key, value]) => message.replaceAll(`{${key}}`, String(value)),
    template,
  );
}

function platformName(value: string): string {
  return value.toLowerCase() === "faceit" ? "FACEIT" : value;
}

const UNKNOWN_PLATFORM = "__unknown__";

function platformKey(entry: DemoLibraryEntry): string {
  return entry.demoSource?.name || UNKNOWN_PLATFORM;
}

function playerSearchText(player: LibraryPlayerSummary, professionals: ProfessionalPlayers | null): string {
  return [
    player.name,
    player.steamId,
    player.teamName,
    professionals?.[player.steamId]?.searchText,
  ].filter(Boolean).join(" ").toLowerCase();
}

function entrySearchText(entry: DemoLibraryEntry, professionals: ProfessionalPlayers | null): string {
  return [
    entry.demoPath,
    entry.sourcePath,
    entry.demoId,
    entry.demoSha256,
    entry.displayName,
    entry.note,
    entry.map,
    entry.demoSource?.name,
    entry.serverName,
    entry.score?.teamA.name,
    entry.score?.teamB.name,
    entry.score && !entry.scoreIsSnapshot && entry.score.status !== "snapshot"
      ? `${entry.score.teamA.score}:${entry.score.teamB.score}` : null,
    ...entry.players.map((player) => playerSearchText(player, professionals)),
  ].filter(Boolean).join(" ").toLowerCase();
}

function cleanTeamName(value: string | null | undefined): string | null {
  const name = value?.trim();
  if (!name) return null;
  const normalized = name.toLowerCase().replace(/[\s_-]+/g, "");
  return ["t", "ct", "terrorist", "terrorists", "counterterrorist", "counterterrorists"].includes(normalized)
    ? null
    : name;
}

function sameTeamName(left: string, right: string): boolean {
  return left.localeCompare(right, undefined, { sensitivity: "base" }) === 0;
}

function teamNameForIdentity(players: LibraryPlayerSummary[], team: "a" | "b"): string | null {
  const counts = new Map<string, { name: string; count: number }>();
  for (const player of players) {
    if (player.team?.toLowerCase() !== team) continue;
    const name = cleanTeamName(player.teamName);
    if (!name) continue;
    const key = name.toLocaleLowerCase();
    const current = counts.get(key);
    counts.set(key, { name, count: (current?.count ?? 0) + 1 });
  }
  return [...counts.values()].sort((left, right) => right.count - left.count)[0]?.name ?? null;
}

function playersForIdentity(
  players: LibraryPlayerSummary[],
  team: "a" | "b",
  identity: string | null,
): LibraryPlayerSummary[] {
  const direct = players.filter((player) => player.team?.toLowerCase() === team);
  const matching = direct.length > 0
    ? direct
    : identity
      ? players.filter((player) => player.teamName && sameTeamName(player.teamName, identity))
      : [];
  const unique = new Map<string, LibraryPlayerSummary>();
  for (const player of matching) {
    const name = player.name.trim();
    if (name) unique.set(player.steamId || name.toLocaleLowerCase(), player);
  }
  return [...unique.values()];
}

function libraryTeamContext(entry: DemoLibraryEntry, firstFallback: string, secondFallback: string) {
  const scoreFirstIdentity = cleanTeamName(entry.score?.teamA.name);
  const scoreSecondIdentity = cleanTeamName(entry.score?.teamB.name);
  const firstIdentity = scoreFirstIdentity
    || teamNameForIdentity(entry.players, "a")
    || null;
  const secondIdentity = [
    scoreSecondIdentity,
    teamNameForIdentity(entry.players, "b"),
  ].find((name): name is string => name !== null
    && (!firstIdentity || !sameTeamName(name, firstIdentity))) ?? null;
  const firstName = firstIdentity || firstFallback;
  const secondName = secondIdentity || secondFallback;
  const firstPlayers = playersForIdentity(entry.players, "a", firstIdentity);
  const secondPlayers = playersForIdentity(entry.players, "b", secondIdentity);
  return {
    firstName,
    secondName,
    firstPlayers,
    secondPlayers,
    firstRepresentative: teamRepresentative(firstName, firstPlayers),
    secondRepresentative: teamRepresentative(secondName, secondPlayers),
  };
}

function RosterPreview({ players }: { players: LibraryPlayerSummary[] }) {
  if (!players.length) return null;
  const names = players.map((player) => player.name);
  const roster = names.join(" · ");
  return (
    <small className="library-roster-preview" title={roster} aria-label={roster}>
      <span>
        {names[0]}
        {names.length > 1 ? <span className="roster-second"> · {names[1]}</span> : null}
        {names.length > 2 ? <span className="roster-rest"> · {names.slice(2).join(" · ")}</span> : null}
      </span>
      {names.length > 1 ? <b className="roster-after-one" aria-hidden="true">+{names.length - 1}</b> : null}
      {names.length > 2 ? <b className="roster-after-two" aria-hidden="true">+{names.length - 2}</b> : null}
    </small>
  );
}

const LibraryMatchTeams = memo(function LibraryMatchTeams({ entry, context, visibilityRef, versus, showScore, scoreTitle }: {
  entry: DemoLibraryEntry;
  context: ReturnType<typeof libraryTeamContext>;
  visibilityRef: RefObject<HTMLElement | null>;
  versus: string;
  showScore?: boolean;
  scoreTitle?: string;
}) {
  const [loadAvatars, setLoadAvatars] = useState(false);
  const { firstName, secondName, firstPlayers, secondPlayers, firstRepresentative, secondRepresentative } = context;
  const profiles = useSteamProfiles(loadAvatars
    ? [firstRepresentative, secondRepresentative].flatMap((player) => player ? [player.steamId] : [])
    : []);
  const firstArchiveAvatar = useArchiveTeamAvatar(entry, firstPlayers, loadAvatars);
  const secondArchiveAvatar = useArchiveTeamAvatar(entry, secondPlayers, loadAvatars);
  useEffect(() => {
    const row = visibilityRef.current;
    if (!row || loadAvatars) return;
    if (!("IntersectionObserver" in window)) {
      setLoadAvatars(true);
      return;
    }
    const observer = new IntersectionObserver((entries) => {
      if (!entries.some((candidate) => candidate.isIntersecting)) return;
      setLoadAvatars(true);
      observer.disconnect();
    });
    observer.observe(row);
    return () => observer.disconnect();
  }, [visibilityRef, loadAvatars]);

  return (
    <>
      <div className="library-row-team">
        {firstRepresentative ? <SteamAvatar overrideUrl={firstArchiveAvatar} profile={profiles.get(firstRepresentative.steamId)} fallbackName={teamAvatarName(firstName)} playerColor={firstRepresentative.playerColor} size="compact" /> : null}
        <span className="library-row-team-copy">
          <strong title={firstName}>{firstName}</strong>
          <RosterPreview players={firstPlayers} />
        </span>
      </div>
      {showScore && entry.score ? (
        <span className="library-row-score-numbers" title={scoreTitle}>
          <strong className={entry.score.teamA.score < entry.score.teamB.score ? "is-losing" : undefined}>{entry.score.teamA.score}</strong>
          <i>:</i>
          <strong className={entry.score.teamB.score < entry.score.teamA.score ? "is-losing" : undefined}>{entry.score.teamB.score}</strong>
        </span>
      ) : <span className="library-versus" title={scoreTitle}>{versus}</span>}
      <div className="library-row-team is-opponent">
        <span className="library-row-team-copy">
          <strong title={secondName}>{secondName}</strong>
          <RosterPreview players={secondPlayers} />
        </span>
        {secondRepresentative ? <SteamAvatar overrideUrl={secondArchiveAvatar} profile={profiles.get(secondRepresentative.steamId)} fallbackName={teamAvatarName(secondName)} playerColor={secondRepresentative.playerColor} size="compact" /> : null}
      </div>
    </>
  );
});

function LibraryRow({
  entry,
  played,
  seriesOrder,
  seriesScore,
  words,
  language,
  onOpen,
  onRepair,
  onOpenContextMenu,
  repairing,
  disabled,
  taskBusy,
}: {
  entry: DemoLibraryEntry;
  played: boolean;
  seriesOrder?: number;
  seriesScore?: SeriesMapScore;
  words: TextDictionary;
  language: Language;
  onOpen: () => void;
  onRepair: () => void;
  onOpenContextMenu: (event: ReactMouseEvent) => void;
  repairing: boolean;
  disabled: boolean;
  taskBusy: boolean;
}) {
  const rowRef = useRef<HTMLElement | null>(null);
  const scoreStatus = entry.scoreIsSnapshot ? "snapshot" : entry.score?.status || "final";
  const needsMetadata = entry.metadataStatus !== "current";
  const needsSourceLink = !entry.sourcePath || entry.sourceAvailable === false;
  const needsUpgrade = entry.abi === 19 && entry.formatVersion === 12;
  const needsRepair = needsUpgrade || needsMetadata || needsSourceLink;
  const repairLabel = needsUpgrade ? words.upgradeArchive : needsMetadata ? words.repairMetadata : words.linkSourceDemo;
  const repairHelp = needsUpgrade ? words.upgradeArchive : needsMetadata ? words.repairMetadataHelp : words.linkSourceDemoHelp;
  const repairActionLabel = repairing
    ? (needsUpgrade ? words.upgradingArchive : needsMetadata ? words.repairingMetadata : words.linkingSourceDemo)
    : repairLabel;
  const scoreTitle = scoreStatus === "snapshot"
    ? words.archiveScoreSnapshot
    : scoreStatus === "completed"
      ? words.completedScore
      : undefined;

  const activate = () => {
    if (!disabled) onOpen();
  };

  const matchContext = useMemo(() => seriesOrder ? null : libraryTeamContext(entry, words.teamA, words.teamB), [entry, words, seriesOrder]);
  if (seriesOrder) {
    const seriesFirstScore = seriesScore?.first ?? null;
    const seriesSecondScore = seriesScore?.second ?? null;
    const hasSeriesScore = seriesFirstScore !== null && seriesSecondScore !== null;
    const seriesScoreLabel = hasSeriesScore
      ? `${seriesFirstScore} : ${seriesSecondScore}`
      : words.scoreUnavailable;
    const mapLabel = formatMessage(words.seriesMapMenuItem, { order: seriesOrder, map: mapChipName(entry.map) });
    return (
      <article
        className="library-series-map-card"
        style={mapArtworkStyle(entry.map)}
        onContextMenu={onOpenContextMenu}
      >
          <button
            className="library-series-map-open"
            type="button"
            disabled={disabled}
            title={[mapLabel, scoreTitle, entry.note].filter(Boolean).join("\n")}
            aria-label={formatMessage(words.mapScoreLabel, {
              map: mapLabel,
              score: seriesScoreLabel,
            })}
            onClick={activate}
          >
            <div className="library-series-map-art">
              <MapArtwork map={entry.map} className="library-series-map-artwork" />
              <strong><span>{seriesOrder}</span>{mapChipName(entry.map)}</strong>
              {hasSeriesScore ? (
                <div className="library-series-map-score" title={scoreTitle} aria-label={seriesScoreLabel}>
                  <b className={seriesFirstScore < seriesSecondScore ? "is-losing" : undefined}>{seriesFirstScore}</b>
                  <i>:</i>
                  <b className={seriesSecondScore < seriesFirstScore ? "is-losing" : undefined}>{seriesSecondScore}</b>
                </div>
              ) : <span className="library-series-map-score" title={scoreTitle ?? words.scoreUnavailable}>—</span>}
            </div>
          </button>
          <div className="library-series-map-badges">
            {entry.note ? <small className="library-series-map-note">{entry.note}</small> : null}
            {played ? <span className="library-series-map-indicator" title={words.demoPlayed} role="img" aria-label={words.demoPlayed}><CheckIcon size={13} /></span> : null}
            {entry.compatibility !== "current" ? (
              <span
                className="library-series-map-indicator is-unsupported"
                title={words.versionUnsupported}
                aria-label={words.versionUnsupported}
                role="img"
              >
                <AlertIcon size={12} />
              </span>
            ) : null}
            {needsRepair ? (
              <button
                className="library-series-map-indicator is-action"
                type="button"
                disabled={repairing || disabled || taskBusy}
                title={repairHelp}
                aria-label={repairActionLabel}
                onClick={onRepair}
              >
                {needsUpgrade || needsMetadata ? <RefreshIcon size={12} /> : <FolderIcon size={12} />}
              </button>
            ) : null}
          </div>
      </article>
    );
  }

  const context = matchContext!;
  const duration = entry.durationSeconds ? formatDuration(entry.durationSeconds) : null;
  const demoDate = formatDateParts(demoLibraryTimestamp(entry), language);
  const sourceName = entry.demoSource ? platformName(entry.demoSource.name) : words.unknownPlatform;
  return (
    <article
      ref={rowRef}
      className="library-row"
      style={mapArtworkStyle(entry.map)}
      onContextMenu={onOpenContextMenu}
    >
      <div
        className="library-row-open"
        tabIndex={disabled ? -1 : 0}
        role="button"
        aria-disabled={disabled}
        onClick={activate}
        onKeyDown={(event) => {
          if (event.key !== "Enter" && event.key !== " ") return;
          event.preventDefault();
          activate();
        }}
      >
        <div className="library-row-date" title={entry.serverName
          ? formatMessage(words.demoServerNameValue, { server: entry.serverName })
          : undefined}>
          <time dateTime={demoDate.iso} title={demoDate.iso ? undefined : words.matchTimeUnknown}>
            <strong>{demoDate.date}</strong>
            <small>
              <span>{demoDate.time || words.timeUnknown}</span>
              {entry.demoSource ? <b title={sourceName}>{sourceName}</b> : null}
            </small>
          </time>
          {entry.compatibility !== "current" ? (
            <small className="library-version-warning" title={words.versionUnsupported}>
              <AlertIcon size={13} /><span>{words.versionUnsupported}</span>
            </small>
          ) : null}
        </div>
        <div className="library-row-match" aria-label={scoreStatus !== "snapshot" && entry.score
          ? `${context.firstName} ${entry.score.teamA.score} : ${entry.score.teamB.score} ${context.secondName}`
          : formatMessage(words.matchupLabel, {
            first: context.firstName,
            second: context.secondName,
          })}>
          <LibraryMatchTeams entry={entry} context={context} visibilityRef={rowRef} versus={words.versusShort}
            showScore={scoreStatus !== "snapshot"} scoreTitle={scoreTitle} />
        </div>
        <div className="library-row-map">
          <MapArtwork map={entry.map} className="library-row-map-artwork" />
          <div className="library-map-title">
            <strong title={mapChipName(entry.map)}>{mapChipName(entry.map)}</strong>
            {played ? (
              <small className="is-played" title={words.demoPlayed} role="img" aria-label={words.demoPlayed}>
                <CheckIcon size={13} /><span>{words.demoPlayed}</span>
              </small>
            ) : null}
            {needsRepair ? (
              <span className="library-row-indicator" title={repairHelp} aria-label={repairActionLabel} role="img">
                {needsUpgrade || needsMetadata ? <RefreshIcon size={13} /> : <FolderIcon size={13} />}
              </span>
            ) : null}
          </div>
          <small className="library-map-meta">
            <span>{words.archiveRoundsShort.replace("{count}", String(entry.rounds))}</span>
            {duration ? <span className="library-row-duration"><ClockIcon size={13} />{duration}</span> : null}
          </small>
          {entry.note ? <small className="library-map-note" title={entry.note}><NoteIcon size={13} /><span>{entry.note}</span></small> : null}
        </div>
      </div>
      <button type="button" className="icon-button library-row-options" aria-haspopup="menu"
        title={words.archiveContextMenu} aria-label={words.archiveContextMenu} onClick={onOpenContextMenu}>
        <MoreIcon />
      </button>
    </article>
  );
}

interface LibrarySeriesGroupProps {
  entries: DemoLibraryEntry[];
  words: TextDictionary;
  language: Language;
  primaryDisabled: boolean;
  onOpenPrimary: (entry: DemoLibraryEntry) => void;
  onOpenSeriesContextMenu: (event: ReactMouseEvent, entries: DemoLibraryEntry[]) => void;
  renderEntry: (
    entry: DemoLibraryEntry,
    seriesOrder?: number,
    seriesScore?: SeriesMapScore,
  ) => ReactNode;
}

interface SeriesMapScore {
  first: number | null;
  second: number | null;
}

function playerSteamIds(players: LibraryPlayerSummary[]): Set<string> {
  return new Set(players
    .map((player) => player.steamId.trim())
    .filter((steamId) => steamId && steamId !== "0"));
}

function sharedSteamIds(reference: Set<string>, players: LibraryPlayerSummary[]): number {
  return players.reduce((count, player) => count + (reference.has(player.steamId.trim()) ? 1 : 0), 0);
}

function scoreForSeriesEntry(
  entry: DemoLibraryEntry,
  reference: ReturnType<typeof libraryTeamContext>,
  words: TextDictionary,
): SeriesMapScore {
  if (!entry.score || entry.score.status === "snapshot" || entry.scoreIsSnapshot) {
    return { first: null, second: null };
  }
  const current = libraryTeamContext(entry, words.teamA, words.teamB);
  const namesAreEvidence = !sameTeamName(reference.firstName, words.teamA)
    && !sameTeamName(reference.secondName, words.teamB)
    && !sameTeamName(current.firstName, words.teamA)
    && !sameTeamName(current.secondName, words.teamB);
  if (namesAreEvidence) {
    const directNames = sameTeamName(current.firstName, reference.firstName)
      || sameTeamName(current.secondName, reference.secondName);
    const reversedNames = sameTeamName(current.firstName, reference.secondName)
      || sameTeamName(current.secondName, reference.firstName);
    if (reversedNames && !directNames) {
      return { first: entry.score.teamB.score, second: entry.score.teamA.score };
    }
    if (directNames && !reversedNames) {
      return { first: entry.score.teamA.score, second: entry.score.teamB.score };
    }
  }

  const firstIds = playerSteamIds(reference.firstPlayers);
  const secondIds = playerSteamIds(reference.secondPlayers);
  const directOverlap = sharedSteamIds(firstIds, current.firstPlayers)
    + sharedSteamIds(secondIds, current.secondPlayers);
  const reversedOverlap = sharedSteamIds(firstIds, current.secondPlayers)
    + sharedSteamIds(secondIds, current.firstPlayers);
  return reversedOverlap > directOverlap
    ? { first: entry.score.teamB.score, second: entry.score.teamA.score }
    : { first: entry.score.teamA.score, second: entry.score.teamB.score };
}

function LibrarySeriesGroup({
  entries,
  words,
  language,
  primaryDisabled,
  onOpenPrimary,
  onOpenSeriesContextMenu,
  renderEntry,
}: LibrarySeriesGroupProps) {
  const ordered = useMemo(() => [...entries].sort((left, right) => (left.series?.order ?? 0) - (right.series?.order ?? 0)), [entries]);
  const primaryEntry = ordered[0];
  const context = useMemo(() => libraryTeamContext(primaryEntry, words.teamA, words.teamB), [primaryEntry, words]);
  const groupRef = useRef<HTMLElement | null>(null);
  const scores = useMemo(() => new Map(ordered.map((entry) => [
    entry.manifestPath,
    scoreForSeriesEntry(entry, context, words),
  ])), [ordered, context, words]);
  const playedAt = ordered
    .map((entry) => playedAtTimestamp(entry.playedAt))
    .filter((timestamp) => timestamp > 0)
    .sort((left, right) => left - right)[0] ?? 0;
  const date = formatDateParts(playedAt || demoLibraryTimestamp(ordered[0]), language);
  const source = ordered.find((entry) => entry.demoSource)?.demoSource?.name;
  const activatePrimary = () => {
    if (!primaryDisabled) onOpenPrimary(primaryEntry);
  };
  const activatePrimaryFromKeyboard = (event: ReactKeyboardEvent) => {
    if (event.key !== "Enter" && event.key !== " ") return;
    event.preventDefault();
    activatePrimary();
  };
  return (
    <section
      ref={groupRef}
      className="library-series-group"
      style={mapArtworkStyle(ordered[0].map)}
      aria-label={formatMessage(words.matchupLabel, {
        first: context.firstName,
        second: context.secondName,
      })}
      onContextMenu={(event) => onOpenSeriesContextMenu(event, ordered)}
    >
      <div
        className="library-row-date library-series-date"
        role="button"
        tabIndex={primaryDisabled ? -1 : 0}
        aria-disabled={primaryDisabled}
        aria-label={formatMessage(words.openMapArchiveLabel, {
          map: displayMap(primaryEntry.map),
        })}
        onClick={activatePrimary}
        onKeyDown={activatePrimaryFromKeyboard}
      >
        <time dateTime={date.iso} title={date.iso ? undefined : words.matchTimeUnknown}>
          <strong>{date.date}</strong>
          <small>
            <span>{formatMessage(words.seriesMapCount, { count: ordered.length })}</span>
            {source ? <b title={platformName(source)}>{platformName(source)}</b> : null}
          </small>
        </time>
      </div>
      <div
        className="library-series-match"
        role="button"
        tabIndex={primaryDisabled ? -1 : 0}
        aria-disabled={primaryDisabled}
        aria-label={formatMessage(words.openMatchMapArchiveLabel, {
          first: context.firstName,
          second: context.secondName,
          map: displayMap(primaryEntry.map),
        })}
        onClick={activatePrimary}
        onKeyDown={activatePrimaryFromKeyboard}
      >
        <LibraryMatchTeams entry={primaryEntry} context={context} visibilityRef={groupRef} versus={words.versusShort} />
      </div>
      <div className="library-series-maps" role="group" aria-label={words.seriesMapNavigation}>
        {ordered.map((entry) => renderEntry(
          entry,
          entry.series?.order,
          scores.get(entry.manifestPath),
        ))}
      </div>
    </section>
  );
}

const RESULT_TARGET = ".library-row-open, .library-series-match";
const SERIES_TARGET = ".library-series-match, .library-series-map-open";
const FOCUS_TARGET = `${RESULT_TARGET}, .library-series-map-open, .library-series-date`;

function LibrarySkeleton() {
  return (
    <div className="library-list" aria-hidden="true">
      {[0, 1, 2, 3].map((index) => (
        <div className="library-row library-card-skeleton" key={index}>
          <div /><span /><span />
        </div>
      ))}
    </div>
  );
}

export function LibraryWorkspace({
  positionRef,
  playedDemos,
  onSetPlayed,
  words,
  language,
  exportRoot,
  roots,
  scan,
  loading,
  taskBusy,
  archiveOpenDisabled,
  repairingManifest,
  repairingLibrary,
  importingArchives,
  notice,
  query,
  mapFilter,
  platformFilter,
  sort,
  onQueryChange,
  onMapFilterChange,
  onPlatformFilterChange,
  onSortChange,
  onAddRoot,
  onRemoveRoot,
  onChooseExportRoot,
  onRefresh,
  onImportArchives,
  onRepairLibrary,
  onConvert,
  onOpenEntry,
  onInspectEntry,
  onRepairEntry,
  onRevealManifest,
  onRevealDemo,
  onCopyManifestPath,
  onCopyDemoPath,
  onSaveNote,
  onReparseEntry,
  onDeleteEntry,
}: LibraryWorkspaceProps) {
  const normalizedQuery = useDeferredValue(query.trim().toLowerCase());
  const searchingPlayers = (scan?.entries.length ?? 0) > 0 && normalizedQuery.length > 0;
  const professionals = useProfessionalPlayers(searchingPlayers);
  const [propertiesEntry, setPropertiesEntry] = useState<DemoLibraryEntry | null>(null);
  const [propertiesArchive, setPropertiesArchive] = useState<ManifestArchive | null>(null);
  const [propertiesLoading, setPropertiesLoading] = useState(false);
  const [propertiesError, setPropertiesError] = useState(false);
  const [noteEntry, setNoteEntry] = useState<DemoLibraryEntry | null>(null);
  const [noteDraft, setNoteDraft] = useState("");
  const [noteSaving, setNoteSaving] = useState(false);
  const [entryMenu, setEntryMenu] = useState<ContextMenuState | null>(null);
  const [page, setPage] = useState(() => positionRef.current.page);
  const propertiesRequestRef = useRef(0);
  const [sourceLinkNoteDismissed, setSourceLinkNoteDismissed] = useState(() => {
    try {
      return normalizeSourceLinkNoteDismissed(localStorage.getItem(SOURCE_LINK_NOTE_DISMISSED_STORAGE_KEY));
    } catch {
      return false;
    }
  });
  const dismissSourceLinkNote = () => {
    setSourceLinkNoteDismissed(true);
    try {
      localStorage.setItem(SOURCE_LINK_NOTE_DISMISSED_STORAGE_KEY, "true");
    } catch {
      // The current session still honors the dismissal when storage is unavailable.
    }
  };
  const rootsMenuRef = useRef<HTMLDetailsElement | null>(null);
  useEffect(() => {
    const closeOnPointer = (event: PointerEvent) => {
      const menu = rootsMenuRef.current;
      if (menu?.open && event.target instanceof Node && !menu.contains(event.target)) menu.open = false;
    };
    const closeOnEscape = (event: KeyboardEvent) => {
      const menu = rootsMenuRef.current;
      if (event.key === "Escape" && menu?.open) {
        menu.open = false;
        menu.querySelector<HTMLElement>("summary")?.focus();
      }
    };
    document.addEventListener("pointerdown", closeOnPointer);
    document.addEventListener("keydown", closeOnEscape);
    return () => {
      document.removeEventListener("pointerdown", closeOnPointer);
      document.removeEventListener("keydown", closeOnEscape);
    };
  }, []);
  const closeRootsMenu = () => {
    if (rootsMenuRef.current) rootsMenuRef.current.open = false;
  };
  const inspectEntry = (entry: DemoLibraryEntry) => {
    const request = ++propertiesRequestRef.current;
    setPropertiesEntry(entry);
    setPropertiesArchive(null);
    setPropertiesError(false);
    setPropertiesLoading(true);
    void onInspectEntry(entry).then((archive) => {
      if (request !== propertiesRequestRef.current) return;
      setPropertiesArchive(archive);
    }).catch(() => {
      if (request !== propertiesRequestRef.current) return;
      setPropertiesError(true);
    }).finally(() => {
      if (request !== propertiesRequestRef.current) return;
      setPropertiesLoading(false);
    });
  };
  const closeProperties = () => {
    propertiesRequestRef.current += 1;
    setPropertiesEntry(null);
    setPropertiesArchive(null);
    setPropertiesLoading(false);
    setPropertiesError(false);
  };
  const editNote = (entry: DemoLibraryEntry) => {
    setNoteEntry(entry);
    setNoteDraft(entry.note ?? "");
  };
  const closeNote = () => {
    if (noteSaving) return;
    setNoteEntry(null);
    setNoteDraft("");
  };
  const searchRef = useRef<HTMLDivElement>(null);
  const listRef = useRef<HTMLDivElement>(null);
  const indexedCount = scan?.entries.length ?? 0;
  const libraryIsEmpty = indexedCount === 0;
  const maintenanceBusy = repairingLibrary || importingArchives || Boolean(repairingManifest);
  const openEntryMenu = (event: ReactMouseEvent, entry: DemoLibraryEntry) => {
    event.preventDefault();
    event.stopPropagation();
    const disabled = maintenanceBusy || archiveOpenDisabled;
    const repairing = repairingManifest === entry.manifestPath;
    const needsMetadata = entry.metadataStatus !== "current";
    const needsSourceLink = !entry.sourcePath || entry.sourceAvailable === false;
    const needsUpgrade = entry.abi === 19 && entry.formatVersion === 12;
    const needsRepair = needsUpgrade || needsMetadata || needsSourceLink;
    const repairLabel = needsUpgrade ? words.upgradeArchive : needsMetadata ? words.repairMetadata : words.linkSourceDemo;
    const repairActionLabel = repairing
      ? (needsUpgrade ? words.upgradingArchive : needsMetadata ? words.repairingMetadata : words.linkingSourceDemo)
      : repairLabel;
    const noteActionLabel = entry.note?.trim()
      ? words.editArchiveNote
      : words.addArchiveNote;
    const anchor = event.type === "click" ? event.currentTarget.getBoundingClientRect() : null;
    setEntryMenu({
      x: anchor?.left ?? event.clientX,
      y: anchor?.top ?? event.clientY,
      label: words.archiveContextMenu,
      items: [
        { label: words.openArchive, icon: <ReplayIcon size={15} />, disabled, onSelect: () => onOpenEntry(entry) },
        { label: words.viewDtrProperties, icon: <TraceMark size={15} />, onSelect: () => inspectEntry(entry) },
        { label: noteActionLabel, icon: <NoteIcon size={15} />, onSelect: () => editNote(entry) },
        { label: hasPlayedDemo(playedDemos, entry.demoSha256) ? words.clearDemoPlayed : words.markDemoPlayed,
          icon: <CheckIcon size={15} />, onSelect: () => onSetPlayed(entry, !hasPlayedDemo(playedDemos, entry.demoSha256)) },
        { label: words.openManifestLocation, dividerBefore: true, icon: <FolderIcon size={15} />, onSelect: () => onRevealManifest(entry) },
        { label: words.copyManifestPath, icon: <CopyIcon size={15} />, onSelect: () => onCopyManifestPath(entry) },
        { label: words.openDemoLocation, icon: <FolderIcon size={15} />, disabled: needsSourceLink, onSelect: () => onRevealDemo(entry) },
        { label: words.copyDemoPath, icon: <CopyIcon size={15} />, disabled: needsSourceLink, onSelect: () => onCopyDemoPath(entry) },
        { label: words.reparseDemo, icon: <RefreshIcon size={15} />, dividerBefore: true, disabled: disabled || taskBusy, onSelect: () => onReparseEntry(entry) },
        ...(needsRepair ? [{ label: repairActionLabel, icon: <RefreshIcon size={15} />, disabled: repairing || disabled || taskBusy, onSelect: () => onRepairEntry(entry) }] : []),
        { label: words.deleteArchive, icon: <TrashIcon size={15} />, dividerBefore: true, danger: true, disabled: disabled || taskBusy, onSelect: () => onDeleteEntry(entry) },
      ],
    });
  };
  const openSeriesMenu = (event: ReactMouseEvent, series: DemoLibraryEntry[]) => {
    event.preventDefault();
    event.stopPropagation();
    const disabled = maintenanceBusy || archiveOpenDisabled;
    setEntryMenu({
      x: event.clientX,
      y: event.clientY,
      label: words.archiveContextMenu,
      items: series.map((entry, index) => ({
        label: formatMessage(words.seriesMapMenuItem, {
          order: entry.series?.order ?? index + 1,
          map: displayMap(entry.map),
        }),
        icon: <ReplayIcon size={15} />,
        disabled,
        onSelect: () => onOpenEntry(entry),
      })),
    });
  };
  const hasRepairableArchives = useMemo(() => (scan?.entries ?? []).some((entry) => (
    entry.metadataStatus !== "current" || !entry.sourcePath || entry.sourceAvailable === false
  )), [scan?.entries]);
  const hasMissingSourceArchives = useMemo(() => (scan?.entries ?? []).some((entry) => (
    !entry.sourcePath || entry.sourceAvailable === false
  )), [scan?.entries]);
  const noteDialogLabel = noteEntry?.note?.trim()
    ? words.editArchiveNote
    : words.addArchiveNote;
  const searchText = useMemo(() => searchingPlayers
    ? new Map(scan?.entries.map((entry) => [entry, entrySearchText(entry, professionals.data)]))
    : null, [scan?.entries, searchingPlayers, professionals.data]);
  const sorted = useMemo(() => {
    const times = new Map(scan?.entries.map((entry) => [entry, demoLibraryTimestamp(entry)]));
    return [...(scan?.entries ?? [])].sort((left, right) => {
      const byDate = times.get(right)! - times.get(left)!;
      if (sort === "map") return left.map.localeCompare(right.map) || byDate;
      if (sort === "platform") return (left.demoSource?.name ?? "").localeCompare(right.demoSource?.name ?? "") || byDate;
      return byDate;
    });
  }, [scan?.entries, sort]);
  const { entries, maps, platforms } = useMemo(() => {
    const terms = normalizedQuery.match(/"[^"]+"|[^\s"]+/g)?.map(term => term.replace(/^"|"$/g, "")) ?? [normalizedQuery];
    const entries: DemoLibraryEntry[] = [];
    const maps = new Map<string, number>();
    const platforms = new Map<string, number>();
    // Each count previews that choice with the other filter and search left intact.
    for (const entry of sorted) {
      const platform = platformKey(entry);
      const text = searchText?.get(entry);
      const matches = text === undefined || terms.every(term => text.includes(term));
      const mapMatches = !mapFilter || entry.map === mapFilter;
      const platformMatches = !platformFilter || platform === platformFilter;
      if (entry.map) maps.set(entry.map, (maps.get(entry.map) ?? 0) + Number(matches && platformMatches));
      platforms.set(platform, (platforms.get(platform) ?? 0) + Number(matches && mapMatches));
      if (matches && mapMatches && platformMatches) entries.push(entry);
    }
    return { entries, maps, platforms };
  }, [sorted, normalizedQuery, searchText, mapFilter, platformFilter]);
  const filtersActive = Boolean(query || mapFilter || platformFilter);
  const focusSearch = () => searchRef.current?.querySelector("input")?.focus();
  const clearFilters = () => {
    onQueryChange("");
    onMapFilterChange("");
    onPlatformFilterChange("");
    focusSearch();
  };
  const indexStatus = importingArchives ? words.importingArchives
    : repairingLibrary ? words.repairingLibrary
    : loading ? words.scanningLibrary
    : libraryIsEmpty ? ""
    : filtersActive ? formatMessage(words.libraryFilteredCount, { matched: entries.length, total: indexedCount })
    : formatMessage(indexedCount === 1 ? words.libraryCountOne : words.libraryCount, { count: indexedCount });
  const libraryItems = useMemo(() => {
    const seriesEntries = new Map<string, DemoLibraryEntry[]>();
    for (const entry of entries) {
      if (!entry.series?.id) continue;
      const group = seriesEntries.get(entry.series.id) ?? [];
      group.push(entry);
      seriesEntries.set(entry.series.id, group);
    }
    const emittedSeries = new Set<string>();
    const items: (
      | { kind: "entry"; entry: DemoLibraryEntry }
      | { kind: "series"; id: string; entries: DemoLibraryEntry[] }
    )[] = [];
    for (const entry of entries) {
      const seriesId = entry.series?.id;
      const group = seriesId ? seriesEntries.get(seriesId) ?? [] : [];
      if (!seriesId || group.length < 2) {
        items.push({ kind: "entry", entry });
        continue;
      }
      if (emittedSeries.has(seriesId)) continue;
      emittedSeries.add(seriesId);
      items.push({ kind: "series", id: seriesId, entries: group });
    }
    return items;
  }, [entries]);
  const pageCount = Math.max(1, Math.ceil(libraryItems.length / PAGE_SIZE));
  const visiblePage = Math.min(page, pageCount - 1);
  const visibleItems = libraryItems.slice(
    visiblePage * PAGE_SIZE,
    (visiblePage + 1) * PAGE_SIZE,
  );
  const filter = JSON.stringify([exportRoot, mapFilter, platformFilter, normalizedQuery, sort]);
  const hasRows = entries.length > 0;
  const awaitingPlayers = searchingPlayers && (professionals.loading || professionals.error);
  useLayoutEffect(() => {
    const saved = positionRef.current;
    const next = saved.filter === filter ? visiblePage : 0;
    const restore = saved.filter === filter && saved.page === next;
    const top = restore ? saved.top : 0;
    positionRef.current = { filter, page: next, top, focusIndex: -1 };
    const list = listRef.current;
    if (list) {
      list.scrollTop = top;
      if (restore && saved.focusIndex >= 0) {
        list.querySelectorAll<HTMLElement>(FOCUS_TARGET)[saved.focusIndex]?.focus({ preventScroll: true });
      }
    }
    if (page !== next) setPage(next);
  }, [filter, hasRows, page, positionRef, visiblePage]);

  const navigateResults = (event: ReactKeyboardEvent) => {
    const target = event.target;
    if (!(target instanceof HTMLElement) || event.altKey || event.ctrlKey || event.metaKey || event.nativeEvent.isComposing) return;
    const fromSearch = target.matches(".workspace-search input");
    const list = listRef.current;
    if (!list || (!fromSearch && !target.matches(FOCUS_TARGET))) return;
    if (!fromSearch && (event.key === "Enter" || event.key === " ")) {
      positionRef.current.focusIndex = Array.from(list.querySelectorAll<HTMLElement>(FOCUS_TARGET)).indexOf(target);
      return;
    }
    const series = target.closest(".library-series-group");
    if (series && (event.key === "ArrowLeft" || event.key === "ArrowRight")) {
      const maps = Array.from(series.querySelectorAll<HTMLElement>(SERIES_TARGET));
      const index = Math.max(0, maps.indexOf(target));
      event.preventDefault();
      maps[index + (event.key === "ArrowRight" ? 1 : -1)]?.focus();
      return;
    }
    if (event.key !== "ArrowDown" && event.key !== "ArrowUp" && !(fromSearch && event.key === "Enter")) return;
    if (fromSearch && event.key === "ArrowUp") return;
    const rows = Array.from(list.querySelectorAll<HTMLElement>(RESULT_TARGET));
    const index = rows.indexOf(series?.querySelector<HTMLElement>(RESULT_TARGET) ?? target);
    event.preventDefault();
    if (index === 0 && event.key === "ArrowUp") {
      focusSearch();
    } else {
      rows[index + (event.key === "ArrowUp" ? -1 : 1)]?.focus();
    }
  };

  const renderLibraryRow = (
    entry: DemoLibraryEntry,
    seriesOrder?: number,
    seriesScore?: SeriesMapScore,
  ) => (
    <LibraryRow
      key={entry.manifestPath}
      entry={entry}
      played={hasPlayedDemo(playedDemos, entry.demoSha256)}
      seriesOrder={seriesOrder}
      seriesScore={seriesScore}
      words={words}
      language={language}
      onOpen={() => onOpenEntry(entry)}
      onRepair={() => onRepairEntry(entry)}
      onOpenContextMenu={(event) => openEntryMenu(event, entry)}
      repairing={repairingManifest === entry.manifestPath}
      disabled={maintenanceBusy || archiveOpenDisabled}
      taskBusy={taskBusy}
    />
  );
  return (
    <section className="library-workspace" aria-label={words.libraryTitle} onKeyDown={navigateResults}>
      {exportRoot ? (
        <header className="library-heading">
          <h1>{words.libraryTitle}</h1>
          {indexStatus ? <span className="library-index-status" role="status">
            {loading ? <span className="library-scan-indicator" aria-hidden="true"><RefreshIcon size={13} /></span> : null}
            {indexStatus}
          </span> : null}
          {filtersActive && (hasRows || awaitingPlayers) ? <button className="text-button library-reset" type="button" onClick={clearFilters}>
            <CloseIcon size={14} />{words.resetFilters}
          </button> : null}
          <details className="library-roots-menu" ref={rootsMenuRef}>
            <summary className="library-root-button" title={exportRoot}>
              <FolderIcon size={16} />
              <span>{(roots.length === 1 ? words.libraryFolderCountOne : words.libraryFolderCountMany).replace("{count}", String(roots.length))}</span>
              <ChevronIcon size={14} />
            </summary>
            <div className="library-roots-popover">
              <header>
                <strong>{words.indexedFolders}</strong>
                <button className="quiet-button" type="button" onClick={() => { closeRootsMenu(); onAddRoot(); }} disabled={maintenanceBusy}><PlusIcon size={14} />{words.addFolder}</button>
              </header>
              <ul>
                {roots.map((root) => {
                  const isExport = root.toLocaleLowerCase() === exportRoot.toLocaleLowerCase();
                  return (
                    <li key={root}>
                      <span><code title={root}>{root}</code>{isExport ? <small>{words.defaultExport}</small> : null}</span>
                      {!isExport ? (
                        <button className="icon-button" type="button" onClick={() => onRemoveRoot(root)} disabled={maintenanceBusy} aria-label={formatMessage(words.removeFolderPath, { path: root })} title={words.removeFolder}>
                          <CloseIcon size={14} />
                        </button>
                      ) : null}
                    </li>
                  );
                })}
              </ul>
              <button className="secondary-button" type="button" onClick={() => { closeRootsMenu(); onChooseExportRoot(); }} disabled={maintenanceBusy}>
                <FolderIcon size={14} />{words.changeExportFolder}
              </button>
              <section
                className="library-maintenance"
                aria-label={words.libraryMaintenance}
              >
                <small>{words.libraryMaintenance}</small>
                <button
                  type="button"
                  onClick={() => { closeRootsMenu(); onImportArchives(); }}
                  disabled={maintenanceBusy}
                  title={words.importArchivesHelp}
                >
                  <FolderIcon size={15} />
                  <span>
                    <strong>{importingArchives ? words.importingArchives : words.importLegacyArchives}</strong>
                    <em>{words.importArchivesHelp}</em>
                  </span>
                </button>
                {hasRepairableArchives ? (
                  <button
                    type="button"
                    onClick={() => { closeRootsMenu(); onRepairLibrary(); }}
                    disabled={maintenanceBusy}
                    title={words.repairMetadataHelp}
                  >
                    <RefreshIcon size={15} />
                    <span>
                      <strong>{repairingLibrary ? words.repairingLibrary : words.repairLegacyLibrary}</strong>
                      <em>{words.repairLibraryHelp}</em>
                    </span>
                  </button>
                ) : null}
              </section>
              {hasMissingSourceArchives && !sourceLinkNoteDismissed ? (
                <aside className="library-source-link-note">
                  <FolderIcon size={16} />
                  <span>{words.linkSourceDemoHelp}</span>
                  <button className="text-button" type="button" onClick={dismissSourceLinkNote}>{words.acknowledge}</button>
                </aside>
              ) : null}
            </div>
          </details>
        </header>
      ) : null}

      {!exportRoot ? (
        <div className="library-first-run">
          <div>
            <span>{words.libraryFolder}</span>
            <h2>{words.libraryEmptyTitle}</h2>
            <p>{words.libraryDefaultLocation}</p>
          </div>
          <button className="primary-button" type="button" onClick={onChooseExportRoot}><FolderIcon size={17} />{words.chooseLibrary}</button>
        </div>
      ) : (
        <>
          {(loading || !libraryIsEmpty) ? <div ref={searchRef} className="library-command-bar">
            <SearchField value={query} placeholder={words.librarySearch} clearLabel={words.clearSearch} onChange={onQueryChange} />
            <SelectControl label={words.map} value={mapFilter} onChange={onMapFilterChange}
              highlighted={!!mapFilter} leftSection={<MapIcon />}
              options={[{ value: "", label: words.allMaps }, ...[...maps.keys()].sort().map(map => ({ value: map, label: mapChipName(map) }))]}
              renderOption={({ option, checked }) => (
                <>
                  {option.value ? (
                    <span className="map-option-preview" style={mapArtworkStyle(option.value)}>
                      <MapArtwork map={option.value} loading="eager" />
                    </span>
                  ) : <MapIcon />}
                  <span className="library-option-label">{option.label}</span>
                  {option.value ? <small className="library-option-count">{maps.get(option.value)}</small> : null}
                  {checked ? <CheckIcon size={16} /> : null}
                </>
              )} />
            <SelectControl label={words.demoSource} value={platformFilter} onChange={onPlatformFilterChange}
              highlighted={!!platformFilter} leftSection={<DisplayIcon />}
              options={[{ value: "", label: words.allPlatforms }, ...[...platforms.keys()].sort().map(name => ({
                value: name, label: name === UNKNOWN_PLATFORM ? words.unknownPlatform : platformName(name),
              }))]}
              renderOption={({ option, checked }) => (
                <>
                  <span className="library-option-label">{option.label}</span>
                  {option.value ? <small className="library-option-count">{platforms.get(option.value)}</small> : null}
                  {checked ? <CheckIcon size={16} /> : null}
                </>
              )} />
            <SelectControl label={words.librarySort} value={sort} onChange={value => onSortChange(value as LibrarySort)}
              highlighted={sort !== "recent"} leftSection={<SortIcon />}
              options={[
                { value: "recent", label: words.recentFirst },
                { value: "map", label: words.mapOrder },
                { value: "platform", label: words.platformOrder },
              ]} />
            <button className="icon-button library-refresh" type="button" disabled={loading || maintenanceBusy} onClick={onRefresh} aria-label={words.scanLibrary} title={words.scanLibrary}>
              <RefreshIcon size={17} />
            </button>
          </div> : null}

          {notice || (scan?.skipped.length ?? 0) > 0 ? (
            <p className={`library-feedback${notice ? " is-notice" : ""}`} role="status">
              {notice || formatMessage(words.libraryScanNotes, { count: scan?.skipped.length ?? 0 })}
            </p>
          ) : null}

          {searchingPlayers ? <CatalogLoadStatus {...professionals} words={words} /> : null}

          {loading && libraryIsEmpty ? <LibrarySkeleton /> : entries.length > 0 ? (
            <>
              <div ref={listRef} className="library-list"
                onScroll={(event) => { positionRef.current.top = event.currentTarget.scrollTop; }}>
                {visibleItems.map((item) => item.kind === "series" ? (
                  <LibrarySeriesGroup
                    key={item.id}
                    entries={item.entries}
                    words={words}
                    language={language}
                    primaryDisabled={maintenanceBusy || archiveOpenDisabled}
                    onOpenPrimary={onOpenEntry}
                    onOpenSeriesContextMenu={openSeriesMenu}
                    renderEntry={renderLibraryRow}
                  />
                ) : renderLibraryRow(item.entry))}
              </div>
              <ListPagination words={words} total={libraryItems.length} page={visiblePage} onChange={setPage} />
            </>
          ) : awaitingPlayers ? null : (
            <div className={`library-no-results${libraryIsEmpty ? " is-blank-slate" : ""}`}>
              {!libraryIsEmpty ? <span className="library-blank-mark" aria-hidden="true"><SearchIcon size={22} /></span> : null}
              <strong>{libraryIsEmpty ? words.libraryDirectoryEmptyTitle : words.libraryNoResultsTitle}</strong>
              <p>{libraryIsEmpty ? words.libraryDirectoryEmptyBody : words.libraryNoResultsBody}</p>
              {!libraryIsEmpty ? <button className="secondary-button" type="button" onClick={clearFilters}>{words.resetFilters}</button> : null}
              {libraryIsEmpty ? <button className="primary-button" type="button" onClick={onConvert}><PlusIcon size={15} />{words.convertDemo}</button> : null}
              {libraryIsEmpty ? <em title={words.dropTypes}>{words.libraryDropHint}</em> : null}
            </div>
          )}
        </>
      )}
      {entryMenu ? <ContextMenu menu={entryMenu} onClose={() => setEntryMenu(null)} /> : null}
      {propertiesEntry ? (
        <DialogPrimitive
          labelledBy="dtr-properties-title"
          onDismiss={closeProperties}
          className="dialog-surface dtr-properties-dialog"
        >
          <header>
            <div>
              <span>{words.dtrPropertiesTitle}</span>
              <h2 id="dtr-properties-title">{propertiesEntry.displayName || propertiesEntry.demoId}</h2>
            </div>
            <button className="icon-button" type="button" onClick={closeProperties} aria-label={words.close} title={words.close}>
              <CloseIcon size={17} />
            </button>
          </header>
          {propertiesLoading ? (
            <div className="dtr-properties-state">{words.loadingDtrProperties}</div>
          ) : propertiesArchive ? (
            <div className="dtr-properties-content">
              <dl>
                <div><dt>{words.manifestFormat}</dt><dd>DTR v{propertiesArchive.formatVersion}</dd></div>
                <div><dt>{words.manifestAbi}</dt><dd>{propertiesArchive.abi}</dd></div>
                <div><dt>{words.tickRate}</dt><dd>{formatTickRate(propertiesArchive.tickRate)}</dd></div>
                <div><dt>{words.traceSize}</dt><dd>{formatBytes(propertiesArchive.outputBytes)}</dd></div>
                <div><dt>{words.rounds}</dt><dd>{propertiesArchive.rounds.length}</dd></div>
                <div><dt>{words.availableFiles}</dt><dd>{propertiesArchive.playableFiles} / {propertiesArchive.totalFiles}</dd></div>
                <div><dt>{words.converterVersion}</dt><dd>{propertiesArchive.converterVersion || "—"}</dd></div>
              </dl>
              <div className="dtr-properties-path">
                <span>{words.manifest}</span>
                <code title={propertiesArchive.manifestPath}>{propertiesArchive.manifestPath}</code>
              </div>
              <div className="dtr-properties-path">
                <span>{words.source}</span>
                <code title={propertiesArchive.sourcePath || propertiesArchive.demoPath}>{propertiesArchive.sourcePath || propertiesArchive.demoPath || "—"}</code>
              </div>
            </div>
          ) : propertiesError ? (
            <div className="dtr-properties-state is-error">{words.dtrPropertiesUnavailable}</div>
          ) : null}
          <footer>
            <button className="secondary-button" type="button" onClick={() => onRevealManifest(propertiesEntry)}>
              <FolderIcon size={15} />{words.openManifestLocation}
            </button>
            <button className="primary-button" type="button" onClick={closeProperties}>{words.close}</button>
          </footer>
        </DialogPrimitive>
      ) : null}
      {noteEntry ? (
        <DialogPrimitive
          labelledBy="archive-note-title"
          onDismiss={closeNote}
          className="dialog-surface archive-note-dialog"
        >
          <form onSubmit={(event) => {
            event.preventDefault();
            if (noteSaving) return;
            setNoteSaving(true);
            void onSaveNote(noteEntry, noteDraft).then((saved) => {
              if (saved) {
                setNoteEntry(null);
                setNoteDraft("");
              }
            }).finally(() => setNoteSaving(false));
          }}>
            <header>
              <div>
                <span>{noteDialogLabel}</span>
                <h2 id="archive-note-title">{noteEntry.displayName || noteEntry.demoId}</h2>
              </div>
              <button className="icon-button" type="button" disabled={noteSaving} onClick={closeNote} aria-label={words.close} title={words.close}>
                <CloseIcon size={17} />
              </button>
            </header>
            <div className="archive-note-dialog-body">
              <textarea
                autoFocus
                value={noteDraft}
                maxLength={240}
                disabled={noteSaving}
                aria-label={noteDialogLabel}
                placeholder={words.archiveNotePlaceholder}
                onChange={(event) => setNoteDraft(event.target.value)}
              />
              <small>{noteDraft.length}/240</small>
            </div>
            <footer>
              <button className="secondary-button" type="button" disabled={noteSaving} onClick={closeNote}>{words.cancel}</button>
              <button className="primary-button" type="submit" disabled={noteSaving || noteDraft.trim() === (noteEntry.note ?? "")}>
                {noteSaving ? words.savingArchiveNote : words.saveArchiveNote}
              </button>
            </footer>
          </form>
        </DialogPrimitive>
      ) : null}
    </section>
  );
}
