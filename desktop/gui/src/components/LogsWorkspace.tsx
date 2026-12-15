/*---------------------------------------------------------------------------------------------
 * Copyright (c) 2026 unicbm. All rights reserved.
 * Licensed under the GNU Affero General Public License v3.0 only.
 * See LICENSE in the project root for license information.
 *--------------------------------------------------------------------------------------------*/

import { memo, useDeferredValue, useEffect, useMemo, useRef, useState } from "react";
import { FolderIcon, NoteIcon, RefreshIcon, TrashIcon } from "../icons";
import type { TextDictionary } from "../i18n";
import type { ActivityLogLevel, AppLogEntry, ServerDiagnostics } from "../types";
import { SearchField } from "./SearchField";
import { SelectControl } from "./SelectControl";
import { SwitchControl } from "./SwitchControl";

type LogFilter = "all" | ActivityLogLevel;
export type ActivityLogRange = "today" | "sevenDays" | "all";

interface LogsWorkspaceProps {
  words: TextDictionary;
  entries: AppLogEntry[];
  diagnostics: ServerDiagnostics | null;
  transportError: string | null;
  loading: boolean;
  range: ActivityLogRange;
  onRangeChange: (range: ActivityLogRange) => void;
  onRefresh: () => void;
  onOpenFolder: () => void;
  onClear: () => void;
}

function formatLogTime(timestampMs: number): string {
  const date = new Date(timestampMs);
  const part = (value: number) => String(value).padStart(2, "0");
  return `${part(date.getMonth() + 1)}-${part(date.getDate())} ${part(date.getHours())}:${part(date.getMinutes())}:${part(date.getSeconds())}`;
}

const LogEntry = memo(function LogEntry({ entry }: { entry: AppLogEntry }) {
  const [firstLine, ...details] = entry.message.split("\n");
  return (
    <article className={`log-entry is-${entry.level}`}>
      <time dateTime={new Date(entry.timestampMs).toISOString()}>{formatLogTime(entry.timestampMs)}</time>
      <strong>{entry.level.toUpperCase()}</strong>
      <span className="log-source" title={entry.source}>{entry.source.replace(/^server:/, "")}</span>
      {details.length ? <details><summary>{firstLine}</summary><pre>{details.join("\n")}</pre></details> : <p>{firstLine}</p>}
    </article>
  );
});

export function LogsWorkspace({ words, entries, diagnostics, transportError, loading, range,
  onRangeChange, onRefresh, onOpenFolder, onClear }: LogsWorkspaceProps) {
  const [level, setLevel] = useState<LogFilter>("all");
  const [source, setSource] = useState("all");
  const [query, setQuery] = useState("");
  const [following, setFollowing] = useState(true);
  const scrollRef = useRef<HTMLDivElement | null>(null);
  const errors = [transportError, diagnostics?.logError].filter(Boolean);
  const search = useDeferredValue(query.trim().toLocaleLowerCase());
  const filtering = level !== "all" || source !== "all" || search !== "";
  const filtered = useMemo(() => entries.filter((entry) => {
    if (level !== "all" && entry.level !== level) return false;
    if (source !== "all" && entry.source.startsWith("server:") !== (source === "server")) return false;
    return !search || `${entry.source} ${entry.message}`.toLocaleLowerCase().includes(search);
  }), [entries, level, search, source]);
  const rows = useMemo(() => filtered.map(entry => <LogEntry key={entry.id} entry={entry} />), [filtered]);
  useEffect(() => {
    if (following && scrollRef.current) scrollRef.current.scrollTop = scrollRef.current.scrollHeight;
  }, [filtered, following]);

  return (
    <section className="logs-workspace" aria-label={words.logsTitle}>
      <div className="logs-errors">
        {errors.map((error, index) => <pre className="logs-transport-error" role="alert" key={index}>{error}</pre>)}
      </div>

      <div className="logs-toolbar">
        <SelectControl value={range} highlighted={range !== "today"} label={words.logsRange} options={[
          { value: "today", label: words.logsRangeToday }, { value: "sevenDays", label: words.logsRangeSevenDays }, { value: "all", label: words.logsRangeAll },
        ]} onChange={(value) => onRangeChange(value as ActivityLogRange)} />
        <SelectControl value={level} highlighted={level !== "all"} label={words.logsFilter} options={[
          { value: "all", label: words.logsLevelAll }, { value: "debug", label: "DEBUG" }, { value: "info", label: "INFO" },
          { value: "warn", label: "WARN" }, { value: "error", label: "ERROR" },
        ]} onChange={(value) => setLevel(value as LogFilter)} />
        <SelectControl value={source} highlighted={source !== "all"} label={words.logsSource} options={[
          { value: "all", label: words.logsSourceAll }, { value: "gui", label: words.logsSourceGui }, { value: "server", label: words.logsSourceServer },
        ]} onChange={setSource} />
        <SearchField value={query} placeholder={words.logsSearchPlaceholder} clearLabel={words.clearSearch} onChange={setQuery} />
        <div className="logs-toolbar-actions">
          <button className="icon-button" type="button" onClick={onOpenFolder} aria-label={words.logsOpenFolder} title={words.logsOpenFolder}><FolderIcon size={16} /></button>
          <button className="icon-button" type="button" disabled={loading} onClick={onRefresh} aria-label={words.logsRefresh} title={words.logsRefresh}><RefreshIcon className={loading ? "release-spin" : undefined} size={16} /></button>
          <button className="icon-button" type="button" disabled={entries.length === 0} onClick={onClear} aria-label={words.logsClear} title={words.logsClear}><TrashIcon size={16} /></button>
        </div>
      </div>

      <div className="logs-scroll" ref={scrollRef} role="log" aria-live="off" onScroll={(event) => {
        const node = event.currentTarget;
        setFollowing(node.scrollHeight - node.scrollTop - node.clientHeight < 24);
      }}>
        {rows.length ? rows : (
          <div className="logs-empty">
            <NoteIcon size={34} />
            {entries.length ? words.logsEmpty : words.logsRangeEmpty}
            {filtering && (
              <button className="text-button" type="button" onClick={() => {
                setQuery("");
                setLevel("all");
                setSource("all");
              }}>{words.resetFilters}</button>
            )}
          </div>
        )}
      </div>
      <footer className="logs-footer">
        {filtering && <strong>{filtered.length} / {entries.length}</strong>}
        <span title={diagnostics?.logPath || undefined}>{diagnostics?.logPath || words.logsNoServerFile}</span>
        <label htmlFor="logs-follow">{words.logsFollow}</label>
        <SwitchControl id="logs-follow" checked={following} label={words.logsFollow} onChange={setFollowing} />
      </footer>
    </section>
  );
}
