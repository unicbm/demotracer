/*---------------------------------------------------------------------------------------------
 * Copyright (c) 2026 unicbm. All rights reserved.
 * Licensed under the GNU Affero General Public License v3.0 only.
 * See LICENSE in the project root for license information.
 *--------------------------------------------------------------------------------------------*/

import { useEffect, useMemo, useState } from "react";
import type { TextDictionary } from "../i18n";
import { formatBytes, formatDuration } from "../displayFormat";
import {
  AlertIcon,
  ArrowIcon,
  CheckIcon,
  CloseIcon,
  FolderIcon,
  ReplayIcon,
} from "../icons";
import type { Language } from "../types";
import { BATCH_SELECTION_LIMIT, type BatchJobPhase, type BatchRunState } from "../batchSession";
import { SwitchControl } from "./SwitchControl";

export type BatchCandidateStatus = "ready" | "imported";

export interface BatchImportCandidate {
  id: string;
  path: string;
  fileName: string;
  sizeBytes: number | string;
  status: BatchCandidateStatus;
  reason?: string | null;
}

export interface BatchJobItem {
  id: string;
  path: string;
  fileName: string;
  phase: BatchJobPhase;
  /** Normalized 0..1 progress. Omit when the active phase is indeterminate. */
  progress?: number | null;
  startedAtMs?: number;
  finishedAtMs?: number;
  error?: string | null;
  outputPath?: string | null;
}

export interface BatchRunSummary {
  total: number;
  completed: number;
  failed: number;
}

export interface BatchWorkspaceProps {
  words: TextDictionary;
  language: Language;
  notice?: string | null;
  candidates: readonly BatchImportCandidate[];
  selectedCandidateIds: readonly string[];
  runState: BatchRunState;
  startDisabled: boolean;
  canResume: boolean;
  jobs: readonly BatchJobItem[];
  summary: BatchRunSummary;
  soundNotifications: boolean;
  experimentalFastParse: boolean;
  onFastParseChange: (enabled: boolean) => void;
  exportCosmetics: boolean;
  cosmeticOptionsLocked: boolean;
  onChooseDemos: () => void;
  onBack: () => void;
  onSelectionChange: (candidateIds: string[]) => void;
  onSoundNotificationsChange: (enabled: boolean) => void;
  onCosmeticOptionsChange: (patch: {
    exportCosmetics?: boolean;
  }) => void;
  onStart: (candidateIds: string[]) => void;
  onResume: () => void;
  onStop: () => void;
  onFinish: () => void;
  onRetryJob?: (jobId: string) => void;
  onOpenArchive?: (job: BatchJobItem) => void;
}

interface BatchCopy {
  title: string;
  reselect: string;
  close: string;
  selected: string;
  selectAll: string;
  clear: string;
  noCandidates: string;
  replace: string;
  settings: string;
  cosmetics: string;
  sound: string;
  progress: string;
  failed: string;
  processed: string;
  phase: Record<BatchJobPhase, string>;
  retry: string;
  openArchive: string;
  start: string;
  resume: string;
  stop: string;
  stopping: string;
  finish: string;
}

const COPY: Record<Language, BatchCopy> = {
  zh: {
    title: "导入 Demo",
    reselect: "重新选择",
    close: "关闭",
    selected: "已选 {count} / {limit}",
    selectAll: "全选",
    clear: "取消选择",
    noCandidates: "没有可处理的 Demo",
    replace: "替换",
    settings: "设置",
    cosmetics: "饰品",
    sound: "完成提醒",
    progress: "进度",
    failed: "失败",
    processed: "已处理 {done} / {total}",
    phase: {
      queued: "等待",
      decompressing: "解压",
      parsing: "解析",
      analyzing: "分析",
      converting: "写入",
      validating: "验证",
      completed: "已入库",
      failed: "失败",
    },
    retry: "重试",
    openArchive: "打开",
    start: "开始导入",
    resume: "继续",
    stop: "停止派发",
    stopping: "正在停止",
    finish: "结束并返回回放库",
  },
  en: {
    title: "Import demos",
    reselect: "Choose again",
    close: "Close",
    selected: "Selected {count} of {limit}",
    selectAll: "Select all",
    clear: "Clear selection",
    noCandidates: "No demos available",
    replace: "Replace",
    settings: "Settings",
    cosmetics: "Cosmetics",
    sound: "Completion sound",
    progress: "Progress",
    failed: "Failed",
    processed: "Processed {done} of {total}",
    phase: {
      queued: "Queued",
      decompressing: "Decompressing",
      parsing: "Parsing",
      analyzing: "Analyzing",
      converting: "Writing",
      validating: "Validating",
      completed: "Imported",
      failed: "Failed",
    },
    retry: "Retry",
    openArchive: "Open",
    start: "Start import",
    resume: "Resume",
    stop: "Stop dispatch",
    stopping: "Stopping",
    finish: "Finish and return to library",
  },
};

function clampProgress(value: number | null | undefined): number | null {
  if (value === null || value === undefined || !Number.isFinite(value)) return null;
  return Math.min(1, Math.max(0, value));
}

function isCandidateSelectable(candidate: BatchImportCandidate): boolean {
  return candidate.status === "ready";
}

function isJobActive(phase: BatchJobPhase): boolean {
  return ["decompressing", "parsing", "analyzing", "converting", "validating"].includes(phase);
}

export function BatchWorkspace({
  words,
  language,
  notice,
  candidates,
  selectedCandidateIds,
  runState,
  startDisabled,
  canResume,
  jobs,
  summary,
  soundNotifications,
  experimentalFastParse,
  onFastParseChange,
  exportCosmetics,
  cosmeticOptionsLocked,
  onChooseDemos,
  onBack,
  onSelectionChange,
  onSoundNotificationsChange,
  onCosmeticOptionsChange,
  onStart,
  onResume,
  onStop,
  onFinish,
  onRetryJob,
  onOpenArchive,
}: BatchWorkspaceProps) {
  const copy = COPY[language];
  const selected = useMemo(
    () => new Set(selectedCandidateIds.slice(0, BATCH_SELECTION_LIMIT)),
    [selectedCandidateIds],
  );
  const working = runState === "running" || runState === "stopping";
  const [clock, setClock] = useState(Date.now);
  useEffect(() => {
    if (!working) return;
    setClock(Date.now());
    const timer = window.setInterval(() => setClock(Date.now()), 1000);
    return () => window.clearInterval(timer);
  }, [working]);
  const selectableCandidates = candidates.filter(isCandidateSelectable);
  const atLimit = selected.size >= BATCH_SELECTION_LIMIT;
  const showSelection = jobs.length === 0 || (!working && !canResume && selectableCandidates.length > 0);
  const processed = Math.min(summary.total, summary.completed + summary.failed);
  const overallProgress = summary.total > 0 ? Math.min(1, processed / summary.total) : 0;

  function toggleCandidate(candidate: BatchImportCandidate) {
    if (!isCandidateSelectable(candidate) || working) return;
    const next = new Set(selected);
    if (next.has(candidate.id)) next.delete(candidate.id);
    else if (next.size < BATCH_SELECTION_LIMIT) next.add(candidate.id);
    onSelectionChange([...next]);
  }

  function selectAll() {
    if (working) return;
    onSelectionChange(selectableCandidates.slice(0, BATCH_SELECTION_LIMIT).map((candidate) => candidate.id));
  }

  return (
    <section className="batch-workspace" aria-labelledby="batch-workspace-title">
      <header className="batch-heading">
        <h1 id="batch-workspace-title">{copy.title}</h1>
        <div className="batch-heading-actions">
          {!working ? <button className="quiet-button" type="button" onClick={onChooseDemos}>
            <FolderIcon size={15} />
            {copy.reselect}
          </button> : null}
          <button className="icon-button" type="button" onClick={onBack} aria-label={copy.close}>
            <CloseIcon size={16} />
          </button>
        </div>
      </header>

      {notice ? <div className="batch-notice" role="status">{notice}</div> : null}

      <div className="batch-content">
        {showSelection ? <section className="batch-candidate-pane" aria-labelledby="batch-candidate-title">
          <header className="batch-section-heading">
            <strong id="batch-candidate-title">{copy.selected.replace("{count}", String(selected.size)).replace("{limit}", String(BATCH_SELECTION_LIMIT))}</strong>
            <div>
              <button className="text-button" type="button" onClick={selectAll} disabled={working || selected.size === selectableCandidates.length || atLimit}>
                {copy.selectAll}
              </button>
              <button className="text-button" type="button" onClick={() => onSelectionChange([])} disabled={working || selected.size === 0}>
                {copy.clear}
              </button>
            </div>
          </header>

          <div className="batch-candidate-list">
            {candidates.length > 0 ? candidates.map((candidate) => {
              const selectable = isCandidateSelectable(candidate);
              const checked = selected.has(candidate.id);
              const disabled = working || !selectable || (!checked && atLimit);
              const replacing = candidate.status === "ready" && Boolean(candidate.reason);
              const status = replacing ? copy.replace : candidate.status === "imported" ? copy.phase.completed : null;
              return (
                <label
                  className={`batch-candidate is-${candidate.status}${checked ? " is-selected" : ""}`}
                  key={candidate.id}
                  title={candidate.reason || candidate.path}
                >
                  <input type="checkbox" checked={checked} disabled={disabled} onChange={() => toggleCandidate(candidate)} />
                  <span className="batch-candidate-check" aria-hidden="true">{checked ? <CheckIcon size={11} /> : null}</span>
                  <span className="batch-candidate-copy">
                    <strong title={candidate.path}>{candidate.fileName}</strong>
                    {status ? <small>{status}</small> : null}
                  </span>
                  <span className="batch-candidate-size">{formatBytes(candidate.sizeBytes)}</span>
                </label>
              );
            }) : <div className="batch-empty">{copy.noCandidates}</div>}
          </div>
        </section> : null}

        <div className="batch-control-pane">
          {!working && (showSelection || canResume) ? <section className="batch-settings" aria-label={copy.settings}>
            <div className="batch-toggle-list">
              <div className="batch-toggle-row">
                <label htmlFor="batch-fast-parse">{words.experimentalFastParse}</label>
                <SwitchControl id="batch-fast-parse" checked={experimentalFastParse} disabled={cosmeticOptionsLocked} label={words.experimentalFastParse} onChange={onFastParseChange} />
              </div>
              <div className="batch-toggle-row">
                <label htmlFor="batch-cosmetics">{copy.cosmetics}</label>
                <SwitchControl
                  id="batch-cosmetics"
                  checked={exportCosmetics}
                  disabled={cosmeticOptionsLocked}
                  label={copy.cosmetics}
                  onChange={(exportCosmetics) => onCosmeticOptionsChange({ exportCosmetics })}
                />
              </div>
              <div className="batch-toggle-row">
                <label htmlFor="batch-completion-sound">{copy.sound}</label>
                <SwitchControl id="batch-completion-sound" checked={soundNotifications} label={copy.sound} onChange={onSoundNotificationsChange} />
              </div>
            </div>
          </section> : null}

          {jobs.length > 0 || summary.total > 0 ? <section className="batch-monitor" aria-labelledby="batch-monitor-title">
            <header className="batch-section-heading">
              <strong id="batch-monitor-title">{copy.progress}</strong>
              <div className="batch-progress-summary" aria-live="polite">
                {summary.total > 0 ? (
                  <>
                    {summary.failed > 0 ? <span className="is-failed">{copy.failed} <b>{summary.failed}</b></span> : null}
                    <span>{copy.processed.replace("{done}", String(processed)).replace("{total}", String(summary.total))}</span>
                  </>
                ) : null}
              </div>
            </header>

            {summary.total > 0 ? (
              <div className="batch-overall-progress" aria-hidden="true">
                <span style={{ width: `${overallProgress * 100}%` }} />
              </div>
            ) : null}

            <div className="batch-job-list">
              {jobs.length > 0 ? jobs.map((job) => {
                const progress = clampProgress(job.progress);
                const active = isJobActive(job.phase);
                const elapsedSeconds = job.startedAtMs == null ? null
                  : Math.max(0, Math.floor(((job.finishedAtMs ?? clock) - job.startedAtMs) / 1000));
                return (
                  <article className={`batch-job is-${job.phase}`} key={job.id}>
                    <span className="batch-job-state" aria-hidden="true">
                      {job.phase === "completed" ? <CheckIcon size={12} /> : job.phase === "failed" ? <AlertIcon size={12} /> : <i />}
                    </span>
                    <div className="batch-job-main">
                      <header>
                        <strong title={job.path}>{job.fileName}</strong>
                        <span>{copy.phase[job.phase]}</span>
                      </header>
                      {active ? <div className={`batch-job-progress${progress === null ? " is-indeterminate" : ""}`} aria-hidden="true">
                        <span style={progress !== null ? { width: `${progress * 100}%` } : undefined} />
                      </div> : null}
                      {elapsedSeconds !== null ? (
                        <div className="batch-job-meta">
                          <small>{formatDuration(elapsedSeconds) ?? "—"}</small>
                        </div>
                      ) : null}
                      {job.error ? <p className="batch-job-error" role="alert">{job.error}</p> : null}
                    </div>
                    <div className="batch-job-actions">
                      {job.phase === "failed" && onRetryJob && !working ? (
                        <button className="quiet-button" type="button" onClick={() => onRetryJob(job.id)}>
                          <ReplayIcon size={13} />{copy.retry}
                        </button>
                      ) : null}
                      {job.phase === "completed" && onOpenArchive && !working ? (
                        <button className="quiet-button" type="button" onClick={() => onOpenArchive(job)}>
                          {copy.openArchive}<ArrowIcon size={13} />
                        </button>
                      ) : null}
                    </div>
                  </article>
                );
              }) : null}
            </div>
          </section> : null}
        </div>
      </div>

      <footer className="batch-footer">
        {working ? (
          <button className="secondary-button" type="button" onClick={onStop} disabled={runState === "stopping"}>
            {runState === "stopping" ? copy.stopping : copy.stop}
          </button>
        ) : canResume ? (
          <button className="secondary-button" type="button" onClick={onResume}>
            <ReplayIcon size={15} />{copy.resume}
          </button>
        ) : jobs.length > 0 && selected.size === 0 ? (
          <button className="primary-button" type="button" onClick={onFinish}>
            {copy.finish}<ArrowIcon size={15} />
          </button>
        ) : (
          <button className="primary-button" type="button" disabled={startDisabled || selected.size === 0} onClick={() => onStart([...selected])}>
            {copy.start}<ArrowIcon size={15} />
          </button>
        )}
      </footer>

    </section>
  );
}
