/*---------------------------------------------------------------------------------------------
 * Copyright (c) 2026 unicbm. All rights reserved.
 * Licensed under the GNU Affero General Public License v3.0 only.
 * See LICENSE in the project root for license information.
 *--------------------------------------------------------------------------------------------*/

use crate::http_client;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::VecDeque;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Manager, State};
use uuid::Uuid;

const AGGREGATE_ENDPOINT: &str = "https://telemetry.detr.site/v1/aggregate";
const PRESENCE_ENDPOINT: &str = "https://telemetry.detr.site/v1/presence";
const TELEMETRY_SEED_FILE: &str = "telemetry-seed-v1";
const MAX_RESPONSE_BYTES: usize = 4 * 1024;
const TIMEOUT_MS: i32 = 5_000;
// One analysis and one conversion per demo in a full batch. Never spool to disk.
const MAX_PENDING_RESULTS: usize = 2 * crate::batch::MAX_BATCH_ITEMS;

#[derive(Default)]
pub(crate) struct TelemetryState(Mutex<Outbox>);

#[derive(Default)]
struct Outbox {
    aggregate_enabled: bool,
    presence_dir: Option<PathBuf>,
    results: VecDeque<Vec<u8>>,
    pending_ping: Option<String>,
    sending: bool,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct TelemetryEventRequest {
    playback_version: Option<String>,
    kind: String,
    outcome: String,
    demo_source: Option<String>,
    error_code: Option<String>,
    rounds_bucket: Option<String>,
    duration_bucket: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct AggregateTelemetryPayload<'a> {
    schema_version: u8,
    app_version: &'static str,
    playback_version: &'a str,
    kind: &'a str,
    outcome: &'a str,
    demo_source: &'a str,
    error_code: &'static str,
    rounds_bucket: &'a str,
    duration_bucket: &'a str,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct PresenceTelemetryPayload {
    schema_version: u8,
    daily_id: String,
    app_version: &'static str,
    playback_version: String,
}

#[tauri::command]
pub(crate) fn configure_telemetry(
    app: AppHandle,
    aggregate_enabled: bool,
    presence_enabled: bool,
    state: State<'_, TelemetryState>,
) -> bool {
    let dir = app.path().app_local_data_dir().ok();
    state
        .0
        .lock()
        .expect("telemetry outbox poisoned")
        .configure(aggregate_enabled, presence_enabled, dir)
}

#[tauri::command]
pub(crate) fn submit_telemetry(
    app: AppHandle,
    state: State<'_, TelemetryState>,
    event: TelemetryEventRequest,
) -> Result<(), String> {
    let start_sender = state
        .0
        .lock()
        .expect("telemetry outbox poisoned")
        .enqueue(event)?;
    if start_sender {
        tauri::async_runtime::spawn_blocking(move || {
            let state = app.state::<TelemetryState>();
            loop {
                let request = state
                    .0
                    .lock()
                    .expect("telemetry outbox poisoned")
                    .next_request();
                let Some((endpoint, body)) = request else {
                    break;
                };
                let _ =
                    http_client::post_json_https(endpoint, &body, MAX_RESPONSE_BYTES, TIMEOUT_MS);
            }
        });
    }
    Ok(())
}

impl Outbox {
    fn configure(
        &mut self,
        aggregate_enabled: bool,
        presence_enabled: bool,
        dir: Option<PathBuf>,
    ) -> bool {
        self.aggregate_enabled = aggregate_enabled;
        if !aggregate_enabled {
            self.results.clear();
        }
        let previously_enabled = self.presence_dir.is_some();
        if presence_enabled {
            self.presence_dir = dir;
        } else {
            self.pending_ping = None;
            if let Some(dir) = self.presence_dir.take().or(dir) {
                if let Err(error) = fs::remove_file(dir.join(TELEMETRY_SEED_FILE)) {
                    if error.kind() != std::io::ErrorKind::NotFound {
                        log::warn!("Could not remove local telemetry seed: {:?}", error.kind());
                    }
                }
            }
        }
        self.presence_dir.is_some() && !previously_enabled
    }

    // Only the idle-to-busy transition starts a blocking task.
    fn enqueue(&mut self, event: TelemetryEventRequest) -> Result<bool, String> {
        if event.kind == "session" {
            if self.presence_dir.is_none() {
                return Ok(false);
            }
            if event.outcome != "ping" {
                return Err("session telemetry must be a ping".to_string());
            }
            self.pending_ping = Some(bounded_version(event.playback_version.as_deref()).to_owned());
        } else {
            if !self.aggregate_enabled || self.results.len() >= MAX_PENDING_RESULTS {
                return Ok(false);
            }
            let payload = build_aggregate_payload(&event)?;
            self.results
                .push_back(serde_json::to_vec(&payload).expect("serialize aggregate"));
        }
        let start_sender = !self.sending;
        self.sending = true;
        Ok(start_sender)
    }

    fn next_request(&mut self) -> Option<(&'static str, Vec<u8>)> {
        // Seed creation and opt-out share the lock. HTTPS never holds it.
        if let (Some(dir), Some(version)) = (&self.presence_dir, self.pending_ping.take()) {
            if let Some(payload) = build_presence_payload(dir, version) {
                return Some((
                    PRESENCE_ENDPOINT,
                    serde_json::to_vec(&payload).expect("serialize presence"),
                ));
            }
        }
        if let Some(body) = self.results.pop_front() {
            return Some((AGGREGATE_ENDPOINT, body));
        }
        self.sending = false;
        None
    }
}

fn build_aggregate_payload(
    event: &TelemetryEventRequest,
) -> Result<AggregateTelemetryPayload<'_>, String> {
    if !matches!(event.kind.as_str(), "analysis" | "conversion") {
        return Err("unsupported telemetry event kind".to_string());
    }
    let error_code = match event.outcome.as_str() {
        "success" => "-",
        "failure" => categorized_error_code(event.error_code.as_deref()),
        _ => return Err("unsupported telemetry outcome".to_string()),
    };
    Ok(AggregateTelemetryPayload {
        schema_version: 1,
        app_version: env!("CARGO_PKG_VERSION"),
        playback_version: bounded_version(event.playback_version.as_deref()),
        kind: &event.kind,
        outcome: &event.outcome,
        demo_source: bounded_demo_source(event.demo_source.as_deref()),
        error_code,
        rounds_bucket: bounded_rounds_bucket(event.rounds_bucket.as_deref()),
        duration_bucket: bounded_duration_bucket(event.duration_bucket.as_deref()),
    })
}

fn build_presence_payload(
    local_data: &Path,
    playback_version: String,
) -> Option<PresenceTelemetryPayload> {
    let day_number = SystemTime::now().duration_since(UNIX_EPOCH).ok()?.as_secs() / (24 * 60 * 60);
    let seed = load_or_create_seed(local_data)?;
    let mut hash = Sha256::new();
    hash.update(b"demotracer-telemetry-v1\0");
    hash.update(seed.as_bytes());
    hash.update(day_number.to_le_bytes());
    let daily_id = cs2_demotracer::demo_id::hex_encode(&hash.finalize());

    Some(PresenceTelemetryPayload {
        schema_version: 1,
        daily_id,
        app_version: env!("CARGO_PKG_VERSION"),
        playback_version,
    })
}

fn load_or_create_seed(local_data: &Path) -> Option<Uuid> {
    fs::create_dir_all(local_data).ok()?;
    let path = local_data.join(TELEMETRY_SEED_FILE);
    if let Ok(saved) = fs::read_to_string(&path) {
        if let Ok(seed) = Uuid::parse_str(saved.trim()) {
            return Some(seed);
        }
    }

    let seed = Uuid::new_v4();
    match OpenOptions::new().write(true).create_new(true).open(&path) {
        Ok(mut file) => {
            if file.write_all(seed.to_string().as_bytes()).is_ok() {
                Some(seed)
            } else {
                None
            }
        }
        Err(_) => fs::read_to_string(&path)
            .ok()
            .and_then(|saved| Uuid::parse_str(saved.trim()).ok()),
    }
}

fn bounded_version(value: Option<&str>) -> &str {
    let Some(value) = value else {
        return "-";
    };
    if !value.is_empty()
        && value.len() <= 32
        && value.bytes().enumerate().all(|(index, byte)| {
            byte.is_ascii_alphanumeric() || (index > 0 && b".+-".contains(&byte))
        })
    {
        value
    } else {
        "-"
    }
}

pub(crate) fn categorized_error_code(value: Option<&str>) -> &'static str {
    // Match command codes, never arbitrary error messages or path substrings.
    match value.unwrap_or_default() {
        "cancelled" | "analysis_cancelled" => "cancelled",
        "output_conflict"
        | "output_exists"
        | "output_locked"
        | "archive_path_collision"
        | "duplicate_demo_archives" => "output_conflict",
        "parse_failed" | "demo_parse_failed" => "parse_failed",
        "validation_failed"
        | "invalid_max_round_seconds"
        | "analysis_demo_hash_mismatch"
        | "analysis_options_changed"
        | "stale_analysis"
        | "no_recommended_rounds"
        | "no_rounds_selected"
        | "unknown_rounds"
        | "suspicious_rounds_not_allowed" => "validation_failed",
        "output_failed"
        | "completion_marker_failed"
        | "demo_info_write_failed"
        | "demo_source_write_failed"
        | "manifest_read_failed"
        | "invalid_output_dir"
        | "library_root_create_failed"
        | "library_root_inspect_failed"
        | "library_root_invalid"
        | "library_root_not_found"
        | "library_root_reparse_point"
        | "library_root_not_directory"
        | "library_root_read_failed"
        | "map_directory_inspect_failed"
        | "map_directory_invalid"
        | "map_directory_escape"
        | "archive_root_inspect_failed"
        | "archive_root_invalid"
        | "archive_root_escape"
        | "archive_parent_invalid"
        | "output_backup_cleanup_failed"
        | "output_inspect_failed"
        | "output_not_directory"
        | "output_promote_failed"
        | "output_recovery_failed"
        | "output_rollback_failed"
        | "output_stage_failed"
        | "unsafe_output_root"
        | "ambiguous_output_state"
        | "output_lock_failed" => "output_failed",
        "input_unavailable"
        | "batch_source_missing"
        | "batch_source_changed"
        | "batch_source_invalid"
        | "invalid_demo_path" => "input_unavailable",
        "internal_error"
        | "analysis_worker_failed"
        | "conversion_worker_failed"
        | "state_poisoned" => "internal_error",
        "environment_failed" | "busy" => "environment_failed",
        "batch_failed" | "batch_worker_failed" | "batch_state_poisoned" => "batch_failed",
        "playback_failed" => "playback_failed",
        "network_failed" => "network_failed",
        _ => "unknown",
    }
}

pub(crate) fn core_error_code(operation: &str, error: &cs2_demotracer::Error) -> &'static str {
    use cs2_demotracer::Error;
    match error {
        Error::Parser(_) | Error::ZstdDemo { .. } => "parse_failed",
        Error::InvalidDemo(_)
        | Error::InvalidRec(_)
        | Error::Json(_)
        | Error::DecompressedDemoTooLarge { .. } => "validation_failed",
        Error::DemoAllocation { .. } => "internal_error",
        Error::Io { .. } => match operation {
            "analysis_failed" | "demo_source_resolve_failed" | "batch_source_missing" => {
                "input_unavailable"
            }
            "conversion_failed" | "voice_export_failed" => "output_failed",
            "validation_failed" => "validation_failed",
            _ => categorized_error_code(Some(operation)),
        },
    }
}

fn bounded_demo_source(value: Option<&str>) -> &str {
    match value {
        Some(value)
            if matches!(
                value,
                "5e" | "perfect-world"
                    | "faceit"
                    | "valve-premier"
                    | "matchmaking"
                    | "pracc"
                    | "popflash"
                    | "esportal"
                    | "gamers-club"
                    | "fastcup"
                    | "renown"
                    | "cevo"
                    | "challengermode"
                    | "esea"
                    | "starladder"
                    | "flashpoint"
                    | "blast"
                    | "pgl"
                    | "esl"
                    | "matchzy"
                    | "ebot"
                    | "get5"
                    | "other"
                    | "unknown"
            ) =>
        {
            value
        }
        _ => "unknown",
    }
}

fn bounded_rounds_bucket(value: Option<&str>) -> &str {
    match value {
        Some(value) if matches!(value, "0" | "1-4" | "5-12" | "13-24" | "25+" | "unknown") => value,
        _ => "unknown",
    }
}

fn bounded_duration_bucket(value: Option<&str>) -> &str {
    match value {
        Some(value)
            if matches!(
                value,
                "<10s" | "10-29s" | "30-59s" | "1-2m" | "3-9m" | "10m+" | "unknown"
            ) =>
        {
            value
        }
        _ => "unknown",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn analysis() -> TelemetryEventRequest {
        TelemetryEventRequest {
            playback_version: Some("1.1.2".to_string()),
            kind: "analysis".to_string(),
            outcome: "success".to_string(),
            demo_source: Some("5e".to_string()),
            error_code: None,
            rounds_bucket: Some("13-24".to_string()),
            duration_bucket: Some("10-29s".to_string()),
        }
    }

    fn ping() -> TelemetryEventRequest {
        TelemetryEventRequest {
            kind: "session".into(),
            outcome: "ping".into(),
            ..analysis()
        }
    }

    #[test]
    fn batch_burst_uses_one_sender_and_bounds_pending_results() {
        let mut outbox = Outbox::default();
        assert!(!outbox.enqueue(analysis()).unwrap());
        outbox.configure(true, false, None);
        for index in 0..=MAX_PENDING_RESULTS {
            assert_eq!(outbox.enqueue(analysis()).unwrap(), index == 0);
        }
        assert_eq!(outbox.results.len(), MAX_PENDING_RESULTS);
        assert_eq!(outbox.next_request().unwrap().0, AGGREGATE_ENDPOINT);
        outbox.configure(false, false, None);
        outbox.configure(true, false, None);
        assert!(outbox.next_request().is_none());
        assert!(outbox.enqueue(analysis()).unwrap());
    }

    #[test]
    fn presence_has_priority_and_opt_out_prevents_seed_recreation() {
        let dir = std::env::temp_dir().join(format!("demotracer-presence-{}", Uuid::new_v4()));
        let seed = dir.join(TELEMETRY_SEED_FILE);
        let mut outbox = Outbox::default();
        assert!(!outbox.enqueue(ping()).unwrap());
        assert!(outbox.configure(true, true, Some(dir.clone())));
        assert!(!outbox.configure(false, true, Some(dir.clone())));
        assert!(!outbox.configure(true, true, Some(dir.clone())));
        assert!(outbox.enqueue(analysis()).unwrap());
        assert!(!outbox.enqueue(ping()).unwrap());
        assert!(!outbox.enqueue(ping()).unwrap());
        let (endpoint, body) = outbox.next_request().unwrap();
        assert_eq!(endpoint, PRESENCE_ENDPOINT);
        let payload: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(payload.as_object().unwrap().len(), 4);
        assert_eq!(payload["dailyId"].as_str().unwrap().len(), 64);
        assert!(seed.exists());
        assert_eq!(outbox.next_request().unwrap().0, AGGREGATE_ENDPOINT);
        assert!(!outbox.enqueue(analysis()).unwrap());
        assert!(!outbox.enqueue(ping()).unwrap());
        outbox.configure(true, false, Some(dir.clone()));
        assert_eq!(outbox.next_request().unwrap().0, AGGREGATE_ENDPOINT);
        assert!(outbox.next_request().is_none());
        assert!(!seed.exists());
        fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn aggregate_payload_has_no_linkable_identifier() {
        let value = serde_json::to_value(build_aggregate_payload(&analysis()).unwrap()).unwrap();
        assert!(value.get("eventId").is_none());
        assert!(value.get("dailyId").is_none());
        assert!(value.get("installationId").is_none());
    }

    #[test]
    fn error_codes_are_reduced_to_finite_categories() {
        assert_eq!(
            categorized_error_code(Some("failed at C:\\private\\demo.dem")),
            "unknown"
        );
        assert_eq!(
            categorized_error_code(Some("demo_parse_failed")),
            "parse_failed"
        );
        assert_eq!(
            categorized_error_code(Some("output_exists")),
            "output_conflict"
        );
        assert_eq!(categorized_error_code(Some("some_future_error")), "unknown");
    }

    #[test]
    fn real_core_errors_survive_command_wrapping_and_payload_normalization() {
        use crate::CommandErrorDto;
        use cs2_demotracer::Error;
        let io_error = || Error::Io {
            path: "C:/private/user/demo.dem".into(),
            source: std::io::Error::new(std::io::ErrorKind::PermissionDenied, "private detail"),
        };
        let cases = [
            (
                "analysis_failed",
                Error::Parser("private parser detail".into()),
                "parse_failed",
            ),
            ("analysis_failed", io_error(), "input_unavailable"),
            ("conversion_failed", io_error(), "output_failed"),
            ("voice_export_failed", io_error(), "output_failed"),
            (
                "conversion_failed",
                Error::InvalidDemo("private detail".into()),
                "validation_failed",
            ),
            (
                "validation_failed",
                Error::InvalidRec("private detail".into()),
                "validation_failed",
            ),
        ];
        for (operation, error, expected) in cases {
            let dto = CommandErrorDto::from_core(operation, error);
            assert_eq!(dto.code, operation); // UI behavior keeps the original command code.
            let local = serde_json::to_value(&dto).unwrap();
            assert_eq!(local["telemetryErrorCode"], expected);
            let event: TelemetryEventRequest = serde_json::from_value(serde_json::json!({
                "kind": "conversion", "outcome": "failure", "errorCode": local["telemetryErrorCode"],
            })).unwrap();
            let payload = serde_json::to_value(build_aggregate_payload(&event).unwrap()).unwrap();
            assert_eq!(payload["errorCode"], expected);
            assert_eq!(payload.as_object().unwrap().len(), 9);
            assert!(!payload.to_string().contains("private"));
            for field in ["message", "path", "dailyId", "eventId", "installationId"] {
                assert!(payload.get(field).is_none());
            }
        }
    }

    #[test]
    fn task_preconditions_and_worker_errors_use_explicit_categories() {
        for (code, expected) in [
            ("no_recommended_rounds", "validation_failed"),
            ("no_rounds_selected", "validation_failed"),
            ("stale_analysis", "validation_failed"),
            ("analysis_options_changed", "validation_failed"),
            ("suspicious_rounds_not_allowed", "validation_failed"),
            ("analysis_worker_failed", "internal_error"),
            ("conversion_worker_failed", "internal_error"),
            ("batch_source_missing", "input_unavailable"),
            ("batch_source_changed", "input_unavailable"),
            ("output_exists", "output_conflict"),
            ("output_stage_failed", "output_failed"),
        ] {
            let dto = crate::CommandErrorDto::new(code, "private detail");
            assert_eq!(dto.telemetry_error_code, expected, "{code}");
            assert_eq!(categorized_error_code(Some(expected)), expected);
        }
    }

    #[test]
    fn only_contract_buckets_are_preserved() {
        assert_eq!(bounded_rounds_bucket(Some("13-24")), "13-24");
        assert_eq!(bounded_rounds_bucket(Some("23")), "unknown");
        assert_eq!(bounded_duration_bucket(Some("1-2m")), "1-2m");
        assert_eq!(bounded_duration_bucket(Some("125 seconds")), "unknown");
    }

    #[test]
    fn only_fixed_demo_source_categories_are_preserved() {
        assert_eq!(bounded_demo_source(Some("5e")), "5e");
        assert_eq!(bounded_demo_source(Some("private.example.com")), "unknown");
    }
}
