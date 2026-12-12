/*---------------------------------------------------------------------------------------------
 * Copyright (c) 2026 unicbm. All rights reserved.
 * Licensed under the GNU Affero General Public License v3.0 only.
 * See LICENSE in the project root for license information.
 *--------------------------------------------------------------------------------------------*/

import { Button, Group, Progress, Stack, Text } from "@mantine/core";
import type { RefObject } from "react";
import {
  type DuplicateDemoConflictState,
} from "../appSupport";
import { fileName } from "../displayFormat";
import { AlertIcon, ArrowIcon, CloseIcon, FolderIcon } from "../icons";
import { TEXT } from "../i18n";
import { releaseNotesForLanguage } from "../releaseNotes";
import type {
  DemoLibraryEntry,
  GuiUpdateStatus,
  Language,
  OutputPreflight,
  PlaybackReleaseStatus,
  PlaybackUpdateStatus,
} from "../types";
import { DialogPrimitive } from "./Dialog";

type AppWords = (typeof TEXT)[Language];

interface UpdateDialogProps {
  words: AppWords;
  language: Language;
  busy: boolean;
  status: string;
  playbackInstallBlockedByCs2: boolean;
  availableUpdateCount: number;
  guiUpdateOffered: boolean;
  playbackUpdateOffered: boolean;
  guiUpdate: GuiUpdateStatus;
  playbackRelease: PlaybackReleaseStatus | null;
  playbackUpdate: PlaybackUpdateStatus;
  progressActive: boolean;
  progress: number | null;
  playbackInstallStatus: string;
  playbackReleaseError: string;
  releaseAction: "installingOnline" | "installingFile" | null;
  guiUpdateRetryRequired: boolean;
  guiUpdateAvailable: boolean;
  initialFocusRef: RefObject<HTMLButtonElement | null>;
  onDismiss: () => void;
  onIgnore: () => void;
  onInstall: () => void;
}

export function UpdateDialog({
  words,
  language,
  busy,
  status,
  playbackInstallBlockedByCs2,
  availableUpdateCount,
  guiUpdateOffered,
  playbackUpdateOffered,
  guiUpdate,
  playbackRelease,
  playbackUpdate,
  progressActive,
  progress,
  playbackInstallStatus,
  playbackReleaseError,
  releaseAction,
  guiUpdateRetryRequired,
  guiUpdateAvailable,
  initialFocusRef,
  onDismiss,
  onIgnore,
  onInstall,
}: UpdateDialogProps) {
  const guiNotes = releaseNotesForLanguage(guiUpdate.notes, language);
  const playbackNotes = releaseNotesForLanguage(playbackUpdate.notes, language);
  const sharedNotes = guiUpdateOffered && playbackUpdateOffered && guiNotes && guiNotes === playbackNotes
    ? guiNotes : "";

  return (
    <DialogPrimitive
      labelledBy="update-dialog-title"
      describedBy={guiUpdateOffered && playbackUpdateOffered ? "update-dialog-description" : undefined}
      onDismiss={() => { if (!busy) onDismiss(); }}
      initialFocusRef={initialFocusRef}
      dismissOnScrimClick={false}
      className="dialog-surface gui-update-dialog"
    >
      <header className="update-dialog-header">
        <div className="update-dialog-heading">
          <h2 id="update-dialog-title">{words.releaseUpdateTitle}</h2>
        </div>
        <Group className="update-dialog-header-actions" gap="sm" wrap="nowrap">
          {busy && !progressActive ? <Text size="xs" c="dimmed" role="status">{status}</Text> : null}
          <button className="icon-button" type="button" disabled={busy} onClick={onDismiss} aria-label={words.close}>
            <CloseIcon size={16} />
          </button>
        </Group>
      </header>

      <Stack className="update-dialog-content" gap="md">
        {guiUpdateOffered ? (
          <section className="update-dialog-component" aria-labelledby="gui-update-component-title">
            <div className="update-dialog-component-header">
              <div>
                <Text id="gui-update-component-title" fw={700}>DemoTracer</Text>
              </div>
              <div className="update-dialog-version-route" aria-label={words.releaseUpdateStatus}>
                <code>v{guiUpdate.currentVersion || "—"}</code>
                <ArrowIcon size={16} aria-hidden="true" />
                <code>v{guiUpdate.availableVersion || "—"}</code>
              </div>
            </div>
            {!sharedNotes ? (
              <Text className="update-dialog-component-notes" component="p" mt="md" size="sm">
                {guiNotes || words.releaseGenericNotes}
              </Text>
            ) : null}
          </section>
        ) : null}

        {playbackUpdateOffered ? (
          <section className="update-dialog-component" aria-labelledby="playback-update-component-title">
            <div className="update-dialog-component-header">
              <div>
                <Text id="playback-update-component-title" fw={700}>{words.releasePlayback}</Text>
              </div>
              <div className="update-dialog-version-route" aria-label={words.releaseUpdateStatus}>
                <code>{playbackRelease?.currentVersion ? `v${playbackRelease.currentVersion}` : words.releaseVersionUnknown}</code>
                <ArrowIcon size={16} aria-hidden="true" />
                <code>v{playbackUpdate.latestVersion || "—"}</code>
              </div>
            </div>
            {!sharedNotes ? (
              <Text className="update-dialog-component-notes" component="p" mt="md" size="sm">
                {playbackNotes || words.releasePlaybackGenericNotes}
              </Text>
            ) : null}
          </section>
        ) : null}

        {sharedNotes ? (
          <Text className="update-dialog-component-notes" component="p" size="sm">{sharedNotes}</Text>
        ) : null}

        {guiUpdateOffered && playbackUpdateOffered ? (
          <div id="update-dialog-description" className="update-dialog-guidance">
            <Text className="update-dialog-scope" c="dimmed" size="xs">{words.releaseUpdateSequence}</Text>
          </div>
        ) : null}

        {progressActive ? (
          <div className="update-dialog-progress" role="status" aria-live="polite">
            <Group justify="space-between" mb={7}>
              <Text c="dimmed" size="xs">
                {guiUpdate.phase === "installing"
                  ? words.releaseInstalling
                  : guiUpdate.phase === "downloading" ? words.releaseDownloading : playbackInstallStatus}
              </Text>
              <Text className="update-dialog-progress-value" size="xs" fw={700}>{progress != null ? `${progress}%` : "…"}</Text>
            </Group>
            <Progress value={progress ?? 36} animated={progress == null} size="sm" radius="xl" />
          </div>
        ) : null}

        {guiUpdate.phase === "installing" ? (
          <Text className="update-dialog-status" c="dimmed" size="xs" role="status">{words.releaseInstallingDesktop}</Text>
        ) : null}
        {guiUpdate.phase === "error" ? (
          <Text className="release-error update-dialog-error" c="red" size="sm"><AlertIcon size={15} />{words.releaseCheckUnavailable}</Text>
        ) : null}
        {playbackReleaseError && playbackUpdateOffered ? (
          <Text className={`release-error update-dialog-error${playbackInstallBlockedByCs2 ? " is-warning" : ""}`} c={playbackInstallBlockedByCs2 ? "orange" : "red"} size="sm">
            <AlertIcon size={15} />
            {playbackInstallBlockedByCs2 ? words.releaseCloseCs2ToContinue : playbackReleaseError}
          </Text>
        ) : null}
      </Stack>

      <footer className="update-dialog-footer">
        <Button variant="subtle" color="gray" disabled={busy} onClick={onIgnore}>{words.releaseIgnoreVersion}</Button>
        <Group gap="sm">
          <Button ref={initialFocusRef} variant="default" disabled={busy} onClick={onDismiss}>{words.releaseLater}</Button>
          <Button disabled={busy || availableUpdateCount === 0} onClick={onInstall}>
            {guiUpdate.phase === "downloading" ? words.releaseDownloading
              : guiUpdate.phase === "installing" ? words.releaseInstalling
                : releaseAction === "installingOnline" ? playbackInstallStatus
                  : guiUpdateRetryRequired ? words.releaseCheckNow
                    : guiUpdateAvailable && playbackUpdateOffered ? words.releaseUpdateAll
                      : guiUpdateAvailable ? words.releaseUpdateAndRestart
                        : words.releaseInstallPlaybackUpdate}
          </Button>
        </Group>
      </footer>
    </DialogPrimitive>
  );
}

interface OverwriteDialogProps {
  words: AppWords;
  conflict: OutputPreflight;
  conversionStartPending: boolean;
  initialFocusRef: RefObject<HTMLButtonElement | null>;
  onDismiss: () => void;
  onOpenExisting: () => void;
  onChooseAnother: () => void;
  onReplace: () => void;
}

export function OverwriteDialog({ words, conflict, conversionStartPending, initialFocusRef, onDismiss, onOpenExisting, onChooseAnother, onReplace }: OverwriteDialogProps) {
  return (
    <DialogPrimitive labelledBy="overwrite-title" describedBy="overwrite-description" onDismiss={onDismiss} initialFocusRef={initialFocusRef} dismissOnScrimClick={false}>
      <header className="dialog-header">
        <h2 id="overwrite-title">{words.overwriteTitle}</h2>
        <button className="icon-button" type="button" onClick={onDismiss} aria-label={words.close}><CloseIcon size={16} /></button>
      </header>
      <p id="overwrite-description" className="dialog-description">{words.overwriteBody}</p>
      <code className="dialog-path">{conflict.root}</code>
      <button className="text-button dialog-inline-action" type="button" onClick={onOpenExisting}><FolderIcon size={15} />{words.openExisting}</button>
      <footer className="dialog-actions three-actions">
        <button className="secondary-button" type="button" onClick={onDismiss}>{words.cancel}</button>
        <button ref={initialFocusRef} className="secondary-button" type="button" onClick={onChooseAnother}>{words.chooseAnotherOutput}</button>
        <button className="danger-button" type="button" disabled={conversionStartPending} onClick={onReplace}>{words.replaceAndConvert}</button>
      </footer>
    </DialogPrimitive>
  );
}

interface DuplicateDemoDialogProps {
  words: AppWords;
  conflict: DuplicateDemoConflictState;
  initialFocusRef: RefObject<HTMLButtonElement | null>;
  onDismiss: () => void;
  onAnalyzeAgain: (conflict: DuplicateDemoConflictState) => void;
  onSkipExisting: () => void;
  onOpenExisting: (manifestPath: string) => void;
}

export function DuplicateDemoDialog({ words, conflict, initialFocusRef, onDismiss, onAnalyzeAgain, onOpenExisting, onSkipExisting }: DuplicateDemoDialogProps) {
  const existing = conflict.primary.matches[0];
  const newCount = conflict.batch ? conflict.batch.selections.length - conflict.batch.replaceSourceIds.length : 0;
  return (
    <DialogPrimitive labelledBy="duplicate-demo-title" describedBy="duplicate-demo-description" onDismiss={onDismiss} initialFocusRef={initialFocusRef} dismissOnScrimClick={false}>
      <header className="dialog-header">
        <h2 id="duplicate-demo-title">{conflict.batch ? words.duplicateBatchTitle : words.duplicateDemoTitle}</h2>
        <button className="icon-button" type="button" onClick={onDismiss} aria-label={words.close}><CloseIcon size={16} /></button>
      </header>
      <p id="duplicate-demo-description" className="dialog-description">
        {conflict.batch
          ? words.duplicateBatchBody.replace("{existing}", String(conflict.batch.replaceSourceIds.length)).replace("{total}", String(conflict.batch.selections.length))
          : words.duplicateDemoBody}
        {!conflict.batch && conflict.primary.matches.length > 1
          ? ` ${words.duplicateDemoMatchCount.replace("{count}", String(conflict.primary.matches.length))}`
          : ""}
      </p>
      {!newCount ? <>
        <strong className="dialog-target-name">{existing.displayName || fileName(existing.root) || existing.demoId}</strong>
        <code className="dialog-path">{existing.root}</code>
      </> : null}
      <footer className="dialog-actions three-actions">
        <button className="secondary-button" type="button" onClick={onDismiss}>{words.cancel}</button>
        <button className={conflict.batch ? "danger-button" : "secondary-button"} type="button" onClick={() => onAnalyzeAgain(conflict)}>
          {conflict.batch ? words.analyzeBatchAgain.replace("{count}", String(conflict.batch.selections.length)) : words.analyzeAgain}
        </button>
        <button ref={initialFocusRef} className="primary-button" type="button" onClick={newCount ? onSkipExisting : () => onOpenExisting(existing.manifestPath)}>
          {newCount ? words.importNewOnly.replace("{count}", String(newCount)) : words.openExistingArchive}<ArrowIcon size={15} />
        </button>
      </footer>
    </DialogPrimitive>
  );
}

interface DeleteArchiveDialogProps {
  words: AppWords;
  target: DemoLibraryEntry;
  deleting: boolean;
  initialFocusRef: RefObject<HTMLButtonElement | null>;
  onDismiss: () => void;
  onDelete: () => void;
}

export function DeleteArchiveDialog({ words, target, deleting, initialFocusRef, onDismiss, onDelete }: DeleteArchiveDialogProps) {
  return (
    <DialogPrimitive labelledBy="delete-archive-title" describedBy="delete-archive-description" onDismiss={() => { if (!deleting) onDismiss(); }} initialFocusRef={initialFocusRef} dismissOnScrimClick={false}>
      <header className="dialog-header warning-header">
        <span><AlertIcon size={18} /></span>
        <h2 id="delete-archive-title">{words.deleteArchiveTitle}</h2>
        <button className="icon-button" type="button" disabled={deleting} onClick={onDismiss} aria-label={words.close}><CloseIcon size={16} /></button>
      </header>
      <p id="delete-archive-description" className="dialog-description">{words.deleteArchiveBody}</p>
      <strong className="dialog-target-name">{target.displayName || fileName(target.root) || target.demoId}</strong>
      <footer className="dialog-actions">
        <button ref={initialFocusRef} className="secondary-button" type="button" disabled={deleting} onClick={onDismiss}>{words.cancel}</button>
        <button className="danger-button" type="button" disabled={deleting} onClick={onDelete}>{deleting ? words.deletingArchive : words.deleteArchive}</button>
      </footer>
    </DialogPrimitive>
  );
}

export function ReparseDialog({ words, onDismiss, onConfirm }: { words: AppWords; onDismiss: () => void; onConfirm: () => void }) {
  return (
    <DialogPrimitive labelledBy="reparse-title" describedBy="reparse-description" onDismiss={onDismiss} dismissOnScrimClick={false}>
      <header className="dialog-header warning-header"><span><AlertIcon size={18} /></span><h2 id="reparse-title">{words.reparseConfirmTitle}</h2></header>
      <p id="reparse-description" className="dialog-description">{words.reparseConfirmBody}</p>
      <footer className="dialog-actions">
        <button className="secondary-button" type="button" onClick={onDismiss}>{words.cancel}</button>
        <button className="danger-button" type="button" onClick={onConfirm}>{words.reparseConfirmAction}</button>
      </footer>
    </DialogPrimitive>
  );
}

interface CloseTaskDialogProps {
  words: AppWords;
  initialFocusRef: RefObject<HTMLButtonElement | null>;
  onDismiss: () => void;
  onExit: () => void;
}

export function CloseTaskDialog({ words, initialFocusRef, onDismiss, onExit }: CloseTaskDialogProps) {
  return (
    <DialogPrimitive labelledBy="close-task-title" describedBy="close-task-description" onDismiss={onDismiss} initialFocusRef={initialFocusRef} dismissOnScrimClick={false}>
      <header className="dialog-header warning-header"><span><AlertIcon size={18} /></span><h2 id="close-task-title">{words.closeTaskTitle}</h2></header>
      <p id="close-task-description" className="dialog-description">{words.closeTaskBody}</p>
      <footer className="dialog-actions">
        <button ref={initialFocusRef} className="primary-button" type="button" onClick={onDismiss}>{words.keepWorking}</button>
        <button className="danger-button" type="button" onClick={onExit}>{words.closeAnyway}</button>
      </footer>
    </DialogPrimitive>
  );
}
