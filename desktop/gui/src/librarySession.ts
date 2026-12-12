/*---------------------------------------------------------------------------------------------
 * Copyright (c) 2026 unicbm. All rights reserved.
 * Licensed under the GNU Affero General Public License v3.0 only.
 * See LICENSE in the project root for license information.
 *--------------------------------------------------------------------------------------------*/

import type { CommandMode } from "./components/TaskViews";
import type { DemoLibraryEntry, ManifestArchive, WorkspaceSection } from "./types";

export const LIBRARY_SESSION_STORAGE_KEY = "demotracer.library-session.v1";

export interface PlayerSelection {
  teamId: string;
  playerIndex: number;
}

export function playerSelectionKey(selection: PlayerSelection): string {
  return `${selection.teamId}:${selection.playerIndex}`;
}

// Keep recent detail views, including several best-of-five series.
const MAX_CACHED_MANIFESTS = 32;
export function createManifestCache(readManifest: (path: string) => Promise<ManifestArchive>) {
  const entries = new Map<string, { archive?: ManifestArchive; pending: Promise<ManifestArchive> }>();
  function recent(key: string) {
    const entry = entries.get(key);
    if (entry) {
      entries.delete(key);
      entries.set(key, entry);
    }
    return entry;
  }
  let librarySnapshot = new Map<string, string>();
  const keyFor = (path: string) => path.trim().replace(/\\/g, "/").toLowerCase();
  return {
    get(path: string): ManifestArchive | undefined {
      return recent(keyFor(path))?.archive;
    },
    read(path: string): Promise<ManifestArchive> {
      const key = keyFor(path);
      const existing = recent(key);
      if (existing) return existing.pending;
      const entry: { archive?: ManifestArchive; pending: Promise<ManifestArchive> } = {
        pending: readManifest(path).then((archive) => {
          // An invalidated entry stays detached when its read finishes.
          entry.archive = archive;
          if (entries.get(key) === entry && entries.size > MAX_CACHED_MANIFESTS) {
            for (const [oldest, candidate] of entries) {
              if (entries.size <= MAX_CACHED_MANIFESTS) break;
              if (candidate.archive) entries.delete(oldest);
            }
          }
          return archive;
        }, (error: unknown) => {
          if (entries.get(key) === entry) entries.delete(key);
          throw error;
        }),
      };
      entries.set(key, entry);
      return entry.pending;
    },
    reconcileLibrary(scan: readonly DemoLibraryEntry[]) {
      const next = new Map(scan.map((entry) => [keyFor(entry.manifestPath), JSON.stringify(entry)]));
      for (const [key, previous] of librarySnapshot) {
        if (next.get(key) !== previous) entries.delete(key);
      }
      librarySnapshot = next;
    },
    invalidate(path?: string) {
      if (path === undefined) entries.clear();
      else entries.delete(keyFor(path));
    },
  };
}

export interface StoredLibrarySession {
  manifestPath: string;
  selectedRound: number | null;
  selectedPlayer: PlayerSelection | null;
  commandMode: CommandMode;
}

export interface LibraryWorkspaceState {
  activeSection: WorkspaceSection;
  archive: ManifestArchive | null;
  selectedRound: number | null;
  selectedPlayer: PlayerSelection | null;
  commandMode: CommandMode;
}

export type LibraryWorkspaceAction =
  | { type: "navigate"; section: WorkspaceSection }
  | { type: "batchFinished" }
  | { type: "clear" }
  | { type: "open"; archive: ManifestArchive; restored?: StoredLibrarySession | null }
  | { type: "replaceArchive"; archive: ManifestArchive }
  | { type: "selectRound"; round: number | null; forceRoundMode?: boolean }
  | { type: "selectPlayer"; player: PlayerSelection | null }
  | { type: "setCommandMode"; mode: CommandMode };

export const EMPTY_LIBRARY_WORKSPACE: LibraryWorkspaceState = {
  activeSection: "library",
  archive: null,
  selectedRound: null,
  selectedPlayer: null,
  commandMode: "sequence",
};

export function buildArchiveSessionMeta(
  title: string,
  sourceFileName: string,
  map: string,
  roundCount: number,
  roundsLabel: string,
): string {
  const normalizedTitle = normalizeDemoLabel(title);
  const normalizedSource = normalizeDemoLabel(sourceFileName);
  const distinctSource = normalizedSource && normalizedSource !== normalizedTitle
    ? sourceFileName.trim()
    : "";
  return [distinctSource, map, `${roundCount} ${roundsLabel}`]
    .filter(Boolean)
    .join(" · ");
}

function normalizeDemoLabel(value: string): string {
  return value.trim().replace(/\.dem$/i, "").toLowerCase();
}

export function libraryWorkspaceReducer(
  state: LibraryWorkspaceState,
  action: LibraryWorkspaceAction,
): LibraryWorkspaceState {
  switch (action.type) {
    case "navigate":
      return { ...state, activeSection: action.section };
    case "batchFinished":
      return state.activeSection === "batch" ? { ...state, activeSection: "library" } : state;
    case "clear":
      return { ...EMPTY_LIBRARY_WORKSPACE };
    case "open": {
      const availableRounds = action.archive.rounds.filter((round) => round.available);
      const firstAvailableRound = availableRounds[0];
      const restored = action.restored?.manifestPath.toLocaleLowerCase()
        === action.archive.manifestPath.toLocaleLowerCase()
        ? action.restored
        : null;
      const selectedRound = restored?.selectedRound !== null
        && restored?.selectedRound !== undefined
        && availableRounds.some((round) => round.round === restored.selectedRound)
        ? restored.selectedRound
        : firstAvailableRound?.round ?? null;
      const commandMode = restored?.commandMode
        ?? (availableRounds.length > 1 && (firstAvailableRound?.sequenceLength ?? 0) > 0 ? "sequence" : "round");
      return {
        activeSection: "analysis",
        archive: action.archive,
        selectedRound,
        selectedPlayer: restored?.selectedPlayer ?? null,
        commandMode,
      };
    }
    case "replaceArchive":
      return state.archive?.manifestPath === action.archive.manifestPath
        ? { ...state, archive: action.archive }
        : state;
    case "selectRound":
      return {
        ...state,
        selectedRound: action.round,
        commandMode: action.forceRoundMode && state.commandMode === "sequence" ? "round" : state.commandMode,
      };
    case "selectPlayer":
      return { ...state, selectedPlayer: action.player };
    case "setCommandMode":
      return { ...state, commandMode: action.mode };
  }
}

export function readStoredLibrarySession(storage: Pick<Storage, "getItem">): StoredLibrarySession | null {
  try {
    const saved = JSON.parse(storage.getItem(LIBRARY_SESSION_STORAGE_KEY) ?? "null") as Partial<StoredLibrarySession> | null;
    if (!saved || typeof saved.manifestPath !== "string" || !/\.(json|dtr)$/i.test(saved.manifestPath)) return null;
    return {
      manifestPath: saved.manifestPath,
      selectedRound: typeof saved.selectedRound === "number" ? saved.selectedRound : null,
      selectedPlayer: saved.selectedPlayer
        && typeof saved.selectedPlayer.teamId === "string"
        && typeof saved.selectedPlayer.playerIndex === "number"
        ? saved.selectedPlayer
        : null,
      commandMode: saved.commandMode === "sequence" ? "sequence" : "round",
    };
  } catch {
    return null;
  }
}

export function writeStoredLibrarySession(
  storage: Pick<Storage, "setItem">,
  session: StoredLibrarySession,
) {
  storage.setItem(LIBRARY_SESSION_STORAGE_KEY, JSON.stringify(session));
}
