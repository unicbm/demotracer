/*---------------------------------------------------------------------------------------------
 * Copyright (c) 2026 unicbm. All rights reserved.
 * Licensed under the GNU Affero General Public License v3.0 only.
 * See LICENSE in the project root for license information.
 *--------------------------------------------------------------------------------------------*/

use super::{AppState, CommandErrorDto, CommandResult, TaskEvent, TaskPhase};
use crate::target_lock::TargetFileLock;
use cs2_demotracer::browser_analysis::BrowserDemoSource;
use cs2_demotracer::demo_reader::{is_supported_demo_path, is_zstd_demo_path};
use cs2_demotracer::demo_series::{group_demo_sources, resolve_demo_source};
use cs2_demotracer::model::Side;
use cs2_demotracer::quality::AnalysisOptions;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tauri::ipc::Channel;
use tauri::{AppHandle, Manager, State};

const BATCH_SCHEMA_VERSION: u32 = 2;
pub(crate) const MAX_BATCH_ITEMS: usize = 1024;

static NEXT_BATCH_NONCE: AtomicU64 = AtomicU64::new(1);
#[cfg(test)]
static NEXT_LEDGER_NONCE: AtomicU64 = AtomicU64::new(1);

#[derive(Default)]
pub(crate) struct BatchState {
    runtimes: Mutex<BTreeMap<String, Arc<BatchRuntime>>>,
}

struct BatchRuntime {
    ledger_path: PathBuf,
    ledger: Mutex<BatchLedgerDto>,
    cancel_requested: AtomicBool,
    running: AtomicBool,
}

impl BatchState {
    fn runtime(&self, batch_id: &str) -> CommandResult<Option<Arc<BatchRuntime>>> {
        Ok(self
            .runtimes
            .lock()
            .map_err(|_| {
                CommandErrorDto::new("batch_state_poisoned", "The batch registry is unavailable.")
            })?
            .get(batch_id)
            .cloned())
    }

    fn insert_runtime(&self, runtime: Arc<BatchRuntime>) -> CommandResult<()> {
        let batch_id = runtime.lock_ledger()?.batch_id.clone();
        self.runtimes
            .lock()
            .map_err(|_| {
                CommandErrorDto::new("batch_state_poisoned", "The batch registry is unavailable.")
            })?
            .insert(batch_id, runtime);
        Ok(())
    }
}

impl BatchRuntime {
    fn from_ledger(path: PathBuf, ledger: BatchLedgerDto) -> Self {
        Self {
            ledger_path: path,
            cancel_requested: AtomicBool::new(ledger.cancel_requested),
            ledger: Mutex::new(ledger),
            running: AtomicBool::new(false),
        }
    }

    fn lock_ledger(&self) -> CommandResult<MutexGuard<'_, BatchLedgerDto>> {
        self.ledger.lock().map_err(|_| {
            CommandErrorDto::new("batch_state_poisoned", "The batch state is unavailable.")
        })
    }

    fn snapshot(&self) -> CommandResult<BatchLedgerDto> {
        Ok(self.lock_ledger()?.clone())
    }

    fn update<T>(
        &self,
        mutate: impl FnOnce(&mut BatchLedgerDto) -> CommandResult<T>,
    ) -> CommandResult<T> {
        let mut ledger = self.lock_ledger()?;
        let value = mutate(&mut ledger)?;
        ledger.revision = ledger.revision.saturating_add(1);
        ledger.updated_at_ms = unix_time_ms(SystemTime::now());
        persist_ledger_atomic(&self.ledger_path, &ledger)?;
        Ok(value)
    }
}

struct RuntimeRunGuard {
    runtime: Arc<BatchRuntime>,
    _process_lock: TargetFileLock,
}

impl RuntimeRunGuard {
    fn acquire(runtime: Arc<BatchRuntime>) -> CommandResult<Self> {
        runtime
            .running
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .map_err(|_| {
                CommandErrorDto::new("batch_already_running", "This batch is already running.")
            })?;
        let process_lock = match acquire_batch_process_lock(&runtime.ledger_path) {
            Ok(lock) => lock,
            Err(error) => {
                runtime.running.store(false, Ordering::Release);
                return Err(error);
            }
        };
        Ok(Self {
            runtime,
            _process_lock: process_lock,
        })
    }
}

impl Drop for RuntimeRunGuard {
    fn drop(&mut self) {
        self.runtime.running.store(false, Ordering::Release);
    }
}

fn acquire_batch_process_lock(ledger_path: &Path) -> CommandResult<TargetFileLock> {
    let name = ledger_path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "batch.json".to_string());
    let path = ledger_path.with_file_name(format!("{name}.lock"));
    TargetFileLock::acquire(&path).map_err(|error| {
        let code = if error.kind() == std::io::ErrorKind::WouldBlock {
            "batch_locked"
        } else {
            "batch_lock_failed"
        };
        CommandErrorDto::at_path(code, format!("Could not lock this batch: {error}"), &path)
    })
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct BatchConversionSettingsDto {
    #[serde(default)]
    pub experimental_fast_parse: bool,
    #[serde(default)]
    pub include_suspicious: bool,
    #[serde(default)]
    pub full_round: bool,
    #[serde(default)]
    pub side: Side,
    #[serde(default = "default_max_round_seconds")]
    pub max_round_seconds: f32,
    #[serde(default = "default_true")]
    pub export_voice: bool,
    #[serde(default)]
    pub export_cosmetics: bool,
    #[serde(default)]
    pub export_stickers: bool,
    #[serde(default)]
    pub export_charms: bool,
}

impl Default for BatchConversionSettingsDto {
    fn default() -> Self {
        Self {
            experimental_fast_parse: false,
            include_suspicious: false,
            full_round: false,
            side: Side::Both,
            max_round_seconds: default_max_round_seconds(),
            export_voice: true,
            export_cosmetics: false,
            export_stickers: false,
            export_charms: false,
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct StartBatchImportRequest {
    pub source_roots: Vec<String>,
    pub library_root: String,
    pub demo_paths: Vec<String>,
    /// Existing archives are replaced only for these explicitly confirmed source demos.
    #[serde(default)]
    pub replace_demo_paths: Vec<String>,
    #[serde(default)]
    pub settings: BatchConversionSettingsDto,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ResumeBatchImportRequest {
    pub batch_id: String,
    #[serde(default)]
    pub retry_failed: bool,
    #[serde(default)]
    pub item_id: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct BatchIdRequest {
    pub batch_id: String,
}

/// Contract implemented by the parent module. The helper owns one parsed demo at a time,
/// chooses recommended rounds (or the request's explicit suspicious-round policy), and runs
/// the same staged conversion/validation path as the single-demo command.
#[derive(Debug, Clone)]
pub(crate) struct BatchProcessRequest {
    pub batch_id: String,
    pub item_id: String,
    pub source_path: PathBuf,
    pub library_root: PathBuf,
    pub settings: BatchConversionSettingsDto,
    pub replace_existing: bool,
}

#[derive(Debug, Clone)]
pub(crate) struct BatchProcessResult {
    pub archive_root: PathBuf,
    pub manifest_path: PathBuf,
    pub demo_sha256: String,
    pub map: String,
    pub server_name: Option<String>,
    pub demo_source: Option<BrowserDemoSource>,
    pub rounds_exported: usize,
    pub files_written: usize,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) enum BatchStatusDto {
    Pending,
    Running,
    Stopping,
    Paused,
    Completed,
    CompletedWithErrors,
}

#[derive(Debug, Clone, Copy, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) enum BatchItemStatusDto {
    Pending,
    Running,
    Completed,
    Failed,
}

#[derive(Debug, Clone, Copy, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) enum BatchItemPhaseDto {
    Queued,
    Decompressing,
    Parsing,
    Analyzing,
    Converting,
    Voice,
    Validating,
    Complete,
    Failed,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct BatchErrorDto {
    pub code: String,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
}

impl From<CommandErrorDto> for BatchErrorDto {
    fn from(value: CommandErrorDto) -> Self {
        Self {
            code: value.code,
            message: value.message,
            path: value.path,
        }
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct BatchItemDto {
    pub item_id: String,
    pub source_path: String,
    pub relative_path: String,
    pub file_name: String,
    pub size_bytes: String,
    pub modified_at_ms: Option<u64>,
    #[serde(default)]
    pub source_parts: Vec<BatchSourcePartDto>,
    #[serde(default)]
    pub replace_existing: bool,
    pub status: BatchItemStatusDto,
    pub phase: BatchItemPhaseDto,
    pub attempts: u32,
    pub demo_sha256: Option<String>,
    pub map: Option<String>,
    pub server_name: Option<String>,
    pub archive_root: Option<String>,
    pub manifest_path: Option<String>,
    pub rounds_exported: Option<usize>,
    pub files_written: Option<usize>,
    pub error: Option<BatchErrorDto>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct BatchSourcePartDto {
    pub part: u32,
    pub path: String,
    pub size_bytes: String,
    pub modified_at_ms: Option<u64>,
}

impl BatchItemDto {
    fn size_bytes_u64(&self) -> u64 {
        self.size_bytes.parse().unwrap_or(0)
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct BatchLedgerDto {
    pub schema_version: u32,
    pub batch_id: String,
    pub revision: u64,
    pub created_at_ms: u64,
    pub updated_at_ms: u64,
    pub source_root: String,
    pub library_root: String,
    pub settings: BatchConversionSettingsDto,
    pub status: BatchStatusDto,
    pub cancel_requested: bool,
    pub items: Vec<BatchItemDto>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct BatchListDto {
    pub batches: Vec<BatchLedgerDto>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub(crate) enum BatchEvent {
    Started {
        batch_id: String,
        ledger: Box<BatchLedgerDto>,
    },
    ItemPhase {
        batch_id: String,
        item_id: String,
        phase: BatchItemPhaseDto,
    },
    ItemTask {
        batch_id: String,
        item_id: String,
        task: TaskEvent,
    },
    ItemTelemetry {
        batch_id: String,
        item_id: String,
        result: BatchTaskTelemetryDto,
    },
    ItemCompleted {
        batch_id: String,
        item_id: String,
        archive_root: String,
        manifest_path: String,
        demo_source: Option<BrowserDemoSource>,
        rounds_exported: usize,
    },
    ItemFailed {
        batch_id: String,
        item_id: String,
        error: BatchErrorDto,
    },
    Paused {
        batch_id: String,
        completed: usize,
        failed: usize,
        pending: usize,
    },
    Finished {
        batch_id: String,
        completed: usize,
        failed: usize,
    },
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct BatchTaskTelemetryDto {
    kind: &'static str,
    outcome: &'static str,
    error_code: &'static str,
    demo_source: Option<BrowserDemoSource>,
    rounds: Option<usize>,
    duration_ms: u64,
}

// One timer per attempt, owned by the worker rather than React's event closure.
pub(crate) struct BatchTelemetry<'a> {
    report: &'a dyn Fn(BatchTaskTelemetryDto),
    started: Instant,
    kind: &'static str,
    demo_source: Option<BrowserDemoSource>,
}

impl<'a> BatchTelemetry<'a> {
    fn new(report: &'a dyn Fn(BatchTaskTelemetryDto)) -> Self {
        Self {
            report,
            started: Instant::now(),
            kind: "analysis",
            demo_source: None,
        }
    }

    pub(crate) fn analysis_completed(&mut self, source: Option<BrowserDemoSource>, rounds: usize) {
        assert_eq!(
            self.kind, "analysis",
            "analysis must complete once per attempt"
        );
        self.demo_source = source;
        self.emit("success", "-", Some(rounds));
        self.kind = "conversion";
        self.started = Instant::now();
    }

    fn finish(self, result: &CommandResult<BatchProcessResult>) {
        match result {
            Ok(result) => {
                assert_eq!(
                    self.kind, "conversion",
                    "conversion requires completed analysis"
                );
                self.emit("success", "-", Some(result.rounds_exported));
            }
            Err(error) => self.emit("failure", error.telemetry_error_code, None),
        }
    }

    fn emit(&self, outcome: &'static str, error_code: &'static str, rounds: Option<usize>) {
        (self.report)(BatchTaskTelemetryDto {
            kind: self.kind,
            outcome,
            error_code,
            demo_source: self.demo_source.clone(),
            rounds,
            duration_ms: duration_ms(self.started.elapsed()),
        });
    }
}

fn default_true() -> bool {
    true
}

fn default_max_round_seconds() -> f32 {
    AnalysisOptions::default().max_round_seconds
}

#[tauri::command]
pub(crate) async fn start_batch_import(
    app: AppHandle,
    request: StartBatchImportRequest,
    events: Channel<BatchEvent>,
    state: State<'_, BatchState>,
    app_state: State<'_, AppState>,
) -> CommandResult<BatchLedgerDto> {
    let _busy = app_state.acquire_busy()?;
    let runtime = tauri::async_runtime::spawn_blocking(move || {
        let ledger = build_batch_ledger(&request)?;
        let path = batch_ledger_path(&app, &ledger.batch_id)?;
        persist_ledger_atomic(&path, &ledger)?;
        Ok::<_, CommandErrorDto>(Arc::new(BatchRuntime::from_ledger(path, ledger)))
    })
    .await
    .map_err(|error| CommandErrorDto::new("batch_worker_failed", error.to_string()))??;
    state.insert_runtime(runtime.clone())?;
    run_runtime_async(runtime, events, None).await
}

#[tauri::command]
pub(crate) async fn resume_batch_import(
    app: AppHandle,
    request: ResumeBatchImportRequest,
    events: Channel<BatchEvent>,
    state: State<'_, BatchState>,
    app_state: State<'_, AppState>,
) -> CommandResult<BatchLedgerDto> {
    let _busy = app_state.acquire_busy()?;
    validate_batch_id(&request.batch_id)?;
    let runtime = match state.runtime(&request.batch_id)? {
        Some(runtime) => runtime,
        None => {
            let path = batch_ledger_path(&app, &request.batch_id)?;
            let ledger = load_ledger_with_recovery(&path)?;
            let runtime = Arc::new(BatchRuntime::from_ledger(path, ledger));
            state.insert_runtime(runtime.clone())?;
            runtime
        }
    };
    if runtime.running.load(Ordering::Acquire) {
        return Err(CommandErrorDto::new(
            "batch_already_running",
            "This batch is already running.",
        ));
    }
    runtime.cancel_requested.store(false, Ordering::Release);
    run_runtime_async(runtime, events, Some(request)).await
}

#[tauri::command]
pub(crate) fn read_batch_import(
    app: AppHandle,
    request: BatchIdRequest,
    state: State<'_, BatchState>,
) -> CommandResult<BatchLedgerDto> {
    validate_batch_id(&request.batch_id)?;
    if let Some(runtime) = state.runtime(&request.batch_id)? {
        return runtime.snapshot();
    }
    let path = batch_ledger_path(&app, &request.batch_id)?;
    load_ledger_with_recovery(&path)
}

#[tauri::command]
pub(crate) async fn list_batch_imports(app: AppHandle) -> CommandResult<BatchListDto> {
    let directory = batch_ledger_directory(&app)?;
    tauri::async_runtime::spawn_blocking(move || restorable_batch(&directory))
        .await
        .map_err(|error| CommandErrorDto::new("batch_worker_failed", error.to_string()))?
}

fn restorable_batch(directory: &Path) -> CommandResult<BatchListDto> {
    let mut latest: Option<BatchLedgerDto> = None;
    let entries = fs::read_dir(&directory).map_err(|error| {
        CommandErrorDto::at_path("batch_list_failed", error.to_string(), &directory)
    })?;
    let mut seen = BTreeSet::new();
    for entry in entries {
        let entry = match entry {
            Ok(entry) => entry,
            Err(_) => continue,
        };
        let path = entry.path();
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        let primary_path = if name.ends_with(".json") {
            path
        } else if let Some(primary_name) = name.strip_suffix(".json.bak") {
            path.with_file_name(format!("{primary_name}.json"))
        } else {
            continue;
        };
        if seen.insert(primary_path.clone()) {
            if let Ok(ledger) = load_ledger_with_recovery(&primary_path) {
                if !matches!(
                    ledger.status,
                    BatchStatusDto::Completed | BatchStatusDto::CompletedWithErrors
                ) && latest
                    .as_ref()
                    .is_none_or(|prior| ledger.updated_at_ms > prior.updated_at_ms)
                {
                    latest = Some(ledger);
                }
            }
        }
    }
    Ok(BatchListDto {
        batches: latest.into_iter().collect(),
    })
}

#[tauri::command]
pub(crate) fn cancel_batch_import(
    request: BatchIdRequest,
    state: State<'_, BatchState>,
) -> CommandResult<BatchLedgerDto> {
    validate_batch_id(&request.batch_id)?;
    let runtime = state.runtime(&request.batch_id)?.ok_or_else(|| {
        CommandErrorDto::new(
            "batch_not_active",
            "This batch is not active in the current app session.",
        )
    })?;
    runtime.cancel_requested.store(true, Ordering::Release);
    let mut ledger = runtime.lock_ledger()?;
    ledger.cancel_requested = true;
    if ledger.status == BatchStatusDto::Running {
        ledger.status = BatchStatusDto::Stopping;
    }
    Ok(ledger.clone())
}

async fn run_runtime_async(
    runtime: Arc<BatchRuntime>,
    events: Channel<BatchEvent>,
    resume: Option<ResumeBatchImportRequest>,
) -> CommandResult<BatchLedgerDto> {
    tauri::async_runtime::spawn_blocking(move || run_batch_runtime(runtime, events, resume))
        .await
        .map_err(|error| CommandErrorDto::new("batch_worker_failed", error.to_string()))?
}

fn build_batch_ledger(request: &StartBatchImportRequest) -> CommandResult<BatchLedgerDto> {
    let settings = validated_batch_settings(&request.settings)?;
    if request.demo_paths.is_empty() {
        return Err(CommandErrorDto::new(
            "batch_empty",
            "Select at least one demo for batch import.",
        ));
    }
    let source_roots = request
        .source_roots
        .iter()
        .map(|root| validate_source_root(Path::new(root.trim())))
        .collect::<CommandResult<BTreeSet<_>>>()?;
    let library_root =
        super::canonical_normal_library_root(Path::new(request.library_root.trim()))?;
    let mut canonical_paths = Vec::new();
    let mut seen = BTreeSet::new();
    for value in &request.demo_paths {
        let path = validate_batch_demo_path(&source_roots, Path::new(value.trim()))?;
        let key = normalized_path_key(&path);
        if seen.insert(key) {
            canonical_paths.push(path);
        }
    }
    let selected_paths = canonical_paths
        .iter()
        .map(|path| normalized_path_key(path))
        .collect::<BTreeSet<_>>();
    let mut replace_paths = BTreeSet::new();
    for value in &request.replace_demo_paths {
        let path = validate_batch_demo_path(&source_roots, Path::new(value.trim()))?;
        let key = normalized_path_key(&path);
        if !selected_paths.contains(&key) {
            return Err(CommandErrorDto::at_path(
                "batch_replace_target_not_selected",
                "Only a demo selected for this batch can replace an existing archive.",
                &path,
            ));
        }
        replace_paths.insert(key);
    }
    canonical_paths.sort();
    let mut sources = group_demo_sources(canonical_paths)
        .map_err(|error| CommandErrorDto::from_core("demo_source_group_failed", error))?;
    for source in &mut sources {
        for part in &mut source.parts {
            part.path = validate_batch_demo_path(&source_roots, &part.path)?;
        }
    }
    if sources.is_empty() {
        return Err(CommandErrorDto::new(
            "batch_empty",
            "Select at least one unique demo for batch import.",
        ));
    }
    if sources.len() > MAX_BATCH_ITEMS {
        return Err(CommandErrorDto::new(
            "batch_too_large",
            format!("A batch import can contain at most {MAX_BATCH_ITEMS} demos."),
        ));
    }

    let now = unix_time_ms(SystemTime::now());
    let batch_id = new_batch_id(now);
    // A mixed selection (e.g. a ZIP cache and another drive) has no shared root.
    // Resume always uses the validated absolute paths stored on each item.
    let source_root = if source_roots.len() == 1 {
        source_roots.first().unwrap().as_path()
    } else {
        Path::new("")
    };
    let mut items = Vec::with_capacity(sources.len());
    for (index, source) in sources.into_iter().enumerate() {
        let path = source.primary_path();
        let source_parts = source
            .parts
            .iter()
            .map(|part| {
                let metadata = fs::symlink_metadata(&part.path).map_err(|error| {
                    CommandErrorDto::at_path(
                        "batch_demo_inspect_failed",
                        error.to_string(),
                        &part.path,
                    )
                })?;
                Ok(BatchSourcePartDto {
                    part: part.part,
                    path: part.path.display().to_string(),
                    size_bytes: metadata.len().to_string(),
                    modified_at_ms: metadata.modified().ok().map(unix_time_ms),
                })
            })
            .collect::<CommandResult<Vec<_>>>()?;
        let metadata = source
            .metadata()
            .map_err(|error| CommandErrorDto::from_core("batch_demo_inspect_failed", error))?;
        let relative_path = path
            .strip_prefix(source_root)
            .unwrap_or(&path)
            .to_string_lossy()
            .replace('\\', "/");
        let item_id = format!("{batch_id}-{index:02}");
        items.push(BatchItemDto {
            item_id,
            source_path: path.display().to_string(),
            relative_path,
            file_name: path
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_else(|| "demo.dem".to_string()),
            size_bytes: metadata.size_bytes.to_string(),
            modified_at_ms: metadata.modified.map(unix_time_ms),
            source_parts,
            replace_existing: source
                .parts
                .iter()
                .any(|part| replace_paths.contains(&normalized_path_key(&part.path))),
            status: BatchItemStatusDto::Pending,
            phase: BatchItemPhaseDto::Queued,
            attempts: 0,
            demo_sha256: None,
            map: None,
            server_name: None,
            archive_root: None,
            manifest_path: None,
            rounds_exported: None,
            files_written: None,
            error: None,
        });
    }

    Ok(BatchLedgerDto {
        schema_version: BATCH_SCHEMA_VERSION,
        batch_id,
        revision: 1,
        created_at_ms: now,
        updated_at_ms: now,
        source_root: source_root.display().to_string(),
        library_root: library_root.display().to_string(),
        settings,
        status: BatchStatusDto::Pending,
        cancel_requested: false,
        items,
    })
}

fn validated_batch_settings(
    requested: &BatchConversionSettingsDto,
) -> CommandResult<BatchConversionSettingsDto> {
    validate_batch_settings(requested)?;
    let cosmetics = super::cosmetic_options(
        requested.export_cosmetics,
        requested.export_stickers,
        requested.export_charms,
    );
    let mut settings = requested.clone();
    settings.export_cosmetics = cosmetics.cosmetics;
    settings.export_stickers = cosmetics.stickers;
    settings.export_charms = cosmetics.charms;
    Ok(settings)
}

fn validate_batch_settings(settings: &BatchConversionSettingsDto) -> CommandResult<()> {
    let max_round = settings.max_round_seconds;
    if !max_round.is_finite() || !(30.0..=1800.0).contains(&max_round) {
        return Err(CommandErrorDto::new(
            "invalid_max_round_seconds",
            "Maximum round duration must be between 30 and 1800 seconds.",
        ));
    }
    Ok(())
}

fn run_batch_runtime(
    runtime: Arc<BatchRuntime>,
    events: Channel<BatchEvent>,
    resume: Option<ResumeBatchImportRequest>,
) -> CommandResult<BatchLedgerDto> {
    let _run_guard = RuntimeRunGuard::acquire(runtime.clone())?;
    if let Some(request) = resume {
        // Another window may have progressed this batch since our last snapshot.
        let mut ledger = load_ledger_with_recovery(&runtime.ledger_path)?;
        if let Some(item_id) = request.item_id.as_deref() {
            let retryable = ledger
                .items
                .iter()
                .any(|item| item.item_id == item_id && item.status == BatchItemStatusDto::Failed);
            if !request.retry_failed || !retryable {
                return Err(CommandErrorDto::new(
                    "batch_item_not_retryable",
                    "The selected batch item is not currently failed and retryable.",
                ));
            }
        }
        for item in &mut ledger.items {
            if item.status == BatchItemStatusDto::Running
                || (request.retry_failed
                    && item.status == BatchItemStatusDto::Failed
                    && request
                        .item_id
                        .as_deref()
                        .map_or(true, |item_id| item.item_id == item_id))
            {
                item.status = BatchItemStatusDto::Pending;
                item.phase = BatchItemPhaseDto::Queued;
                item.error = None;
            }
        }
        *runtime.lock_ledger()? = ledger;
    }
    let batch_id = runtime.update(|ledger| {
        ledger.cancel_requested = runtime.cancel_requested.load(Ordering::Acquire);
        ledger.status = if ledger.cancel_requested {
            BatchStatusDto::Stopping
        } else {
            BatchStatusDto::Running
        };
        Ok(ledger.batch_id.clone())
    })?;
    emit_batch(
        &events,
        BatchEvent::Started {
            batch_id: batch_id.clone(),
            ledger: Box::new(runtime.snapshot()?),
        },
    );

    let pending = pending_item_ids(&runtime)?;
    // Each demo already uses the parser's parallel workers. Finish exporting it
    // before parsing the next one so complete parsed demos do not pile up in memory.
    for item_id in pending {
        if runtime.cancel_requested.load(Ordering::Acquire) {
            break;
        }
        process_batch_item(runtime.clone(), &events, &item_id)?;
    }

    finish_batch_runtime(&runtime, &events)
}

fn process_batch_item(
    runtime: Arc<BatchRuntime>,
    events: &Channel<BatchEvent>,
    item_id: &str,
) -> CommandResult<()> {
    let (
        batch_id,
        source_path,
        library_root,
        settings,
        expected_size,
        expected_modified,
        expected_parts,
        replace_existing,
        initial_phase,
    ) = runtime.update(|ledger| {
        let batch_id = ledger.batch_id.clone();
        let library_root = PathBuf::from(&ledger.library_root);
        let settings = ledger.settings.clone();
        let item = ledger
            .items
            .iter_mut()
            .find(|item| item.item_id == item_id)
            .ok_or_else(|| {
                CommandErrorDto::new("batch_item_missing", "The batch item no longer exists.")
            })?;
        if item.status != BatchItemStatusDto::Pending {
            return Err(CommandErrorDto::new(
                "batch_item_not_pending",
                "The batch item is not pending.",
            ));
        }
        let initial_phase = if item
            .source_parts
            .iter()
            .any(|part| is_zstd_demo_path(Path::new(&part.path)))
            || (item.source_parts.is_empty() && is_zstd_demo_path(Path::new(&item.source_path)))
        {
            BatchItemPhaseDto::Decompressing
        } else {
            BatchItemPhaseDto::Parsing
        };
        item.status = BatchItemStatusDto::Running;
        item.phase = initial_phase;
        item.attempts = item.attempts.saturating_add(1);
        item.error = None;
        Ok((
            batch_id,
            PathBuf::from(&item.source_path),
            library_root,
            settings,
            item.size_bytes_u64(),
            item.modified_at_ms,
            item.source_parts.clone(),
            item.replace_existing,
            initial_phase,
        ))
    })?;

    emit_batch(
        events,
        BatchEvent::ItemPhase {
            batch_id: batch_id.clone(),
            item_id: item_id.to_string(),
            phase: initial_phase,
        },
    );

    let report = |result| {
        emit_batch(
            events,
            BatchEvent::ItemTelemetry {
                batch_id: batch_id.clone(),
                item_id: item_id.to_string(),
                result,
            },
        )
    };
    let mut telemetry = BatchTelemetry::new(&report);
    if let Err(error) = validate_source_fingerprint(
        &source_path,
        expected_size,
        expected_modified,
        &expected_parts,
    ) {
        telemetry.finish(&Err(error.clone()));
        return fail_batch_item(&runtime, events, item_id, error);
    }

    let sink_runtime = runtime.clone();
    let sink_events = events.clone();
    let sink_batch_id = batch_id.clone();
    let sink_item_id = item_id.to_string();
    let sink: Arc<dyn Fn(TaskEvent) + Send + Sync> = Arc::new(move |task| {
        if let TaskEvent::Phase { phase } = &task {
            let phase = batch_phase_from_task(*phase);
            // Only ItemCompleted, after the checkpoint is saved, marks an import complete.
            if phase == BatchItemPhaseDto::Complete {
                return;
            }
            let _ = update_item_phase(&sink_runtime, &sink_item_id, phase);
            emit_batch(
                &sink_events,
                BatchEvent::ItemPhase {
                    batch_id: sink_batch_id.clone(),
                    item_id: sink_item_id.clone(),
                    phase,
                },
            );
            return;
        }
        emit_batch(
            &sink_events,
            BatchEvent::ItemTask {
                batch_id: sink_batch_id.clone(),
                item_id: sink_item_id.clone(),
                task,
            },
        );
    });

    let result = super::process_batch_demo(
        BatchProcessRequest {
            batch_id: batch_id.clone(),
            item_id: item_id.to_string(),
            source_path,
            library_root,
            settings,
            replace_existing,
        },
        sink,
        &mut telemetry,
    );
    telemetry.finish(&result);

    match result {
        Ok(result) => {
            runtime.update(|ledger| {
                let item = find_item_mut(ledger, item_id)?;
                item.status = BatchItemStatusDto::Completed;
                item.phase = BatchItemPhaseDto::Complete;
                item.demo_sha256 = Some(result.demo_sha256.clone());
                item.map = Some(result.map.clone());
                item.server_name = result.server_name.clone();
                item.archive_root = Some(result.archive_root.display().to_string());
                item.manifest_path = Some(result.manifest_path.display().to_string());
                item.rounds_exported = Some(result.rounds_exported);
                item.files_written = Some(result.files_written);
                item.error = None;
                Ok(())
            })?;
            emit_batch(
                events,
                BatchEvent::ItemCompleted {
                    batch_id,
                    item_id: item_id.to_string(),
                    archive_root: result.archive_root.display().to_string(),
                    manifest_path: result.manifest_path.display().to_string(),
                    demo_source: result.demo_source,
                    rounds_exported: result.rounds_exported,
                },
            );
            Ok(())
        }
        Err(error) => fail_batch_item(&runtime, events, item_id, error),
    }
}

fn fail_batch_item(
    runtime: &Arc<BatchRuntime>,
    events: &Channel<BatchEvent>,
    item_id: &str,
    error: CommandErrorDto,
) -> CommandResult<()> {
    let public_error = BatchErrorDto::from(error);
    let batch_id = runtime.update(|ledger| {
        let batch_id = ledger.batch_id.clone();
        let item = find_item_mut(ledger, item_id)?;
        item.status = BatchItemStatusDto::Failed;
        item.phase = BatchItemPhaseDto::Failed;
        item.error = Some(public_error.clone());
        Ok(batch_id)
    })?;
    emit_batch(
        events,
        BatchEvent::ItemFailed {
            batch_id,
            item_id: item_id.to_string(),
            error: public_error,
        },
    );
    Ok(())
}

fn finish_batch_runtime(
    runtime: &Arc<BatchRuntime>,
    events: &Channel<BatchEvent>,
) -> CommandResult<BatchLedgerDto> {
    let cancelled = runtime.cancel_requested.load(Ordering::Acquire);
    let (batch_id, completed, failed, pending, status) = runtime.update(|ledger| {
        // No worker exists once this function runs. A row left as Running therefore represents
        // an interrupted item, never a completed one; put it back in the resumable queue.
        for item in &mut ledger.items {
            if item.status == BatchItemStatusDto::Running {
                item.status = BatchItemStatusDto::Pending;
                item.phase = BatchItemPhaseDto::Queued;
            }
        }
        let completed = ledger
            .items
            .iter()
            .filter(|item| item.status == BatchItemStatusDto::Completed)
            .count();
        let failed = ledger
            .items
            .iter()
            .filter(|item| item.status == BatchItemStatusDto::Failed)
            .count();
        let pending = ledger
            .items
            .iter()
            .filter(|item| item.status == BatchItemStatusDto::Pending)
            .count();
        let status = if pending > 0 {
            BatchStatusDto::Paused
        } else if failed > 0 {
            BatchStatusDto::CompletedWithErrors
        } else {
            BatchStatusDto::Completed
        };
        ledger.status = status.clone();
        ledger.cancel_requested = cancelled && pending > 0;
        Ok((ledger.batch_id.clone(), completed, failed, pending, status))
    })?;
    if status == BatchStatusDto::Paused {
        emit_batch(
            events,
            BatchEvent::Paused {
                batch_id,
                completed,
                failed,
                pending,
            },
        );
    } else {
        emit_batch(
            events,
            BatchEvent::Finished {
                batch_id,
                completed,
                failed,
            },
        );
    }
    runtime.snapshot()
}

fn pending_item_ids(runtime: &Arc<BatchRuntime>) -> CommandResult<Vec<String>> {
    Ok(runtime
        .lock_ledger()?
        .items
        .iter()
        .filter(|item| item.status == BatchItemStatusDto::Pending)
        .map(|item| item.item_id.clone())
        .collect())
}

fn find_item_mut<'a>(
    ledger: &'a mut BatchLedgerDto,
    item_id: &str,
) -> CommandResult<&'a mut BatchItemDto> {
    ledger
        .items
        .iter_mut()
        .find(|item| item.item_id == item_id)
        .ok_or_else(|| {
            CommandErrorDto::new("batch_item_missing", "The batch item no longer exists.")
        })
}

fn update_item_phase(
    runtime: &Arc<BatchRuntime>,
    item_id: &str,
    phase: BatchItemPhaseDto,
) -> CommandResult<()> {
    // Resume restarts any running item. Only item boundaries need a durable checkpoint.
    let mut ledger = runtime.lock_ledger()?;
    let item = find_item_mut(&mut ledger, item_id)?;
    if item.status == BatchItemStatusDto::Running {
        item.phase = phase;
    }
    Ok(())
}

fn batch_phase_from_task(phase: TaskPhase) -> BatchItemPhaseDto {
    match phase {
        TaskPhase::Decompressing => BatchItemPhaseDto::Decompressing,
        TaskPhase::Parsing => BatchItemPhaseDto::Parsing,
        TaskPhase::Analyzing => BatchItemPhaseDto::Analyzing,
        TaskPhase::Exporting => BatchItemPhaseDto::Converting,
        TaskPhase::Voice => BatchItemPhaseDto::Voice,
        TaskPhase::Validating => BatchItemPhaseDto::Validating,
        TaskPhase::Complete => BatchItemPhaseDto::Complete,
    }
}

fn validate_source_fingerprint(
    path: &Path,
    expected_size: u64,
    expected_modified_at_ms: Option<u64>,
    expected_parts: &[BatchSourcePartDto],
) -> CommandResult<()> {
    let source = resolve_demo_source(path)
        .map_err(|error| CommandErrorDto::from_core("batch_source_missing", error))?;
    for part in &source.parts {
        let metadata = fs::symlink_metadata(&part.path).map_err(|error| {
            CommandErrorDto::at_path("batch_source_missing", error.to_string(), &part.path)
        })?;
        if !metadata.is_file() || super::catalog::is_symlink_or_reparse(&metadata) {
            return Err(CommandErrorDto::at_path(
                "batch_source_invalid",
                "The queued demo is no longer a normal file.",
                &part.path,
            ));
        }
    }
    if source.parts.len() != expected_parts.len() {
        return Err(CommandErrorDto::at_path(
            "batch_source_changed",
            "The demo segment set changed after it was added to the batch. Rescan the folder before retrying it.",
            path,
        ));
    }
    for (part, expected) in source.parts.iter().zip(expected_parts) {
        let metadata = fs::symlink_metadata(&part.path).map_err(|error| {
            CommandErrorDto::at_path("batch_source_missing", error.to_string(), &part.path)
        })?;
        let actual_modified = metadata.modified().ok().map(unix_time_ms);
        if part.part != expected.part
            || normalized_path_key(&part.path) != normalized_path_key(Path::new(&expected.path))
            || metadata.len().to_string() != expected.size_bytes
            || (expected.modified_at_ms.is_some() && actual_modified != expected.modified_at_ms)
        {
            return Err(CommandErrorDto::at_path(
                "batch_source_changed",
                "A demo segment changed after it was added to the batch. Rescan the folder before retrying it.",
                &part.path,
            ));
        }
    }
    let metadata = source
        .metadata()
        .map_err(|error| CommandErrorDto::from_core("batch_source_missing", error))?;
    let actual_modified = metadata.modified.map(unix_time_ms);
    if metadata.size_bytes != expected_size
        || (expected_modified_at_ms.is_some() && actual_modified != expected_modified_at_ms)
    {
        return Err(CommandErrorDto::at_path(
            "batch_source_changed",
            "The demo changed after it was added to the batch. Rescan the folder before retrying it.",
            path,
        ));
    }
    Ok(())
}

fn emit_batch(channel: &Channel<BatchEvent>, event: BatchEvent) {
    let _ = channel.send(event);
}

fn validate_source_root(path: &Path) -> CommandResult<PathBuf> {
    if path.as_os_str().is_empty() {
        return Err(CommandErrorDto::new(
            "demo_source_root_invalid",
            "Choose a folder containing CS2 demos.",
        ));
    }
    let metadata = fs::symlink_metadata(path).map_err(|error| {
        CommandErrorDto::at_path("demo_source_root_invalid", error.to_string(), path)
    })?;
    if !metadata.is_dir() || super::catalog::is_symlink_or_reparse(&metadata) {
        return Err(CommandErrorDto::at_path(
            "demo_source_root_invalid",
            "Choose a normal folder containing CS2 demos, not a link or junction.",
            path,
        ));
    }
    super::canonicalize_public_path(path).map_err(|error| {
        CommandErrorDto::at_path("demo_source_root_invalid", error.to_string(), path)
    })
}

fn validate_batch_demo_path(
    source_roots: &BTreeSet<PathBuf>,
    path: &Path,
) -> CommandResult<PathBuf> {
    if !is_supported_demo_path(path) {
        return Err(CommandErrorDto::at_path(
            "batch_demo_invalid",
            "Batch import only accepts .dem and .dem.zst files.",
            path,
        ));
    }
    let metadata = fs::symlink_metadata(path)
        .map_err(|error| CommandErrorDto::at_path("batch_demo_invalid", error.to_string(), path))?;
    if !metadata.is_file() || super::catalog::is_symlink_or_reparse(&metadata) {
        return Err(CommandErrorDto::at_path(
            "batch_demo_invalid",
            "Batch import only accepts normal .dem or .dem.zst files, not links or junctions.",
            path,
        ));
    }
    let canonical = super::canonicalize_public_path(path)
        .map_err(|error| CommandErrorDto::at_path("batch_demo_invalid", error.to_string(), path))?;
    if !canonical
        .parent()
        .is_some_and(|parent| source_roots.contains(parent))
    {
        return Err(CommandErrorDto::at_path(
            "batch_demo_outside_root",
            "The selected demo resolves outside the scanned folder.",
            path,
        ));
    }
    Ok(canonical)
}

fn normalized_path_key(path: &Path) -> String {
    path.to_string_lossy()
        .replace('\\', "/")
        .to_ascii_lowercase()
}

fn new_batch_id(now_ms: u64) -> String {
    let nonce = NEXT_BATCH_NONCE.fetch_add(1, Ordering::Relaxed);
    format!("batch-{now_ms:x}-{nonce:x}")
}

fn validate_batch_id(batch_id: &str) -> CommandResult<()> {
    if batch_id.is_empty()
        || batch_id.len() > 80
        || !batch_id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
    {
        return Err(CommandErrorDto::new(
            "invalid_batch_id",
            "The batch identifier is invalid.",
        ));
    }
    Ok(())
}

fn batch_ledger_directory(app: &AppHandle) -> CommandResult<PathBuf> {
    let directory = app
        .path()
        .app_local_data_dir()
        .map_err(|error| CommandErrorDto::new("batch_storage_unavailable", error.to_string()))?
        .join("batches");
    fs::create_dir_all(&directory).map_err(|error| {
        CommandErrorDto::at_path("batch_storage_unavailable", error.to_string(), &directory)
    })?;
    let metadata = fs::symlink_metadata(&directory).map_err(|error| {
        CommandErrorDto::at_path("batch_storage_unavailable", error.to_string(), &directory)
    })?;
    if !metadata.is_dir() || super::catalog::is_symlink_or_reparse(&metadata) {
        return Err(CommandErrorDto::at_path(
            "batch_storage_invalid",
            "Batch storage must be a normal local folder.",
            &directory,
        ));
    }
    Ok(directory)
}

fn batch_ledger_path(app: &AppHandle, batch_id: &str) -> CommandResult<PathBuf> {
    validate_batch_id(batch_id)?;
    Ok(batch_ledger_directory(app)?.join(format!("{batch_id}.json")))
}

fn backup_ledger_path(path: &Path) -> PathBuf {
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "batch.json".to_string());
    path.with_file_name(format!("{name}.bak"))
}

fn persist_ledger_atomic(path: &Path, ledger: &BatchLedgerDto) -> CommandResult<()> {
    if ledger.schema_version != BATCH_SCHEMA_VERSION {
        return Err(CommandErrorDto::new(
            "batch_schema_unsupported",
            "Refusing to write an unsupported batch state schema.",
        ));
    }
    let parent = path.parent().ok_or_else(|| {
        CommandErrorDto::at_path(
            "batch_persist_failed",
            "Batch state has no parent folder.",
            path,
        )
    })?;
    fs::create_dir_all(parent).map_err(|error| {
        CommandErrorDto::at_path("batch_persist_failed", error.to_string(), parent)
    })?;
    let bytes = serde_json::to_vec(ledger)
        .map_err(|error| CommandErrorDto::new("batch_serialize_failed", error.to_string()))?;
    crate::atomic_file::write(path, &bytes).map_err(|error| {
        CommandErrorDto::at_path("batch_persist_failed", error.to_string(), path)
    })?;
    // Remove a recovery copy only after the primary is safely published.
    let _ = fs::remove_file(backup_ledger_path(path));
    Ok(())
}

fn load_ledger_with_recovery(path: &Path) -> CommandResult<BatchLedgerDto> {
    let backup_path = backup_ledger_path(path);
    let primary = load_ledger_file(path);
    let backup = load_ledger_file(&backup_path);
    match (primary, backup) {
        (Ok(primary), Ok(backup)) => {
            if backup.revision > primary.revision {
                Ok(backup)
            } else {
                Ok(primary)
            }
        }
        (Ok(primary), Err(_)) => Ok(primary),
        (Err(_), Ok(backup)) => Ok(backup),
        (Err(primary_error), Err(backup_error)) => {
            if path.exists() {
                Err(primary_error)
            } else if backup_path.exists() {
                Err(backup_error)
            } else {
                Err(CommandErrorDto::at_path(
                    "batch_not_found",
                    "No readable batch state was found.",
                    path,
                ))
            }
        }
    }
}

fn load_ledger_file(path: &Path) -> CommandResult<BatchLedgerDto> {
    const MAX_LEDGER_BYTES: u64 = 16 * 1024 * 1024;
    let metadata = fs::symlink_metadata(path)
        .map_err(|error| CommandErrorDto::at_path("batch_read_failed", error.to_string(), path))?;
    if !metadata.is_file()
        || super::catalog::is_symlink_or_reparse(&metadata)
        || metadata.len() > MAX_LEDGER_BYTES
    {
        return Err(CommandErrorDto::at_path(
            "batch_read_failed",
            "Batch state is not a normal JSON file of a supported size.",
            path,
        ));
    }
    let bytes = fs::read(path)
        .map_err(|error| CommandErrorDto::at_path("batch_read_failed", error.to_string(), path))?;
    let ledger: BatchLedgerDto = serde_json::from_slice(&bytes)
        .map_err(|error| CommandErrorDto::at_path("batch_read_failed", error.to_string(), path))?;
    if ledger.schema_version != BATCH_SCHEMA_VERSION {
        return Err(CommandErrorDto::at_path(
            "batch_schema_unsupported",
            format!(
                "Batch schema {} is not supported by this app.",
                ledger.schema_version
            ),
            path,
        ));
    }
    validate_batch_id(&ledger.batch_id)?;
    Ok(ledger)
}

fn unix_time_ms(time: SystemTime) -> u64 {
    time.duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
        .try_into()
        .unwrap_or(u64::MAX)
}

fn duration_ms(duration: Duration) -> u64 {
    duration.as_millis().try_into().unwrap_or(u64::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    #[test]
    fn telemetry_reports_analysis_failure_without_inventing_conversion() {
        let reports = RefCell::new(Vec::new());
        let report = |event| reports.borrow_mut().push(event);
        let mut telemetry = BatchTelemetry::new(&report);
        let result = super::super::process_batch_demo(
            BatchProcessRequest {
                batch_id: "test".into(),
                item_id: "one".into(),
                source_path: PathBuf::from("missing-telemetry-test.dem"),
                library_root: PathBuf::from("unused"),
                settings: BatchConversionSettingsDto::default(),
                replace_existing: false,
            },
            Arc::new(|_| {}),
            &mut telemetry,
        );
        assert_eq!(result.as_ref().unwrap_err().code, "invalid_demo_path");
        telemetry.finish(&result);
        let reports = reports.borrow();
        assert_eq!(reports.len(), 1);
        assert_eq!(reports[0].kind, "analysis");
        assert_eq!(reports[0].outcome, "failure");
        assert_eq!(reports[0].error_code, "input_unavailable");
    }

    #[test]
    fn telemetry_keeps_analysis_success_when_conversion_fails_and_resets_retry_clock() {
        let reports = RefCell::new(Vec::new());
        let report = |event| reports.borrow_mut().push(event);
        let mut telemetry = BatchTelemetry::new(&report);
        telemetry.started = Instant::now() - Duration::from_secs(90);
        telemetry.analysis_completed(None, 24);
        // Conversion has its own clock, independent of the 90-second analysis.
        telemetry.started = Instant::now() - Duration::from_secs(35);
        telemetry.finish(&Err(CommandErrorDto::from_core(
            "voice_export_failed",
            cs2_demotracer::Error::Io {
                path: "private.wav".into(),
                source: std::io::ErrorKind::PermissionDenied.into(),
            },
        )));
        let mut retry = BatchTelemetry::new(&report);
        retry.analysis_completed(None, 24);
        retry.finish(&Err(CommandErrorDto::new(
            "no_recommended_rounds",
            "private detail",
        )));
        let reports = reports.borrow();
        assert_eq!(reports.len(), 4);
        assert_eq!(
            (reports[0].kind, reports[0].outcome, reports[0].rounds),
            ("analysis", "success", Some(24))
        );
        assert!((90_000..100_000).contains(&reports[0].duration_ms));
        assert_eq!(
            (reports[1].kind, reports[1].outcome, reports[1].error_code),
            ("conversion", "failure", "output_failed")
        );
        assert!((35_000..45_000).contains(&reports[1].duration_ms));
        assert_eq!(reports[2].kind, "analysis");
        assert!(reports[2].duration_ms < 10_000);
        assert_eq!(
            (reports[3].kind, reports[3].error_code),
            ("conversion", "validation_failed")
        );
        assert!(!serde_json::to_string(&*reports)
            .unwrap()
            .contains("private"));
    }

    #[test]
    fn telemetry_counts_full_analysis_and_selected_export_rounds_separately() {
        let reports = RefCell::new(Vec::new());
        let report = |event| reports.borrow_mut().push(event);
        let mut telemetry = BatchTelemetry::new(&report);
        telemetry.analysis_completed(None, 30);
        telemetry.finish(&Ok(BatchProcessResult {
            archive_root: PathBuf::from("private"),
            manifest_path: PathBuf::from("private/manifest.json"),
            demo_sha256: "private".into(),
            map: "private".into(),
            server_name: None,
            demo_source: None,
            rounds_exported: 3,
            files_written: 30,
        }));
        let reports = reports.borrow();
        assert_eq!(reports.len(), 2);
        assert_eq!((reports[0].kind, reports[0].rounds), ("analysis", Some(30)));
        assert_eq!(
            (reports[1].kind, reports[1].rounds),
            ("conversion", Some(3))
        );
        assert!(reports
            .iter()
            .all(|event| event.outcome == "success" && event.error_code == "-"));
    }

    fn test_directory(label: &str) -> PathBuf {
        let nonce = NEXT_LEDGER_NONCE.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "cs2-demotracer-batch-{label}-{}-{nonce}",
            std::process::id()
        ));
        fs::create_dir(&path).unwrap();
        path
    }

    fn sample_ledger() -> BatchLedgerDto {
        let now = unix_time_ms(SystemTime::now());
        BatchLedgerDto {
            schema_version: BATCH_SCHEMA_VERSION,
            batch_id: "batch-test-1".to_string(),
            revision: 1,
            created_at_ms: now,
            updated_at_ms: now,
            source_root: "C:/demos".to_string(),
            library_root: "C:/library".to_string(),
            settings: BatchConversionSettingsDto::default(),
            status: BatchStatusDto::Pending,
            cancel_requested: false,
            items: vec![
                BatchItemDto {
                    item_id: "one".to_string(),
                    source_path: "C:/demos/one.dem".to_string(),
                    relative_path: "one.dem".to_string(),
                    file_name: "one.dem".to_string(),
                    size_bytes: (512_u64 * 1024 * 1024).to_string(),
                    modified_at_ms: Some(now),
                    source_parts: Vec::new(),
                    replace_existing: false,
                    status: BatchItemStatusDto::Completed,
                    phase: BatchItemPhaseDto::Complete,
                    attempts: 1,
                    demo_sha256: Some("abc".to_string()),
                    map: Some("de_mirage".to_string()),
                    server_name: None,
                    archive_root: Some("C:/library/mirage/one".to_string()),
                    manifest_path: Some("C:/library/mirage/one/manifest.json".to_string()),
                    rounds_exported: Some(12),
                    files_written: Some(120),
                    error: None,
                },
                BatchItemDto {
                    item_id: "two".to_string(),
                    source_path: "C:/demos/two.dem.zst".to_string(),
                    relative_path: "two.dem.zst".to_string(),
                    file_name: "two.dem.zst".to_string(),
                    size_bytes: (256_u64 * 1024 * 1024).to_string(),
                    modified_at_ms: Some(now),
                    source_parts: Vec::new(),
                    replace_existing: false,
                    status: BatchItemStatusDto::Pending,
                    phase: BatchItemPhaseDto::Queued,
                    attempts: 0,
                    demo_sha256: None,
                    map: None,
                    server_name: None,
                    archive_root: None,
                    manifest_path: None,
                    rounds_exported: None,
                    files_written: None,
                    error: None,
                },
            ],
        }
    }

    #[test]
    fn old_parse_estimates_do_not_affect_ledger_reload_or_pending_work() {
        let root = test_directory("retired-parse-estimates");
        let path = root.join("batch-test-1.json");
        let expected = serde_json::to_value(sample_ledger()).unwrap();
        let mut old = expected.clone();
        old["calibration"] = serde_json::json!({
            "samples": 1, "secondsPerGib": 100.0,
            "firstItemId": "one", "firstParseMs": 50_000
        });
        old["items"][0]["parseMs"] = 50_000.into();
        old["items"][0]["predictedParseMs"] = 50_000.into();
        old["items"][1]["parseMs"] = serde_json::Value::Null;
        old["items"][1]["predictedParseMs"] = 100_000.into();
        let bytes = serde_json::to_vec(&old).unwrap();
        fs::write(&path, &bytes).unwrap();

        let ledger = load_ledger_with_recovery(&path).unwrap();
        assert_eq!(serde_json::to_value(&ledger).unwrap(), expected);
        assert_eq!(fs::read(&path).unwrap(), bytes);
        persist_ledger_atomic(&path, &ledger).unwrap();
        let reloaded = load_ledger_with_recovery(&path).unwrap();
        assert_eq!(serde_json::to_value(&reloaded).unwrap(), expected);
        let runtime = Arc::new(BatchRuntime::from_ledger(path, reloaded));
        assert_eq!(pending_item_ids(&runtime).unwrap(), vec!["two"]);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn ledger_reader_uses_backup_without_mutating_files() {
        let root = test_directory("ledger");
        let path = root.join("batch-test-1.json");
        let mut ledger = sample_ledger();
        persist_ledger_atomic(&path, &ledger).unwrap();
        let backup = backup_ledger_path(&path);
        fs::copy(&path, &backup).unwrap();
        ledger.revision = 2;
        fs::write(&path, b"not json").unwrap();

        let recovered = load_ledger_with_recovery(&path).unwrap();
        assert_eq!(recovered.revision, 1);
        assert_eq!(recovered.batch_id, "batch-test-1");
        assert_eq!(fs::read(&path).unwrap(), b"not json");
        assert!(backup.is_file());

        persist_ledger_atomic(&path, &ledger).unwrap();
        assert_eq!(load_ledger_with_recovery(&path).unwrap().revision, 2);
        assert!(!backup.exists());

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn failed_ledger_promotion_preserves_recovery_copy_and_removes_temporary_file() {
        let root = test_directory("ledger-promotion-failed");
        let path = root.join("batch-test-1.json");
        let backup = backup_ledger_path(&path);
        let ledger = sample_ledger();
        fs::create_dir(&path).unwrap();
        fs::write(&backup, serde_json::to_vec(&ledger).unwrap()).unwrap();

        assert_eq!(
            persist_ledger_atomic(&path, &ledger).unwrap_err().code,
            "batch_persist_failed"
        );
        assert!(path.is_dir());
        assert_eq!(
            load_ledger_with_recovery(&path).unwrap().revision,
            ledger.revision
        );
        assert_eq!(fs::read_dir(&root).unwrap().count(), 2);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn batch_cancel_before_worker_dispatch_keeps_pending_items_unstarted() {
        let root = test_directory("cancel-before-dispatch");
        let path = root.join("batch-test-1.json");
        let runtime = Arc::new(BatchRuntime::from_ledger(path.clone(), sample_ledger()));
        runtime.cancel_requested.store(true, Ordering::Release);

        let result = run_batch_runtime(runtime, Channel::new(|_| Ok(())), None).unwrap();
        assert_eq!(result.status, BatchStatusDto::Paused);
        assert!(result.cancel_requested);
        assert_eq!(result.items[1].status, BatchItemStatusDto::Pending);
        assert_eq!(result.items[1].attempts, 0);
        assert_eq!(
            load_ledger_with_recovery(&path).unwrap().status,
            BatchStatusDto::Paused
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn batch_resume_cannot_write_until_locked_and_reloads_latest_progress() {
        let root = test_directory("resume-lock");
        let path = root.join("batch-test-1.json");
        let stale = sample_ledger();
        let runtime = Arc::new(BatchRuntime::from_ledger(path.clone(), stale.clone()));
        let mut latest = stale;
        latest.revision += 5;
        latest.status = BatchStatusDto::Completed;
        latest.items[1].status = BatchItemStatusDto::Completed;
        latest.items[1].phase = BatchItemPhaseDto::Complete;
        latest.items[1].attempts = 1;
        persist_ledger_atomic(&path, &latest).unwrap();
        let before = fs::read(&path).unwrap();
        let resume = || {
            Some(ResumeBatchImportRequest {
                batch_id: latest.batch_id.clone(),
                retry_failed: false,
                item_id: None,
            })
        };
        let lock = acquire_batch_process_lock(&path).unwrap();
        let error =
            run_batch_runtime(runtime.clone(), Channel::new(|_| Ok(())), resume()).unwrap_err();
        assert_eq!(error.code, "batch_locked");
        assert_eq!(fs::read(&path).unwrap(), before);
        assert!(!runtime.running.load(Ordering::Acquire));
        drop(lock);

        let result = run_batch_runtime(runtime, Channel::new(|_| Ok(())), resume()).unwrap();
        assert_eq!(result.status, BatchStatusDto::Completed);
        assert_eq!(result.items[1].attempts, 1);
        assert!(result.revision > latest.revision);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn legacy_batch_schema_reports_the_real_upgrade_error() {
        let root = test_directory("legacy-ledger-schema");
        let path = root.join("batch-test-1.json");
        let mut ledger = sample_ledger();
        ledger.schema_version = 1;
        fs::write(&path, serde_json::to_vec(&ledger).unwrap()).unwrap();

        let error = load_ledger_with_recovery(&path).unwrap_err();
        assert_eq!(error.code, "batch_schema_unsupported");

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn batch_ids_cannot_escape_storage() {
        assert!(validate_batch_id("batch-123_ab").is_ok());
        assert!(validate_batch_id("../batch").is_err());
        assert!(validate_batch_id("batch.json").is_err());
    }

    #[test]
    fn batch_ledger_round_trips_cosmetic_settings() {
        let mut ledger = sample_ledger();
        ledger.settings.export_cosmetics = true;
        ledger.settings.export_stickers = true;
        ledger.settings.export_charms = false;
        ledger.items[0].replace_existing = true;

        let json = serde_json::to_string(&ledger).unwrap();
        let restored: BatchLedgerDto = serde_json::from_str(&json).unwrap();
        assert!(restored.settings.export_cosmetics);
        assert!(restored.settings.export_stickers);
        assert!(!restored.settings.export_charms);
        assert!(restored.items[0].replace_existing);
        assert!(!restored.items[1].replace_existing);
    }

    #[test]
    fn legacy_batch_items_never_replace_existing_archives() {
        let mut value = serde_json::to_value(sample_ledger()).unwrap();
        for item in value["items"].as_array_mut().unwrap() {
            item.as_object_mut().unwrap().remove("replaceExisting");
        }

        let restored: BatchLedgerDto = serde_json::from_value(value).unwrap();
        assert!(restored.items.iter().all(|item| !item.replace_existing));
    }

    #[test]
    fn mixed_sources_stay_within_selected_folders_and_resume_after_reload() {
        let root = test_directory("mixed-folders");
        let archive = root.join("archive");
        let library = root.join("library");
        fs::create_dir(&archive).unwrap();
        fs::create_dir(&library).unwrap();
        let mut request = StartBatchImportRequest {
            source_roots: vec![root.display().to_string()],
            library_root: library.display().to_string(),
            demo_paths: vec![],
            replace_demo_paths: vec![],
            settings: BatchConversionSettingsDto::default(),
        };
        for i in 0..32 {
            let file = if i % 2 == 0 { &root } else { &archive }.join(format!("game{i}.dem"));
            fs::write(&file, b"demo").unwrap();
            request.demo_paths.push(file.display().to_string());
        }
        assert_eq!(
            build_batch_ledger(&request).unwrap_err().code,
            "batch_demo_outside_root"
        );
        request.source_roots.push(archive.display().to_string());
        let ledger = build_batch_ledger(&request).unwrap();
        let path = root.join("batch-mixed.json");
        persist_ledger_atomic(&path, &ledger).unwrap();
        let mut completed = sample_ledger();
        completed.status = BatchStatusDto::Completed;
        persist_ledger_atomic(&root.join("done.json"), &completed).unwrap();
        let restored = restorable_batch(&root).unwrap().batches;
        assert_eq!(restored.len(), 1);
        assert_eq!(restored[0].items.len(), 32);
        assert!(restored[0]
            .items
            .iter()
            .all(|item| Path::new(&item.source_path).is_file()));
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn batch_replacement_is_limited_to_explicitly_confirmed_demos() {
        let root = test_directory("replace-selected");
        let library = root.join("library");
        fs::create_dir(&library).unwrap();
        let first = root.join("match-m1.dem");
        let second = root.join("match-m2.dem");
        fs::write(&first, b"first").unwrap();
        fs::write(&second, b"second").unwrap();
        let request = StartBatchImportRequest {
            source_roots: vec![root.display().to_string()],
            library_root: library.display().to_string(),
            demo_paths: vec![first.display().to_string(), second.display().to_string()],
            replace_demo_paths: vec![second.display().to_string()],
            settings: BatchConversionSettingsDto::default(),
        };

        let ledger = build_batch_ledger(&request).unwrap();
        let first = crate::canonicalize_public_path(&first)
            .unwrap()
            .display()
            .to_string();
        let second = crate::canonicalize_public_path(&second)
            .unwrap()
            .display()
            .to_string();
        assert_eq!(ledger.items.len(), 2);
        assert!(
            !ledger
                .items
                .iter()
                .find(|item| item.source_path == first)
                .unwrap()
                .replace_existing
        );
        assert!(
            ledger
                .items
                .iter()
                .find(|item| item.source_path == second)
                .unwrap()
                .replace_existing
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn batch_replacement_rejects_an_unselected_demo() {
        let root = test_directory("replace-unselected");
        let library = root.join("library");
        fs::create_dir(&library).unwrap();
        let selected = root.join("selected.dem");
        let unselected = root.join("unselected.dem");
        fs::write(&selected, b"selected").unwrap();
        fs::write(&unselected, b"unselected").unwrap();
        let request = StartBatchImportRequest {
            source_roots: vec![root.display().to_string()],
            library_root: library.display().to_string(),
            demo_paths: vec![selected.display().to_string()],
            replace_demo_paths: vec![unselected.display().to_string()],
            settings: BatchConversionSettingsDto::default(),
        };

        assert_eq!(
            build_batch_ledger(&request).unwrap_err().code,
            "batch_replace_target_not_selected"
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn batch_settings_normalize_cosmetic_flags() {
        let mut requested = BatchConversionSettingsDto {
            export_cosmetics: false,
            export_stickers: true,
            export_charms: true,
            ..BatchConversionSettingsDto::default()
        };
        let normalized = validated_batch_settings(&requested).unwrap();
        assert!(!normalized.export_cosmetics);
        assert!(!normalized.export_stickers);
        assert!(!normalized.export_charms);

        requested.export_cosmetics = true;
        let normalized = validated_batch_settings(&requested).unwrap();
        assert!(normalized.export_cosmetics);
        assert!(normalized.export_stickers);
        assert!(normalized.export_charms);
    }
}
