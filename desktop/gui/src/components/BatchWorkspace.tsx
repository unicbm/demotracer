/*---------------------------------------------------------------------------------------------
 * Copyright (c) 2026 unicbm. All rights reserved.
 * Licensed under the GNU Affero General Public License v3.0 only.
 * See LICENSE in the project root for license information.
 *--------------------------------------------------------------------------------------------*/

import { useEffect, useMemo, useRef, useState } from "react";
import type { TextDictionary } from "../i18n";
import { formatBytes, formatDuration } from "../displayFormat";
import {
  AlertIcon,
  ArrowIcon,
  CheckIcon,
  FolderIcon,
  ReplayIcon,
} from "../icons";
import type { Language } from "../types";
import { changeBatchSelection, type BatchItemProgress, type BatchJobPhase, type BatchRunState } from "../batchSession";
import { ListPagination, PAGE_SIZE } from "./ListPagination";
import { navigateCheckboxes } from "./listNavigation";
import { SearchField } from "./SearchField";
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
  readProgress: (id: string) => BatchItemProgress | undefined;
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
  onRetryJob: (jobId?: string) => void;
  onOpenArchive?: (job: BatchJobItem) => void;
}

const COPY = {
  zh: {
    reselect: "重新选择", selected: "已选 {count} / {total}", selectAll: "全选", clear: "取消选择",
    selectMatches: "全选匹配项", clearMatches: "取消匹配项", search: "搜索文件名或目录",
    outside: "另有 {count} 个已选文件不在搜索结果中", clearOutside: "取消这些选择",
    noResults: "没有匹配的 Demo", replace: "将替换", cosmetics: "导出饰品", sound: "完成提醒",
    processed: "已处理 {done} / {total}", onlyFailed: "仅看失败", retryAll: "重试全部失败项",
    retry: "重试", open: "打开", start: "开始导入", resume: "继续导入",
    stop: "完成当前项后暂停", stopping: "正在等待当前项完成", finish: "返回回放库",
    follow: "定位当前任务", exit: "取消导入", folder: "所在目录", name: "文件名", size: "大小", status: "状态",
    phase: {
      queued: "等待", decompressing: "解压", parsing: "解析", analyzing: "分析", converting: "写入",
      validating: "验证", completed: "已入库", failed: "失败",
    },
  },
  en: {
    reselect: "Choose again", selected: "{count} of {total} selected", selectAll: "Select all", clear: "Clear selection",
    selectMatches: "Select matches", clearMatches: "Clear matches", search: "Search files or folders",
    outside: "{count} selected outside the search results", clearOutside: "Deselect those files",
    noResults: "No matching demos", replace: "Will replace", cosmetics: "Cosmetics", sound: "Completion sound",
    processed: "Processed {done} of {total}", onlyFailed: "Failures only", retryAll: "Retry all failed",
    retry: "Retry", open: "Open", start: "Start import", resume: "Resume",
    stop: "Pause after current demo", stopping: "Finishing current demo", finish: "Back to library",
    follow: "Show current task", exit: "Cancel import", folder: "Folder", name: "File name", size: "Size", status: "Status",
    phase: {
      queued: "Queued", decompressing: "Decompressing", parsing: "Parsing", analyzing: "Analyzing", converting: "Writing",
      validating: "Validating", completed: "Imported", failed: "Failed",
    },
  },
};

function isJobActive(phase: BatchJobPhase): boolean {
  return phase !== "queued" && phase !== "failed" && phase !== "completed";
}

// Export may emit hundreds of per-player events. Only the running row needs live updates.
function LiveProgress({ job, readProgress }: { job: BatchJobItem; readProgress: BatchWorkspaceProps["readProgress"] }) {
  const [now, setNow] = useState(Date.now);
  useEffect(() => {
    const timer = window.setInterval(() => setNow(Date.now()), 200);
    return () => window.clearInterval(timer);
  }, []);
  const progress = readProgress(job.id)?.progress;
  return <>
    <progress max={1} value={progress ?? undefined} aria-label={job.fileName} />
    {job.startedAtMs != null ? <time>{formatDuration((now - job.startedAtMs) / 1000)}</time> : null}
  </>;
}

function FileLabel({ path, name }: { path: string; name: string }) {
  const parent = path.slice(0, -name.length).replace(/[\\/]+$/, "");
  // Preserve the identifying map/segment suffix when multiple names share a long prefix.
  const suffix = name.match(/.{1,10}\.dem(?:\.zst)?$/iu)?.index ?? name.length;
  return <>
    <strong className="batch-file-name" title={path}><span>{name.slice(0, suffix)}</span><span>{name.slice(suffix)}</span></strong>
    <span className="batch-folder" title={parent}><FolderIcon size={16} /><bdi>{parent.split(/[\\/]/).at(-1)}</bdi></span>
  </>;
}

export function BatchWorkspace({
  words, language, notice, candidates, selectedCandidateIds, runState, startDisabled, canResume,
  jobs, readProgress, summary, soundNotifications, experimentalFastParse, onFastParseChange,
  exportCosmetics, cosmeticOptionsLocked, onChooseDemos, onBack, onSelectionChange,
  onSoundNotificationsChange, onCosmeticOptionsChange, onStart, onResume, onStop, onFinish,
  onRetryJob, onOpenArchive,
}: BatchWorkspaceProps) {
  const copy = COPY[language];
  const working = runState === "running" || runState === "stopping";
  const choosing = jobs.length === 0;
  const [query, setQuery] = useState("");
  const [failedOnly, setFailedOnly] = useState(false);
  const [manualPage, setManualPage] = useState<number | null>(null);
  const anchor = useRef<string | null>(null);
  const list = useRef<HTMLDivElement>(null);
  const selected = useMemo(() => new Set(selectedCandidateIds), [selectedCandidateIds]);
  const selectedSize = useMemo(() => candidates.reduce(
    (total, candidate) => total + (selected.has(candidate.id) ? Number(candidate.sizeBytes) : 0), 0,
  ), [candidates, selected]);
  const replacing = useMemo(() => candidates.filter((item) =>
    item.status === "ready" && item.reason && selected.has(item.id)).length, [candidates, selected]);
  const search = query.trim().toLowerCase();
  const filtered = useMemo(() => search
    ? candidates.filter((item) => item.path.toLowerCase().includes(search))
    : candidates, [candidates, search]);
  const ready = useMemo(() => filtered.filter((item) => item.status === "ready").map((item) => item.id), [filtered]);
  const selectedMatches = useMemo(() => ready.reduce(
    (count, id) => count + Number(selected.has(id)), 0,
  ), [ready, selected]);
  const allChecked = ready.length > 0 && selectedMatches === ready.length;
  const outside = selected.size - selectedMatches;
  const failures = failedOnly && summary.failed > 0;
  const visibleJobs = failures ? jobs.filter((job) => job.phase === "failed") : jobs;
  const active = working ? jobs.findIndex((job) => isJobActive(job.phase)) : -1;
  const count = choosing ? filtered.length : visibleJobs.length;
  const pages = Math.max(1, Math.ceil(count / PAGE_SIZE));
  const followIndex = active >= 0 ? active : jobs.findIndex((job) => job.phase === "queued");
  const page = Math.min(pages - 1, manualPage ?? (failures ? 0 : Math.floor(Math.max(0, followIndex) / PAGE_SIZE)));
  const offset = page * PAGE_SIZE;
  const processed = summary.completed + summary.failed;

  useEffect(() => {
    if (working && manualPage === null && !failures) {
      list.current?.querySelector(".is-active")?.scrollIntoView({ block: "nearest" });
    }
  }, [active, working, manualPage, failures, page]);

  function toggle(id: string, checked: boolean, range: boolean) {
    const from = range && anchor.current ? ready.indexOf(anchor.current) : -1;
    const to = ready.indexOf(id);
    const ids = from < 0 ? [id] : ready.slice(Math.min(from, to), Math.max(from, to) + 1);
    anchor.current = id;
    onSelectionChange(changeBatchSelection(selected, ids, checked));
  }

  return (
    <section className="batch-workspace" aria-labelledby="batch-workspace-title">
      <header className="batch-heading">
        <h1 id="batch-workspace-title">{words.navImport}</h1>
        <span role="status">{choosing
          ? copy.selected.replace("{count}", String(selected.size)).replace("{total}", String(candidates.length))
          : copy.processed.replace("{done}", String(processed)).replace("{total}", String(summary.total))}</span>
        {summary.failed > 0 ? <span className="batch-failed">{copy.phase.failed} {summary.failed}</span> : null}
        <div className="batch-heading-actions">
          {choosing ? <>
            <button className="quiet-button" type="button" onClick={onChooseDemos} disabled={startDisabled}><FolderIcon size={16} />{copy.reselect}</button>
            <button className="quiet-button" type="button" onClick={onBack}>{copy.exit}</button>
          </> : working || canResume ? <button className="quiet-button" type="button" onClick={onBack}>{copy.finish}</button> : null}
        </div>
      </header>

      {choosing && (notice || replacing > 0) ? <div className="batch-notice" role="status">
        {replacing > 0 ? <strong><AlertIcon size={16} />{words.batchNoticeReplacing.replace("{count}", String(replacing))}</strong> : null}
        {notice}
      </div> : null}
      {choosing ? <div className="batch-tools">
        <SearchField value={query} placeholder={copy.search} clearLabel={words.clearSearch}
          onChange={(value) => { setQuery(value); setManualPage(null); anchor.current = null; }} />
        <button className="text-button" type="button" disabled={!selectedMatches}
          onClick={() => { anchor.current = null; onSelectionChange(changeBatchSelection(selected, ready, false)); }}>
          {search ? copy.clearMatches : copy.clear}
        </button>
      </div> : <div className="batch-tools batch-progress">
        {summary.total > 0 ? <strong>{Math.floor(processed * 100 / summary.total)}%</strong> : null}
        <progress aria-label={words.navImport} value={processed} max={summary.total} />
        {summary.failed > 0 ? <button type="button" className="secondary-button" aria-pressed={failures}
          onClick={() => { setFailedOnly(!failures); setManualPage(null); }}>{copy.onlyFailed}</button> : null}
        {working && (manualPage !== null || failures) ? <button type="button" className="text-button"
          onClick={() => { setManualPage(null); setFailedOnly(false); }}>{copy.follow}</button> : null}
      </div>}
      {choosing && search && outside > 0 ? <div className="batch-outside">
        <span role="status">{copy.outside.replace("{count}", String(outside))}</span>
        <button className="text-button" type="button" onClick={() => {
          anchor.current = null;
          const matches = new Set(ready);
          onSelectionChange(selectedCandidateIds.filter((id) => matches.has(id)));
        }}>{copy.clearOutside}</button>
      </div> : null}

      <div className="batch-columns">
        {choosing ? (
          <input type="checkbox" checked={allChecked} disabled={!ready.length}
            ref={(node) => { if (node) node.indeterminate = selectedMatches > 0 && !allChecked; }}
            aria-label={search ? copy.selectMatches : copy.selectAll}
            title={search ? copy.selectMatches : copy.selectAll}
            onChange={(event) => { anchor.current = null; onSelectionChange(changeBatchSelection(selected, ready, event.target.checked)); }} />
        ) : <span>#</span>}
        <span>{copy.name}</span><span>{copy.folder}</span>
        <span>{choosing ? copy.size : copy.status}</span>
      </div>
      <div className="batch-list" ref={list} key={`${choosing}-${page}-${failures}-${search}`} onKeyDown={choosing ? navigateCheckboxes : undefined}>
        {choosing ? filtered.slice(offset, offset + PAGE_SIZE).map((candidate) => {
          const checked = selected.has(candidate.id);
          const imported = candidate.status === "imported";
          return (
            <label className="batch-candidate" key={candidate.id}>
              <input type="checkbox" disabled={imported} checked={checked}
                onChange={(event) => toggle(candidate.id, event.target.checked, (event.nativeEvent as MouseEvent).shiftKey)} />
              <FileLabel path={candidate.path} name={candidate.fileName} />
              <span className="batch-size">
                {candidate.reason ? <small title={candidate.reason}>{imported ? copy.phase.completed : copy.replace}</small> : null}
                {formatBytes(candidate.sizeBytes)}
              </span>
            </label>
          );
        }) : visibleJobs.slice(offset, offset + PAGE_SIZE).map((job, index) => {
          const running = working && isJobActive(job.phase);
          return (
            <article className={`batch-job is-${job.phase}${running ? " is-active" : ""}`} key={job.id}>
              <span>{offset + index + 1}</span>
              <FileLabel path={job.path} name={job.fileName} />
              <div className="batch-job-state">
                {running ? <LiveProgress job={job} readProgress={readProgress} /> : job.startedAtMs && job.finishedAtMs
                  ? <time>{formatDuration((job.finishedAtMs - job.startedAtMs) / 1000)}</time> : null}
                <span className="batch-state-label">
                  {job.phase === "completed" ? <CheckIcon size={16} /> : job.phase === "failed" ? <AlertIcon size={16} /> : null}
                  {copy.phase[job.phase]}
                </span>
                {!working && job.phase === "failed" ? <button type="button" className="quiet-button" disabled={startDisabled}
                  onClick={() => onRetryJob(job.id)}><ReplayIcon size={14} />{copy.retry}</button> : null}
                {!working && job.outputPath && onOpenArchive ? <button type="button" className="quiet-button"
                  onClick={() => onOpenArchive(job)}>{copy.open}<ArrowIcon size={14} /></button> : null}
              </div>
              {job.error ? <p className="batch-job-error" data-selectable="true">{job.error}</p> : null}
            </article>
          );
        })}
        {count === 0 ? <div className="batch-empty">{copy.noResults}</div> : null}
      </div>

      <ListPagination words={words} page={page} total={count} onChange={setManualPage} />
      <footer className="batch-footer">
        {!working && (choosing || canResume) ? <div className="batch-options">
          <label htmlFor="batch-fast-parse">{words.experimentalFastParse}</label>
          <SwitchControl id="batch-fast-parse" checked={experimentalFastParse} disabled={cosmeticOptionsLocked} label={words.experimentalFastParse} onChange={onFastParseChange} />
          <label htmlFor="batch-cosmetics">{copy.cosmetics}</label>
          <SwitchControl id="batch-cosmetics" checked={exportCosmetics} disabled={cosmeticOptionsLocked} label={copy.cosmetics} onChange={(exportCosmetics) => onCosmeticOptionsChange({ exportCosmetics })} />
          <label htmlFor="batch-completion-sound">{copy.sound}</label>
          <SwitchControl id="batch-completion-sound" checked={soundNotifications} label={copy.sound} onChange={onSoundNotificationsChange} />
        </div> : null}
        {choosing && selected.size > 0 ? <span className="batch-size">{formatBytes(selectedSize)}</span> : null}
        {!choosing && summary.completed > 0 ? <span className="batch-completed">
          <CheckIcon size={16} />{copy.phase.completed} {summary.completed}
        </span> : null}
        {working ? (
          <button className="secondary-button" type="button" onClick={onStop} disabled={runState === "stopping"}>
            {runState === "stopping" ? copy.stopping : copy.stop}
          </button>
        ) : canResume ? (
          <button className="primary-button" type="button" disabled={startDisabled} onClick={onResume}><ReplayIcon size={15} />{copy.resume}</button>
        ) : choosing ? (
          <button className="primary-button" type="button" disabled={startDisabled || selected.size === 0}
            onClick={() => { setManualPage(null); onStart([...selected]); }}>{copy.start}<ArrowIcon size={15} /></button>
        ) : <>
          {summary.failed > 0 ? <button type="button" className="secondary-button" disabled={startDisabled}
            onClick={() => onRetryJob()}><ReplayIcon size={15} />{copy.retryAll}</button> : null}
          <button className="primary-button" type="button" onClick={onFinish}>{copy.finish}<ArrowIcon size={15} /></button>
        </>}
      </footer>
    </section>
  );
}
