// Copyright (c) 2026 unicbm. All rights reserved.
// Licensed under the GNU Affero General Public License v3.0 only. See LICENSE in the project root.

use crate::{batch::MAX_BATCH_ITEMS, AppState, CommandErrorDto, CommandResult};
use cs2_demotracer::demo_reader::is_supported_demo_path;
use cs2_demotracer::demo_series::IMPORTED_DEMOS_DIR;
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};
use tauri::{ipc::Channel, Manager, State};

const MAX_EXTRACTED_BYTES: u64 = 32 * 1024 * 1024 * 1024;

#[derive(Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ImportProgress {
    file_name: String,
    current: usize,
    total: usize,
}

#[derive(Default)]
pub(crate) struct ImportControl {
    events: Option<Channel<ImportProgress>>,
    cancelled: Arc<AtomicBool>,
}

impl ImportControl {
    pub(crate) fn new(state: &AppState, events: Channel<ImportProgress>) -> Self {
        let cancelled = state.analysis_cancel_requested.clone();
        cancelled.store(false, Ordering::Release);
        Self {
            events: Some(events),
            cancelled,
        }
    }

    pub(crate) fn report(&self, path: &Path, current: usize, total: usize) {
        if let Some(events) = &self.events {
            let _ = events.send(ImportProgress {
                file_name: path
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned(),
                current,
                total,
            });
        }
    }

    pub(crate) fn check(&self) -> CommandResult<()> {
        if self.cancelled.load(Ordering::Acquire) {
            return Err(CommandErrorDto::new(
                "demo_import_cancelled",
                "Import cancelled.",
            ));
        }
        Ok(())
    }
}

#[tauri::command]
pub(crate) async fn prepare_demo_import(
    app: tauri::AppHandle,
    paths: Vec<String>,
    events: Channel<ImportProgress>,
    state: State<'_, AppState>,
) -> CommandResult<Vec<String>> {
    let _busy = state.acquire_busy()?;
    let control = ImportControl::new(&state, events);
    let root = app
        .path()
        .app_local_data_dir()
        .map_err(|error| CommandErrorDto::new("demo_import_storage_failed", error.to_string()))?
        .join(IMPORTED_DEMOS_DIR);
    tauri::async_runtime::spawn_blocking(move || prepare_import(&root, &paths, &control))
        .await
        .map_err(|error| CommandErrorDto::new("demo_import_failed", error.to_string()))?
}

fn import_error(path: &Path, error: impl std::fmt::Display) -> CommandErrorDto {
    CommandErrorDto::at_path("demo_import_failed", error.to_string(), path)
}

fn safe_entry_path(name: &str) -> io::Result<PathBuf> {
    let normalized = name.replace('\\', "/");
    if normalized.split('/').any(|part| {
        part.is_empty()
            || part == "."
            || part == ".."
            || part.ends_with(['.', ' '])
            || part
                .chars()
                .any(|c| c.is_control() || ":*?\"<>|".contains(c))
            || matches!(
                part.split('.')
                    .next()
                    .unwrap_or("")
                    .to_ascii_uppercase()
                    .as_str(),
                "CON"
                    | "PRN"
                    | "AUX"
                    | "NUL"
                    | "COM1"
                    | "COM2"
                    | "COM3"
                    | "COM4"
                    | "COM5"
                    | "COM6"
                    | "COM7"
                    | "COM8"
                    | "COM9"
                    | "LPT1"
                    | "LPT2"
                    | "LPT3"
                    | "LPT4"
                    | "LPT5"
                    | "LPT6"
                    | "LPT7"
                    | "LPT8"
                    | "LPT9"
            )
    }) {
        return Err(io::Error::other("Archive contains an invalid demo path."));
    }
    Ok(normalized.split('/').collect())
}

fn too_many_demos() -> io::Error {
    io::Error::new(
        io::ErrorKind::ArgumentListTooLong,
        format!(
            "Import at most {MAX_BATCH_ITEMS} demos at a time, including files inside archives."
        ),
    )
}

fn size_limit() -> io::Error {
    io::Error::new(
        io::ErrorKind::FileTooLarge,
        "Extracted demos exceed the 32 GiB import limit.",
    )
}

fn archive_error(source: &Path, error: io::Error) -> CommandErrorDto {
    let code = match error.kind() {
        io::ErrorKind::ArgumentListTooLong => "demo_selection_too_large",
        io::ErrorKind::FileTooLarge => "demo_import_size_limit",
        _ => "demo_import_failed",
    };
    CommandErrorDto::at_path(code, error.to_string(), source)
}

fn validate_entries<'a>(
    names: impl IntoIterator<Item = &'a str>,
    remaining: usize,
) -> io::Result<Vec<(String, PathBuf)>> {
    let mut seen = BTreeSet::new();
    let mut result = Vec::new();
    for name in names {
        if !is_supported_demo_path(Path::new(name)) {
            continue;
        }
        if result.len() >= remaining {
            return Err(too_many_demos());
        }
        let relative = safe_entry_path(name)?;
        if !seen.insert(relative.to_string_lossy().to_lowercase()) {
            return Err(io::Error::other("Archive contains duplicate demo paths."));
        }
        result.push((name.to_owned(), relative));
    }
    if result.is_empty() {
        return Err(io::Error::other(
            "Archive contains no .dem or .dem.zst files.",
        ));
    }
    Ok(result)
}

fn digest_hex(hash: Sha256) -> String {
    hash.finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn archive_key(file: &mut File, control: &ImportControl) -> io::Result<String> {
    let mut hash = Sha256::new();
    let mut buffer = vec![0; 256 * 1024];
    loop {
        if control.cancelled.load(Ordering::Acquire) {
            return Err(io::Error::other("Import cancelled."));
        }
        let count = file.read(&mut buffer)?;
        if count == 0 {
            break;
        }
        hash.update(&buffer[..count]);
    }
    Ok(digest_hex(hash))
}

fn cached_members(
    dir: &Path,
    remaining: usize,
    budget: &mut u64,
    control: &ImportControl,
) -> io::Result<Vec<PathBuf>> {
    let index: Vec<(String, u64, String)> =
        serde_json::from_slice(&fs::read(dir.join("members.json"))?)?;
    if index.is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Empty demo cache.",
        ));
    }
    if index.len() > remaining {
        return Err(too_many_demos());
    }
    let total = index.len();
    let mut files = Vec::new();
    for (name, size, checksum) in index {
        let path = safe_entry_path(&name)?;
        control.report(&path, files.len() + 1, total);
        let meta = fs::symlink_metadata(dir.join(&path))?;
        if !meta.is_file()
            || crate::catalog::is_symlink_or_reparse(&meta)
            || meta.len() != size
            || !is_supported_demo_path(&path)
            || archive_key(&mut File::open(dir.join(&path))?, control)? != checksum
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "Imported demo is missing or has changed.",
            ));
        }
        *budget = budget.checked_sub(size).ok_or_else(size_limit)?;
        files.push(path);
    }
    Ok(files)
}

// Successful imports are source files, not temporary files: source pointers and paused
// batch ledgers must still work after restarting the GUI (including sensitivity analysis).
fn prepare_import(
    root: &Path,
    paths: &[String],
    control: &ImportControl,
) -> CommandResult<Vec<String>> {
    if paths.is_empty() || paths.len() > MAX_BATCH_ITEMS {
        return Err(import_error(
            root,
            format!("Select 1–{MAX_BATCH_ITEMS} demos or archives."),
        ));
    }
    fs::create_dir_all(root).map_err(|e| import_error(root, e))?;
    let _lock = crate::target_lock::TargetFileLock::acquire(&root.join(".import.lock"))
        .map_err(|e| import_error(root, e))?;
    let session = root.join(uuid::Uuid::new_v4().to_string());
    fs::create_dir(&session).map_err(|e| import_error(&session, e))?;
    let result = (|| {
        let mut output = Vec::new();
        let mut remaining_bytes = MAX_EXTRACTED_BYTES;
        let mut pending = BTreeSet::new();
        let mut seen_archives = BTreeSet::new();
        let mut seen_paths = BTreeSet::new();
        for (i, value) in paths.iter().enumerate() {
            control.check()?;
            let source = crate::canonicalize_public_path(Path::new(value))
                .map_err(|e| import_error(Path::new(value), e))?;
            if !seen_paths.insert(source.to_string_lossy().to_lowercase()) {
                continue;
            }
            if is_supported_demo_path(&source) {
                output.push(source.display().to_string());
            } else {
                control.report(&source, i + 1, paths.len());
                let extension = source
                    .extension()
                    .and_then(|v| v.to_str())
                    .unwrap_or("")
                    .to_ascii_lowercase();
                let mut options = File::options();
                options.read(true);
                #[cfg(windows)]
                {
                    use std::os::windows::fs::OpenOptionsExt;
                    options.share_mode(1); // Keep the archive stable while hashing and extracting.
                }
                let mut handle = options
                    .open(&source)
                    .map_err(|e| import_error(&source, e))?;
                let key =
                    archive_key(&mut handle, control).map_err(|e| import_error(&source, e))?;
                if !seen_archives.insert(key.clone()) {
                    continue;
                }
                let published = root.join(&key);
                let staging = session.join(&key);
                let remaining = MAX_BATCH_ITEMS.saturating_sub(output.len());
                let mut cache_budget = remaining_bytes;
                let hit = if published.is_dir() {
                    match cached_members(&published, remaining, &mut cache_budget, control) {
                        Ok(files) => Some(files),
                        Err(e)
                            if matches!(
                                e.kind(),
                                io::ErrorKind::NotFound | io::ErrorKind::InvalidData
                            ) =>
                        {
                            None
                        }
                        Err(e) => return Err(archive_error(&source, e)),
                    }
                } else {
                    None
                };
                let files = if let Some(files) = hit {
                    remaining_bytes = cache_budget;
                    files
                } else {
                    let destination = staging.join(source.file_stem().unwrap());
                    let extracted = match extension.as_str() {
                        "zip" => extract_zip(
                            &source,
                            &destination,
                            remaining,
                            &mut remaining_bytes,
                            control,
                        ),
                        "rar" => extract_rar(
                            &source,
                            &destination,
                            remaining,
                            &mut remaining_bytes,
                            control,
                        ),
                        _ => Err(io::Error::other(
                            "Choose .dem, .dem.zst, .zip or .rar files.",
                        )),
                    }
                    .map_err(|e| archive_error(&source, e))?;
                    let mut index = Vec::new();
                    let mut files = Vec::new();
                    for (path, size, checksum) in extracted {
                        let relative = path.strip_prefix(&staging).unwrap();
                        index.push((relative.to_string_lossy().into_owned(), size, checksum));
                        files.push(relative.to_owned());
                    }
                    fs::write(
                        staging.join("members.json"),
                        serde_json::to_vec(&index).map_err(|e| import_error(&source, e))?,
                    )
                    .map_err(|e| import_error(&source, e))?;
                    pending.insert(key);
                    files
                };
                output.extend(
                    files
                        .into_iter()
                        .map(|p| published.join(p).display().to_string()),
                );
            }
            if output.len() > MAX_BATCH_ITEMS {
                return Err(archive_error(&source, too_many_demos()));
            }
        }
        control.check()?;
        for key in pending {
            let target = root.join(&key);
            let backup = session.join(format!("{key}-old"));
            if target.exists() {
                fs::rename(&target, &backup).map_err(|e| import_error(&target, e))?;
            }
            if let Err(error) = fs::rename(session.join(key), &target) {
                if backup.exists() {
                    fs::rename(&backup, &target).map_err(|e| import_error(&target, e))?;
                }
                return Err(import_error(&target, error));
            }
        }
        Ok(output)
    })();
    if let Err(error) = fs::remove_dir_all(&session) {
        log::warn!(
            "Could not remove demo import staging {}: {error}",
            session.display()
        );
    }
    control.check()?;
    result
}

// Hash the bytes actually written so indexing a ZIP never rereads all its demos.
struct MemberWriter<'a> {
    file: File,
    hash: Sha256,
    control: &'a ImportControl,
}

impl Write for MemberWriter<'_> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if self.control.cancelled.load(Ordering::Acquire) {
            return Err(io::Error::other("Import cancelled."));
        }
        let written = self.file.write(buf)?;
        self.hash.update(&buf[..written]);
        Ok(written)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.file.flush()
    }
}

fn output_file<'a>(destination: &Path, control: &'a ImportControl) -> io::Result<MemberWriter<'a>> {
    fs::create_dir_all(destination.parent().unwrap())?;
    let file = File::options()
        .write(true)
        .create_new(true)
        .open(destination)?;
    Ok(MemberWriter {
        file,
        hash: Sha256::new(),
        control,
    })
}

fn extract_zip(
    source: &Path,
    destination: &Path,
    remaining: usize,
    bytes: &mut u64,
    control: &ImportControl,
) -> io::Result<Vec<(PathBuf, u64, String)>> {
    let mut archive = zip::ZipArchive::new(File::open(source)?)?;
    let entries = validate_entries(archive.file_names(), remaining)?;
    let total = entries.len();
    let mut output = Vec::new();
    for (name, relative) in entries {
        control.report(&relative, output.len() + 1, total);
        let mut entry = archive.by_name(&name)?;
        if entry.is_symlink() {
            return Err(io::Error::other("Archive demo is a symbolic link."));
        }
        if entry.size() > *bytes {
            return Err(size_limit());
        }
        let target = destination.join(relative);
        let mut file = output_file(&target, control)?;
        let size = io::copy(&mut (&mut entry).take(*bytes + 1), &mut file)?;
        if size > *bytes {
            return Err(size_limit());
        }
        if size != entry.size() {
            return Err(io::Error::other("Archive demo size is invalid."));
        }
        *bytes -= size;
        output.push((target, size, digest_hex(file.hash)));
    }
    Ok(output)
}

fn tar_command() -> Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let mut command = Command::new(
            PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into()))
                .join("System32/tar.exe"),
        );
        command.creation_flags(0x08000000); // CREATE_NO_WINDOW
        command
    }
    #[cfg(not(windows))]
    {
        Command::new("bsdtar")
    }
}

// Windows ships bsdtar with RAR support. Stream bytes to our own newly created file;
// the archive tool never creates paths, symlinks or hardlinks on the filesystem.
fn read_rar(
    source: &Path,
    entry: Option<&str>,
    writer: &mut impl Write,
    limit: u64,
) -> io::Result<u64> {
    let mut command = tar_command();
    command
        .arg(if entry.is_some() { "-xOf" } else { "-tf" })
        .arg(source);
    if let Some(name) = entry {
        // bsdtar treats member operands as patterns, even after --.
        command.arg("--").arg(name.replace('[', "[[]"));
    }
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let stderr = child.stderr.take().unwrap();
    let errors = std::thread::spawn(move || {
        let mut message = String::new();
        let _ = stderr.take(64 * 1024).read_to_string(&mut message);
        message
    });
    let copied = io::copy(&mut child.stdout.take().unwrap().take(limit + 1), writer);
    if !matches!(&copied, Ok(size) if *size <= limit) {
        let _ = child.kill();
    }
    let status = child.wait()?;
    let message = errors.join().unwrap_or_default();
    let size = copied?;
    if size > limit {
        return Err(if entry.is_some() {
            size_limit()
        } else {
            io::Error::other("RAR file listing exceeds the import limit.")
        });
    }
    if !status.success() {
        return Err(io::Error::other(format!(
            "Cannot read RAR: {}",
            message.trim()
        )));
    }
    Ok(size)
}

fn extract_rar(
    source: &Path,
    destination: &Path,
    remaining: usize,
    bytes: &mut u64,
    control: &ImportControl,
) -> io::Result<Vec<(PathBuf, u64, String)>> {
    let mut listing = Vec::new();
    read_rar(source, None, &mut listing, 1024 * 1024)?;
    let names = String::from_utf8(listing).map_err(io::Error::other)?;
    let entries = validate_entries(names.lines(), remaining)?;
    let total = entries.len();
    let mut output = Vec::new();
    for (name, relative) in entries {
        control.report(&relative, output.len() + 1, total);
        let target = destination.join(relative);
        let mut file = output_file(&target, control)?;
        let size = read_rar(source, Some(&name), &mut file, *bytes)?;
        if size == 0 {
            return Err(io::Error::other(
                "Archive demo is empty or is not a regular file.",
            ));
        }
        *bytes -= size;
        output.push((target, size, digest_hex(file.hash)));
    }
    Ok(output)
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::Engine;

    fn prepare_import(root: &Path, paths: &[String]) -> CommandResult<Vec<String>> {
        super::prepare_import(root, paths, &ImportControl::default())
    }

    struct TestDirectory(PathBuf);
    impl TestDirectory {
        fn new() -> Self {
            let root =
                std::env::temp_dir().join(format!("demotracer-import-{}", uuid::Uuid::new_v4()));
            fs::create_dir(&root).unwrap();
            Self(root)
        }
    }
    impl Drop for TestDirectory {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    fn make_zip(path: &Path, names: &[&str]) {
        let mut archive = zip::ZipWriter::new(File::create(path).unwrap());
        for name in names {
            archive
                .start_file(*name, zip::write::SimpleFileOptions::default())
                .unwrap();
            archive.write_all(b"demo test data").unwrap();
        }
        archive.finish().unwrap();
    }

    #[test]
    fn zip_import_preserves_nested_sources_and_ignores_other_files() {
        let dir = TestDirectory::new();
        let archive = dir.0.join("series.zip");
        make_zip(
            &archive,
            &["决赛/map1.dem", "决赛/map2.dem.zst", "readme.txt"],
        );
        let files =
            prepare_import(&dir.0.join("sources"), &[archive.display().to_string()]).unwrap();
        assert_eq!(
            prepare_import(&dir.0.join("sources"), &[archive.display().to_string()]).unwrap(),
            files
        );
        assert_eq!(fs::read_dir(dir.0.join("sources")).unwrap().count(), 1);
        fs::write(&files[0], b"Demo test data").unwrap(); // Same length, different contents.
        assert_eq!(
            prepare_import(&dir.0.join("sources"), &[archive.display().to_string()]).unwrap(),
            files
        );
        assert_eq!(files.len(), 2);
        for file in files {
            assert_eq!(fs::read(file).unwrap(), b"demo test data");
        }
        assert!(archive.exists());
    }

    #[test]
    fn mixed_import_deduplicates_repeated_archives_and_reuses_large_caches() {
        let dir = TestDirectory::new();
        let root = dir.0.join("sources");
        let demo = dir.0.join("direct.dem");
        fs::write(&demo, b"demo").unwrap();
        let mut paths = vec![demo.display().to_string()];
        for i in 0..12 {
            let archive = dir.0.join(format!("series-{i}.zip"));
            let names: Vec<_> = (0..12).map(|j| format!("day{i}/game{j}.dem")).collect();
            make_zip(
                &archive,
                &names.iter().map(String::as_str).collect::<Vec<_>>(),
            );
            paths.push(archive.display().to_string());
        }
        let copy = dir.0.join("copy.zip");
        fs::copy(&paths[1], &copy).unwrap();
        paths.push(copy.display().to_string());
        let files = prepare_import(&root, &paths).unwrap();
        assert_eq!(files.len(), 145);
        assert_eq!(prepare_import(&root, &paths).unwrap(), files);
        assert_eq!(
            crate::preflight_demo_sources_for(&files, &[], &Default::default())
                .unwrap()
                .len(),
            145
        );
    }

    #[test]
    fn cancellation_before_publication_discards_staging() {
        let dir = TestDirectory::new();
        let root = dir.0.join("sources");
        let archive = dir.0.join("series.zip");
        make_zip(&archive, &["one.dem", "two.dem"]);
        let mut control = ImportControl::default();
        let cancel = control.cancelled.clone();
        control.events = Some(Channel::new(move |_| {
            cancel.store(true, Ordering::Release);
            Ok(())
        }));
        let error =
            super::prepare_import(&root, &[archive.display().to_string()], &control).unwrap_err();
        assert_eq!(error.code, "demo_import_cancelled");
        assert_eq!(fs::read_dir(root).unwrap().count(), 0);
    }

    #[test]
    fn invalid_archives_leave_no_partial_import() {
        let dir = TestDirectory::new();
        let root = dir.0.join("sources");
        for names in [
            vec!["good.dem", "../outside.dem"],
            vec!["notes.txt"],
            vec!["Match.dem", "match.dem"],
            vec!["C:/outside.dem"],
        ] {
            let archive = dir.0.join("invalid.zip");
            make_zip(&archive, &names);
            assert!(prepare_import(&root, &[archive.display().to_string()]).is_err());
            assert_eq!(fs::read_dir(&root).unwrap().count(), 0);
        }
        assert!(!dir.0.join("outside.dem").exists());
    }

    #[test]
    fn selection_and_size_limits_include_archive_contents() {
        let dir = TestDirectory::new();
        let archive = dir.0.join("series.zip");
        make_zip(&archive, &["one.dem", "two.dem"]);
        let mut bytes = 10;
        assert!(extract_zip(
            &archive,
            &dir.0.join("small"),
            MAX_BATCH_ITEMS,
            &mut bytes,
            &ImportControl::default()
        )
        .is_err());
        let mut paths = vec![archive.display().to_string()];
        for i in 0..MAX_BATCH_ITEMS - 1 {
            let demo = dir.0.join(format!("match{i}.dem"));
            fs::write(&demo, b"demo").unwrap();
            paths.push(demo.display().to_string());
        }
        paths.reverse();
        let root = dir.0.join("sources");
        assert_eq!(
            prepare_import(&root, &paths).unwrap_err().code,
            "demo_selection_too_large"
        );
        assert_eq!(fs::read_dir(&root).unwrap().count(), 0);
        assert!(validate_entries(["one.dem", "two.dem"], 1).is_err());
        assert!(safe_entry_path("folder\\..\\escape.dem").is_err());
        assert!(safe_entry_path("demo.dem:alternate.dem").is_err());
    }

    #[cfg(windows)]
    #[test]
    fn rar_import_reads_multiple_members_without_extracting_other_files() {
        let dir = TestDirectory::new();
        let archive = dir.0.join("series.rar");
        // Self-generated RAR4 stored members with synthetic payloads, not user demos.
        let fixture = "UmFyIRoHAM+QcwAADQAAAAAAAAAPvHQAgC4ACwAAAAsAAAACMv9/mgAAAAAUMA4AIAAAAG1hdGNoL21hcDEuZGVtUEJERU1TMgBvbmWcPXQAgC4ACwAAAAsAAAACpfPZ8QAAAAAUMA4AIAAAAG1hdGNoL21hcDIuZGVtUEJERU1TMgB0d2+cpnQAgCoABwAAAAcAAAACTkHU1gAAAAAUMAoAIAAAAHJlYWRtZS50eHRpZ25vcmVkBLB7AAAHAA==";
        fs::write(
            &archive,
            base64::engine::general_purpose::STANDARD
                .decode(fixture)
                .unwrap(),
        )
        .unwrap();
        let files =
            prepare_import(&dir.0.join("sources"), &[archive.display().to_string()]).unwrap();
        assert_eq!(files.len(), 2);
        assert_eq!(fs::read(&files[0]).unwrap(), b"PBDEMS2\0one");
        assert_eq!(fs::read(&files[1]).unwrap(), b"PBDEMS2\0two");
        assert!(!Path::new(&files[0])
            .parent()
            .unwrap()
            .parent()
            .unwrap()
            .join("readme.txt")
            .exists());
        let mut output = Vec::new();
        assert!(read_rar(&archive, Some("match/map1.dem"), &mut output, 5).is_err());
    }

    #[test]
    #[ignore = "Requires a local archive supplied through DTR_IMPORT_SMOKE_ARCHIVE"]
    fn local_archive_preflight() {
        let archive = std::env::var("DTR_IMPORT_SMOKE_ARCHIVE").unwrap();
        let dir = TestDirectory::new();
        let files = prepare_import(&dir.0, &[archive]).unwrap();
        let selections =
            crate::preflight_demo_sources_for(&files, &[], &Default::default()).unwrap();
        assert!(!selections.is_empty());
        for selection in selections {
            assert!(Path::new(&selection.source_path).exists());
            assert!(selection.source_size_bytes.parse::<u64>().unwrap() > 0);
            assert_eq!(
                crate::demo_content_sha256(Path::new(&selection.source_path))
                    .unwrap()
                    .len(),
                64
            );
        }
    }
}
