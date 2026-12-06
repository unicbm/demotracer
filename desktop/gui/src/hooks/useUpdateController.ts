/*---------------------------------------------------------------------------------------------
 * Copyright (c) 2026 unicbm. All rights reserved.
 * Licensed under the GNU Affero General Public License v3.0 only.
 * See LICENSE in the project root for license information.
 *--------------------------------------------------------------------------------------------*/

import { getVersion } from "@tauri-apps/api/app";
import { Channel, invoke } from "@tauri-apps/api/core";
import { relaunch } from "@tauri-apps/plugin-process";
import { check, type Update } from "@tauri-apps/plugin-updater";
import { useEffect, useEffectEvent, useRef, useState } from "react";
import packageMetadata from "../../package.json";
import {
  parseCommandError,
  playbackUpdateFailureStatus,
  userFacingErrorMessage,
} from "../appSupport";
import { TEXT } from "../i18n";
import {
  normalizeIgnoredUpdateVersions,
  normalizePendingPlaybackUpdate,
  PENDING_PLAYBACK_UPDATE_STORAGE_KEY,
  updateVersionIsIgnored,
  IGNORED_UPDATE_VERSIONS_STORAGE_KEY,
  type IgnoredUpdateVersions,
} from "../updatePrompt";
import type {
  CommandErrorDto,
  GuiUpdateStatus,
  Language,
  PlaybackInstallProgress,
  PlaybackInstallResult,
  PlaybackReleaseStatus,
  PlaybackUpdateRelease,
  PlaybackUpdateStatus,
} from "../types";

interface UpdateControllerOptions {
  language: Language;
  cs2Path: string;
  flushPreferences: () => Promise<void>;
}

export function useUpdateController({
  language,
  cs2Path,
  flushPreferences,
}: UpdateControllerOptions) {
  const words = TEXT[language];
  const [appVersion, setAppVersion] = useState(packageMetadata.version);
  const [guiUpdate, setGuiUpdate] = useState<GuiUpdateStatus>({
    phase: "idle",
    currentVersion: packageMetadata.version,
  });
  const [dialogOpen, setDialogOpen] = useState(false);
  const [online, setOnline] = useState(navigator.onLine);
  const [ignoredVersions, setIgnoredVersions] = useState<IgnoredUpdateVersions>(() => (
    normalizeIgnoredUpdateVersions(localStorage.getItem(IGNORED_UPDATE_VERSIONS_STORAGE_KEY))
  ));
  const [playbackRelease, setPlaybackRelease] = useState<PlaybackReleaseStatus | null>(null);
  const [playbackUpdateState, setPlaybackUpdate] = useState<PlaybackUpdateStatus>({ phase: "idle" });
  const [playbackCheckError, setPlaybackCheckError] = useState<CommandErrorDto | null>(null);
  const playbackUpdate = playbackCheckError ? playbackUpdateFailureStatus(playbackCheckError, language) : playbackUpdateState;
  const [playbackReleaseFailure, setPlaybackReleaseError] = useState<CommandErrorDto | null>(null);
  const playbackReleaseError = playbackReleaseFailure ? userFacingErrorMessage(playbackReleaseFailure, language) : "";
  const [playbackInstallBlockedByCs2, setPlaybackInstallBlockedByCs2] = useState(false);
  const [releaseAction, setReleaseActionState] = useState<"installingOnline" | "installingFile" | null>(null);
  const releaseActionRef = useRef<typeof releaseAction>(null);
  const [playbackInstallProgress, setPlaybackInstallProgress] = useState<PlaybackInstallProgress | null>(null);
  const [releaseNoticeState, setReleaseNotice] = useState<"current" | { version: string } | null>(null);
  const releaseNotice = releaseNoticeState === null ? "" : releaseNoticeState === "current"
    ? words.releaseUpToDate
    : words.playbackInstalledNotice.replace("{version}", releaseNoticeState.version);
  const pendingGuiUpdateRef = useRef<Update | null>(null);
  const guiCheckInFlightRef = useRef(false);
  const playbackContinuationStartedRef = useRef(false);
  const playbackCheckRef = useRef(0);
  const playbackPathRef = useRef(cs2Path.trim());

  const exitPendingRef = useRef(false);
  const installing = useRef<Promise<void>>(Promise.resolve());
  const finishInstall = useRef<(() => void) | null>(null);

  function beginInstall() {
    if (exitPendingRef.current || finishInstall.current) return false;
    installing.current = new Promise(resolve => { finishInstall.current = resolve; });
    return true;
  }

  function endInstall() {
    finishInstall.current?.();
    finishInstall.current = null;
  }

  async function prepareExit() {
    exitPendingRef.current = true;
    if (releaseActionRef.current === "installingOnline") await invoke("cancel_playback_download");
    await installing.current;
  }

  function setReleaseAction(action: typeof releaseAction) {
    releaseActionRef.current = action;
    setReleaseActionState(action);
  }

  async function checkGuiApplicationUpdate(manual = true, knownCurrentVersion?: string) {
    if (!("__TAURI_INTERNALS__" in window)) return;
    if (guiCheckInFlightRef.current) return;
    if (guiUpdate.phase === "checking" || guiUpdate.phase === "downloading" || guiUpdate.phase === "installing") return;
    guiCheckInFlightRef.current = true;
    setReleaseNotice(null);
    const currentVersion = knownCurrentVersion
      ?? await getVersion().catch(() => guiUpdate.currentVersion || appVersion || packageMetadata.version);
    setGuiUpdate({ phase: "checking", currentVersion });
    try {
      const previous = pendingGuiUpdateRef.current;
      pendingGuiUpdateRef.current = null;
      if (previous) await previous.close().catch(() => undefined);
      const update = await check({ timeout: 15_000 });
      if (!update) {
        setGuiUpdate({ phase: "current", currentVersion, availableVersion: currentVersion });
        if (manual) setReleaseNotice("current");
        return;
      }
      pendingGuiUpdateRef.current = update;
      setGuiUpdate({
        phase: "available",
        currentVersion,
        availableVersion: update.version,
        notes: update.body ?? undefined,
      });
    } catch {
      setGuiUpdate({ phase: "error", currentVersion });
    } finally {
      guiCheckInFlightRef.current = false;
    }
  }

  async function installGuiApplicationUpdate() {
    const update = pendingGuiUpdateRef.current;
    if (!update || guiUpdate.phase !== "available" || !beginInstall()) return;
    let downloadedBytes = 0;
    let totalBytes: number | undefined;
    setReleaseNotice(null);
    setGuiUpdate((current) => ({ ...current, phase: "downloading", downloadedBytes: 0 }));
    try {
      await update.download((event) => {
        if (event.event === "Started") {
          totalBytes = event.data.contentLength ?? undefined;
          setGuiUpdate((current) => ({ ...current, phase: "downloading", downloadedBytes: 0, totalBytes }));
        } else if (event.event === "Progress") {
          downloadedBytes += event.data.chunkLength;
          setGuiUpdate((current) => ({ ...current, phase: "downloading", downloadedBytes, totalBytes }));
        } else if (event.event === "Finished") {
          setGuiUpdate((current) => ({ ...current, phase: "installing", downloadedBytes, totalBytes }));
        }
      }, { timeout: 120_000 });
      if (exitPendingRef.current) return;
      await flushPreferences();
      if (exitPendingRef.current) return;
      await update.install();
      pendingGuiUpdateRef.current = null;
      await relaunch();
    } catch {
      setGuiUpdate((current) => ({ ...current, phase: "error" }));
    } finally {
      endInstall();
    }
  }

  async function checkPlaybackUpdate(ignoreBusy = false) {
    const normalizedCs2Path = cs2Path.trim();
    if (!normalizedCs2Path || (!ignoreBusy && releaseActionRef.current)) return;
    const request = ++playbackCheckRef.current;
    setPlaybackCheckError(null);
    setPlaybackUpdate({ phase: "checking" });
    try {
      const status = await invoke<PlaybackUpdateRelease>("playback_update_status", { cs2Path: normalizedCs2Path });
      if (request !== playbackCheckRef.current) return;
      setPlaybackUpdate({
        phase: status.updateAvailable ? "available" : "current",
        latestVersion: status.latestVersion,
        notes: status.notes,
      });
    } catch (reason) {
      if (request === playbackCheckRef.current)
        setPlaybackCheckError(parseCommandError(reason));
    }
  }

  async function finishPlaybackChange(result: PlaybackInstallResult) {
    setPlaybackInstallBlockedByCs2(false);
    setReleaseNotice({ version: result.version });
    const installedPath = cs2Path.trim();
    const status = await invoke<PlaybackReleaseStatus>("playback_release_status", { cs2Path: installedPath });
    if (playbackPathRef.current !== installedPath) return;
    setPlaybackRelease(status);
    await checkPlaybackUpdate(true);
  }

  async function installLatestPlaybackBundle() {
    const normalizedCs2Path = cs2Path.trim();
    if (!normalizedCs2Path || releaseActionRef.current) return false;
    // Settings must follow the same GUI-first sequence as the update dialog.
    if (guiUpdate.phase === "checking" || guiUpdate.phase === "downloading" || guiUpdate.phase === "installing") return false;
    if (guiUpdate.availableVersion && guiUpdate.availableVersion !== guiUpdate.currentVersion) {
      setDialogOpen(true);
      return false;
    }
    if (!beginInstall()) return false;
    setReleaseAction("installingOnline");
    setPlaybackReleaseError(null);
    setPlaybackInstallBlockedByCs2(false);
    setReleaseNotice(null);
    setPlaybackInstallProgress({ phase: "checking" });
    const events = new Channel<PlaybackInstallProgress>();
    events.onmessage = (progress) => {
      setPlaybackInstallProgress((current) => ({ ...current, ...progress }));
    };
    try {
      const result = await invoke<PlaybackInstallResult>("install_latest_playback_bundle", {
        cs2Path: normalizedCs2Path,
        events,
      });
      const pending = normalizePendingPlaybackUpdate(localStorage.getItem(PENDING_PLAYBACK_UPDATE_STORAGE_KEY));
      if (pending?.playbackVersion === result.version) {
        localStorage.removeItem(PENDING_PLAYBACK_UPDATE_STORAGE_KEY);
      }
      await finishPlaybackChange(result);
      return true;
    } catch (reason) {
      const error = parseCommandError(reason);
      if (error.code === "playback_install_incomplete") setPlaybackRelease(null);
      setPlaybackInstallBlockedByCs2(error.code.toLocaleLowerCase().includes("cs2_running"));
      setPlaybackReleaseError(error);
      return false;
    } finally {
      events.onmessage = () => undefined;
      setPlaybackInstallProgress(null);
      setReleaseAction(null);
      endInstall();
    }
  }

  async function installPlaybackBundle() {
    const normalizedCs2Path = cs2Path.trim();
    if (!normalizedCs2Path || releaseActionRef.current) return;
    if (!beginInstall()) return;
    setReleaseAction("installingFile");
    setPlaybackReleaseError(null);
    setReleaseNotice(null);
    try {
      const packagePath = await invoke<string | null>("choose_playback_bundle", { initialPath: null });
      if (!packagePath || exitPendingRef.current) return;
      const result = await invoke<PlaybackInstallResult>("install_playback_bundle", {
        cs2Path: normalizedCs2Path,
        packagePath,
      });
      await finishPlaybackChange(result);
    } catch (reason) {
      const error = parseCommandError(reason);
      if (error.code === "playback_install_incomplete") setPlaybackRelease(null);
      setPlaybackReleaseError(error);
    } finally {
      setReleaseAction(null);
      endInstall();
    }
  }

  const recheckOnReconnect = useEffectEvent(() => {
    if (!("__TAURI_INTERNALS__" in window)) return;
    void checkGuiApplicationUpdate(false);
    void checkPlaybackUpdate();
  });

  useEffect(() => {
    const onOnline = () => {
      setOnline(true);
      recheckOnReconnect();
    };
    const onOffline = () => setOnline(false);
    window.addEventListener("online", onOnline);
    window.addEventListener("offline", onOffline);
    return () => {
      window.removeEventListener("online", onOnline);
      window.removeEventListener("offline", onOffline);
    };
  }, []);

  useEffect(() => {
    if (!("__TAURI_INTERNALS__" in window)) return;
    let disposed = false;
    void getVersion().then((currentVersion) => {
      if (disposed) return;
      setAppVersion(currentVersion);
      setGuiUpdate((current) => ({ ...current, currentVersion }));
      void checkGuiApplicationUpdate(false, currentVersion);
    }).catch(() => undefined);
    return () => {
      disposed = true;
      const pending = pendingGuiUpdateRef.current;
      pendingGuiUpdateRef.current = null;
      if (pending) void pending.close().catch(() => undefined);
    };
  }, []);

  useEffect(() => {
    if (!("__TAURI_INTERNALS__" in window)) return;
    const normalizedCs2Path = cs2Path.trim();
    let disposed = false;
    playbackPathRef.current = normalizedCs2Path;
    setPlaybackRelease(null);
    setPlaybackCheckError(null);
    setPlaybackReleaseError(null);
    setPlaybackUpdate(normalizedCs2Path ? { phase: "checking" } : { phase: "idle" });
    void invoke<PlaybackReleaseStatus>("playback_release_status", {
      cs2Path: normalizedCs2Path || null,
    }).then((status) => {
      if (!disposed) setPlaybackRelease(status);
    }).catch((reason) => {
      if (!disposed) setPlaybackReleaseError(parseCommandError(reason));
    });
    if (normalizedCs2Path) void checkPlaybackUpdate(true);
    return () => {
      disposed = true;
      playbackCheckRef.current++;
    };
  }, [cs2Path]);

  useEffect(() => {
    if (playbackContinuationStartedRef.current) return;
    const stored = localStorage.getItem(PENDING_PLAYBACK_UPDATE_STORAGE_KEY);
    const pending = normalizePendingPlaybackUpdate(stored);
    if (!pending) {
      if (stored) localStorage.removeItem(PENDING_PLAYBACK_UPDATE_STORAGE_KEY);
      return;
    }
    if (guiUpdate.currentVersion !== pending.guiVersion) return;
    // Both startup checks must finish before attempting the GUI-first continuation.
    if (guiUpdate.phase !== "current" || !cs2Path.trim() || releaseActionRef.current) return;
    if (playbackUpdate.phase === "current") {
      localStorage.removeItem(PENDING_PLAYBACK_UPDATE_STORAGE_KEY);
      return;
    }
    if (playbackUpdate.phase !== "available") return;
    if (playbackUpdate.latestVersion !== pending.playbackVersion) {
      return;
    }
    playbackContinuationStartedRef.current = true;
    setDialogOpen(true);
    void installLatestPlaybackBundle().then((installed) => {
      if (installed) setDialogOpen(false);
    });
  }, [guiUpdate.currentVersion, guiUpdate.phase, playbackUpdate.latestVersion, playbackUpdate.phase, cs2Path, releaseAction]);

  const guiUpdateAvailable = guiUpdate.phase === "available" && Boolean(guiUpdate.availableVersion);
  const guiUpdateRetryRequired = guiUpdate.phase === "error"
    && Boolean(guiUpdate.availableVersion && guiUpdate.availableVersion !== guiUpdate.currentVersion);
  const playbackUpdateAvailable = playbackUpdate.phase === "available" && Boolean(playbackUpdate.latestVersion);
  const actionableGuiUpdate = guiUpdateAvailable
    && !updateVersionIsIgnored(ignoredVersions, "gui", guiUpdate.availableVersion);
  const actionablePlaybackUpdate = playbackUpdateAvailable
    && !updateVersionIsIgnored(ignoredVersions, "playback", playbackUpdate.latestVersion);
  const guiUpdateOffered = actionableGuiUpdate || guiUpdateRetryRequired
    || guiUpdate.phase === "downloading" || guiUpdate.phase === "installing";
  const playbackUpdateOffered = actionablePlaybackUpdate;
  const availableUpdateCount = Number(guiUpdateOffered) + Number(playbackUpdateOffered);
  const dialogBusy = guiUpdate.phase === "checking"
    || guiUpdate.phase === "downloading"
    || guiUpdate.phase === "installing"
    || releaseAction === "installingOnline";
  const playbackInstallStatus = playbackInstallProgress?.phase === "downloading" ? words.releaseDownloading
    : playbackInstallProgress?.phase === "verifying" ? words.releaseVerifying
      : playbackInstallProgress?.phase === "installing" ? words.releaseInstalling
        : words.releaseChecking;
  const dialogStatus = guiUpdate.phase === "downloading" ? words.releaseDownloading
    : guiUpdate.phase === "installing" ? words.releaseInstalling
      : releaseAction === "installingOnline" ? playbackInstallStatus
        : availableUpdateCount > 0 ? words.releaseUpdateAvailable
          : guiUpdate.phase === "error" || playbackUpdate.phase === "error" ? words.releaseCheckUnavailable
            : words.releaseUpToDate;
  const dialogProgressActive = guiUpdate.phase === "downloading"
    || guiUpdate.phase === "installing"
    || releaseAction === "installingOnline";
  const dialogProgress = guiUpdate.phase === "downloading" && guiUpdate.totalBytes && guiUpdate.downloadedBytes != null
    ? Math.min(100, Math.round((guiUpdate.downloadedBytes / guiUpdate.totalBytes) * 100))
    : releaseAction === "installingOnline" && playbackInstallProgress?.totalBytes && playbackInstallProgress.downloadedBytes != null
      ? Math.min(100, Math.round((playbackInstallProgress.downloadedBytes / playbackInstallProgress.totalBytes) * 100))
      : null;

  function dismissPrompt() {
    setDialogOpen(false);
  }

  function ignoreAvailableVersions() {
    setIgnoredVersions((current) => ({
      ...current,
      ...(guiUpdateOffered && guiUpdate.availableVersion ? { gui: guiUpdate.availableVersion } : {}),
      ...(playbackUpdateOffered && playbackUpdate.latestVersion ? { playback: playbackUpdate.latestVersion } : {}),
    }));
    dismissPrompt();
  }

  async function installAvailableUpdates() {
    if (guiUpdateRetryRequired) {
      await checkGuiApplicationUpdate();
      return;
    }
    if (guiUpdateAvailable) {
      if (playbackUpdateOffered && guiUpdate.availableVersion && playbackUpdate.latestVersion) {
        localStorage.setItem(PENDING_PLAYBACK_UPDATE_STORAGE_KEY, JSON.stringify({
          guiVersion: guiUpdate.availableVersion,
          playbackVersion: playbackUpdate.latestVersion,
        }));
      }
      await installGuiApplicationUpdate();
      return;
    }
    if (playbackUpdateOffered) {
      const installed = await installLatestPlaybackBundle();
      if (installed) setDialogOpen(false);
    }
  }

  async function checkUpdates() {
    await Promise.all([checkGuiApplicationUpdate(false), checkPlaybackUpdate()]);
  }

  function reviewUpdates() {
    setIgnoredVersions((current) => {
      const next = { ...current };
      if (updateVersionIsIgnored(next, "gui", guiUpdate.availableVersion)) delete next.gui;
      if (updateVersionIsIgnored(next, "playback", playbackUpdate.latestVersion)) delete next.playback;
      return next;
    });
    setDialogOpen(true);
  }

  return {
    appVersion,
    guiUpdate,
    dialogOpen,
    setDialogOpen,
    ignoredVersions,
    playbackRelease,
    playbackUpdate,
    playbackReleaseError,
    playbackInstallBlockedByCs2,
    releaseAction,
    playbackInstallProgress,
    releaseNotice,
    prepareExit,
    exitPendingRef,
    sidebarUpdateVisible: dialogProgressActive || (online && availableUpdateCount > 0),
    guiUpdateAvailable,
    guiUpdateRetryRequired,
    guiUpdateOffered,
    playbackUpdateOffered,
    availableUpdateCount,
    dialogBusy,
    dialogStatus,
    dialogProgressActive,
    dialogProgress,
    playbackInstallStatus,
    dismissPrompt,
    ignoreAvailableVersions,
    installAvailableUpdates,
    reviewUpdates,
    checkUpdates,
    checkGuiApplicationUpdate,
    checkPlaybackUpdate,
    installLatestPlaybackBundle,
    installPlaybackBundle,
  };
}
