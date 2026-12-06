/*---------------------------------------------------------------------------------------------
 * Copyright (c) 2026 unicbm. All rights reserved.
 * Licensed under the GNU Affero General Public License v3.0 only.
 * See LICENSE in the project root for license information.
 *--------------------------------------------------------------------------------------------*/

use crate::activity_log::{ActivityLogEntryDto, ActivityLogLevel};
use crate::{playback_installation::resolve_install_paths, CommandErrorDto, CommandResult};
use notify::{RecommendedWatcher, RecursiveMode, Watcher};
use serde::Serialize;
use std::collections::VecDeque;
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, State};

const TAIL_BYTES: u64 = 256 * 1024;

#[derive(Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiagnosticsSnapshot {
    revision: u64,
    session: String,
    log_error: Option<String>,
    log_path: Option<String>,
    entries: VecDeque<ActivityLogEntryDto>,
    #[serde(skip)]
    entries_revision: u64,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct DiagnosticsUpdate<'a> {
    revision: u64,
    session: &'a str,
    log_error: &'a Option<String>,
    log_path: &'a Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    entries: Option<&'a VecDeque<ActivityLogEntryDto>>,
}

#[derive(Default)]
struct LogTail {
    path: PathBuf,
    offset: u64,
    pending: Vec<u8>,
    entries: VecDeque<ActivityLogEntryDto>,
}

impl LogTail {
    fn read(&mut self, path: &Path) -> std::io::Result<bool> {
        let mut file = File::open(path)?;
        let length = file.metadata()?.len();
        let reset = self.path != path || length < self.offset;
        let mut changed = reset;
        if reset {
            self.path = path.to_owned();
            self.offset = 0;
            self.pending.clear();
            self.entries.clear();
        }
        if length.saturating_sub(self.offset) > TAIL_BYTES {
            self.offset = length - TAIL_BYTES;
            self.pending.clear();
            file.seek(SeekFrom::Start(self.offset))?;
            let mut bytes = Vec::new();
            file.take(TAIL_BYTES).read_to_end(&mut bytes)?;
            self.offset += bytes.len() as u64;
            if let Some(start) = bytes.iter().position(|b| *b == b'\n') {
                changed |= self.feed(&bytes[start + 1..]);
            }
        } else {
            file.seek(SeekFrom::Start(self.offset))?;
            let mut bytes = Vec::new();
            file.take(TAIL_BYTES).read_to_end(&mut bytes)?;
            self.offset += bytes.len() as u64;
            changed |= self.feed(&bytes);
        }
        Ok(changed)
    }

    fn feed(&mut self, bytes: &[u8]) -> bool {
        let mut changed = false;
        self.pending.extend_from_slice(bytes);
        while let Some(end) = self.pending.iter().position(|b| *b == b'\n') {
            let line = String::from_utf8_lossy(&self.pending[..end])
                .trim_end_matches('\r')
                .to_owned();
            self.pending.drain(..=end);
            if let Some(entry) = parse_css_line(&line) {
                changed = true;
                self.entries.push_back(entry);
                if self.entries.len() > 500 {
                    self.entries.pop_front();
                }
            } else if let Some(last) = self.entries.back_mut() {
                if last.message.len() < TAIL_BYTES as usize {
                    changed = true;
                    last.message.push('\n');
                    last.message.push_str(&line);
                }
            }
        }
        if self.pending.len() > TAIL_BYTES as usize {
            self.pending.clear();
        }
        changed
    }
}

fn parse_css_line(line: &str) -> Option<ActivityLogEntryDto> {
    let (timestamp, body) = line.split_once(" [")?;
    let timestamp = chrono::DateTime::parse_from_str(
        timestamp.trim_start_matches('\u{feff}'),
        "%Y-%m-%d %H:%M:%S%.f %:z",
    )
    .ok()?;
    let (level, body) = body.split_once("] ")?;
    let level = match level.trim() {
        "ERR" | "EROR" | "FTL" | "FATL" => ActivityLogLevel::Error,
        "WRN" | "WARN" => ActivityLogLevel::Warn,
        "DBG" | "DBUG" | "VRB" | "VERB" => ActivityLogLevel::Debug,
        _ => ActivityLogLevel::Info,
    };
    let (source, message) = body.strip_prefix("(cssharp:")?.split_once(") ")?;
    let mut entry = ActivityLogEntryDto::new(level, format!("server:{source}"), message.into());
    entry.timestamp_ms = timestamp.timestamp_millis().max(0) as u64;
    Some(entry)
}

struct Monitor {
    _watcher: RecommendedWatcher,
    root: PathBuf,
    tail: Arc<Mutex<LogTail>>,
    snapshot: Arc<Mutex<DiagnosticsSnapshot>>,
}

#[derive(Default)]
pub struct ServerDiagnosticsState(Mutex<Option<Monitor>>);

fn refresh(root: &Path, snapshot: &mut DiagnosticsSnapshot, tail: &mut LogTail) {
    snapshot.revision += 1;
    refresh_logs(root, snapshot, tail, true);
}

fn refresh_logs(
    root: &Path,
    snapshot: &mut DiagnosticsSnapshot,
    tail: &mut LogTail,
    discover: bool,
) -> bool {
    let read_logs = || -> std::io::Result<Option<PathBuf>> {
        if !discover && !tail.path.as_os_str().is_empty() {
            return Ok(Some(tail.path.clone()));
        }
        let mut latest = None;
        for item in fs::read_dir(root.join("logs"))? {
            let item = item?;
            let name = item.file_name().to_string_lossy().into_owned();
            if name.starts_with("log-cssharp")
                && name.ends_with(".txt")
                && item.file_type()?.is_file()
            {
                latest = latest.max(Some(item.path()));
            }
        }
        Ok(latest)
    };
    let mut changed = false;
    let result = read_logs().and_then(|path| {
        snapshot.log_path = path.as_ref().map(|p| p.to_string_lossy().into_owned());
        if let Some(path) = path {
            changed = tail.read(&path)?;
        } else {
            changed = !tail.entries.is_empty();
            *tail = LogTail::default();
        }
        Ok(())
    });
    snapshot.log_error = match result {
        Ok(()) => None,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            snapshot.log_path = None;
            changed = !tail.entries.is_empty();
            *tail = LogTail::default();
            None
        }
        Err(e) => Some(e.to_string()),
    };
    if changed {
        snapshot.entries = tail.entries.clone();
        snapshot.entries_revision += 1;
    }
    changed
}

#[derive(Default)]
struct PendingRefresh {
    logs: bool,
    discover_logs: bool,
    error: Option<String>,
}

impl PendingRefresh {
    fn merge(&mut self, next: Self) {
        self.logs |= next.logs;
        self.discover_logs |= next.discover_logs;
        if next.error.is_some() {
            self.error = next.error;
        }
    }
}

#[tauri::command]
pub fn configure_server_diagnostics(
    cs2_path: String,
    session: String,
    app: AppHandle,
    state: State<'_, ServerDiagnosticsState>,
) -> CommandResult<DiagnosticsSnapshot> {
    let error = |e: String| CommandErrorDto::new("server_diagnostics_failed", e);
    let mut monitor = state.0.lock().map_err(|e| error(e.to_string()))?;
    *monitor = None;
    let snapshot = Arc::new(Mutex::new(DiagnosticsSnapshot {
        session,
        ..Default::default()
    }));
    if cs2_path.trim().is_empty() {
        return Ok(snapshot.lock().unwrap().clone());
    }
    let paths = resolve_install_paths(Path::new(cs2_path.trim()))?;
    let root = paths.game_csgo.join("addons/counterstrikesharp");
    let mut watch_path = paths.game_csgo.join("addons");
    while !watch_path.is_dir() {
        if !watch_path.pop() {
            break;
        }
    }
    let snapshot_for_event = snapshot.clone();
    let root_for_event = root.clone();
    let tail = Arc::new(Mutex::new(LogTail::default()));
    let tail_for_event = tail.clone();
    let (sender, receiver) = mpsc::channel::<PendingRefresh>();
    let logs_path = root.join("logs");
    let mut watcher = notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
        let mut pending = PendingRefresh::default();
        match event {
            Ok(event) => {
                if event.kind.is_access() {
                    return;
                }
                let directory_changed = event.paths.iter().any(|p| logs_path.starts_with(p));
                pending.logs = directory_changed
                    || event.paths.iter().any(|p| {
                        p.parent() == Some(logs_path.as_path())
                            && p.file_name().is_some_and(|name| {
                                let name = name.to_string_lossy();
                                name.starts_with("log-cssharp") && name.ends_with(".txt")
                            })
                    });
                pending.discover_logs = pending.logs
                    && (directory_changed
                        || !event.kind.is_modify()
                        || matches!(
                            event.kind,
                            notify::EventKind::Modify(notify::event::ModifyKind::Name(_))
                        ));
            }
            Err(e) => {
                pending.error = Some(e.to_string());
            }
        }
        if pending.logs || pending.error.is_some() {
            let _ = sender.send(pending);
        }
    })
    .map_err(|e| error(e.to_string()))?;
    watcher
        .watch(&watch_path, RecursiveMode::Recursive)
        .map_err(|e| error(e.to_string()))?;
    let initial = {
        let mut data = snapshot.lock().map_err(|e| error(e.to_string()))?;
        let mut tail = tail.lock().map_err(|e| error(e.to_string()))?;
        refresh(&root, &mut data, &mut tail);
        data.clone()
    };
    std::thread::spawn(move || {
        let mut emitted_entries_revision = None;
        while let Ok(mut pending) = receiver.recv() {
            let deadline = Instant::now() + Duration::from_millis(75);
            while Instant::now() < deadline {
                match receiver.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
                    Ok(next) => pending.merge(next),
                    Err(mpsc::RecvTimeoutError::Timeout) => break,
                    Err(mpsc::RecvTimeoutError::Disconnected) => return,
                }
            }
            let Ok(mut snapshot) = snapshot_for_event.lock() else {
                return;
            };
            let mut changed = false;
            if pending.logs {
                let Ok(mut tail) = tail_for_event.lock() else {
                    return;
                };
                let previous_path = snapshot.log_path.clone();
                let previous_error = snapshot.log_error.clone();
                let entries_changed = refresh_logs(
                    &root_for_event,
                    &mut snapshot,
                    &mut tail,
                    pending.discover_logs,
                );
                changed |= entries_changed
                    || snapshot.log_path != previous_path
                    || snapshot.log_error != previous_error;
            }
            if let Some(error) = pending.error {
                changed |= snapshot.log_error.as_ref() != Some(&error);
                snapshot.log_error = Some(error);
            }
            if changed {
                snapshot.revision += 1;
                let entries_changed = emitted_entries_revision != Some(snapshot.entries_revision);
                let update = DiagnosticsUpdate {
                    revision: snapshot.revision,
                    session: &snapshot.session,
                    log_error: &snapshot.log_error,
                    log_path: &snapshot.log_path,
                    entries: entries_changed.then_some(&snapshot.entries),
                };
                let _ = app.emit("server-diagnostics", update);
                emitted_entries_revision = Some(snapshot.entries_revision);
            }
        }
    });
    *monitor = Some(Monitor {
        _watcher: watcher,
        root,
        tail,
        snapshot,
    });
    Ok(initial)
}

#[tauri::command]
pub fn server_diagnostics(
    state: State<'_, ServerDiagnosticsState>,
) -> CommandResult<DiagnosticsSnapshot> {
    let error = |e: String| CommandErrorDto::new("server_diagnostics_failed", e);
    let monitor = state.0.lock().map_err(|e| error(e.to_string()))?;
    match monitor.as_ref() {
        Some(monitor) => {
            let mut snapshot = monitor.snapshot.lock().map_err(|e| error(e.to_string()))?;
            let mut tail = monitor.tail.lock().map_err(|e| error(e.to_string()))?;
            refresh(&monitor.root, &mut snapshot, &mut tail);
            Ok(snapshot.clone())
        }
        None => Ok(DiagnosticsSnapshot::default()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tail_preserves_split_utf8_and_exception_stack() {
        let text = "2026-10-04 12:00:00.123 +08:00 [EROR] (cssharp:DemoTracer) 加载失败\nSystem.Exception: native module\n   at Plugin.Load()\n";
        let split = text.find('加').unwrap() + 1;
        let mut tail = LogTail::default();
        tail.feed(&text.as_bytes()[..split]);
        assert!(tail.entries.is_empty());
        tail.feed(&text.as_bytes()[split..]);
        let entry = &tail.entries[0];
        assert_eq!(entry.level, ActivityLogLevel::Error);
        assert_eq!(entry.source, "server:DemoTracer");
        assert_eq!(
            entry.message,
            "加载失败\nSystem.Exception: native module\n   at Plugin.Load()"
        );
        assert_eq!(entry.timestamp_ms, 1791086400123);
    }

    #[test]
    fn tail_reads_only_appends_and_resets_on_truncation_and_rotation() {
        use std::io::Write;
        let root = std::env::temp_dir().join(format!("dtr-log-tail-{}", uuid::Uuid::new_v4()));
        fs::create_dir(&root).unwrap();
        let first = root.join("log-cssharp20261004.txt");
        let second = root.join("log-cssharp20261005.txt");
        let line = "2026-10-04 12:00:00.000 +08:00 [INFO] (cssharp:DemoTracer) ready\n";
        fs::write(&first, line.repeat(2)).unwrap();
        let mut tail = LogTail::default();
        tail.read(&first).unwrap();
        let original_id = tail.entries[0].id.clone();
        fs::OpenOptions::new()
            .append(true)
            .open(&first)
            .unwrap()
            .write_all(line.as_bytes())
            .unwrap();
        tail.read(&first).unwrap();
        assert_eq!(tail.entries.len(), 3);
        assert_eq!(tail.entries[0].id, original_id);
        fs::write(&first, line).unwrap();
        tail.read(&first).unwrap();
        assert_eq!(tail.entries.len(), 1);
        fs::write(&second, line.replace("ready", "next day")).unwrap();
        tail.read(&second).unwrap();
        assert_eq!(tail.entries.len(), 1);
        assert_eq!(tail.entries[0].message, "next day");
        fs::remove_dir_all(root).unwrap();
    }
}
