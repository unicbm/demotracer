// Copyright (c) 2026 unicbm. All rights reserved.
// Licensed under the GNU Affero General Public License v3.0 only. See LICENSE in the project root.

use crate::{batch::MAX_BATCH_ITEMS, CommandErrorDto, CommandResult};
use cs2_demotracer::demo_reader::is_supported_demo_path;
use cs2_demotracer::demo_series::IMPORTED_DEMOS_DIR;
use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use tauri::Manager;

const MAX_EXTRACTED_BYTES: u64 = 32 * 1024 * 1024 * 1024;

#[tauri::command]
pub async fn prepare_demo_import(
    app: tauri::AppHandle,
    paths: Vec<String>,
) -> CommandResult<Vec<String>> {
    let root = app
        .path()
        .app_local_data_dir()
        .map_err(|error| CommandErrorDto::new("demo_import_storage_failed", error.to_string()))?
        .join(IMPORTED_DEMOS_DIR);
    tauri::async_runtime::spawn_blocking(move || prepare_import(&root, &paths))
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

fn validate_entries(names: Vec<String>, remaining: usize) -> io::Result<Vec<(String, PathBuf)>> {
    let mut seen = BTreeSet::new();
    let mut result = Vec::new();
    for name in names {
        if !is_supported_demo_path(Path::new(&name)) {
            continue;
        }
        let relative = safe_entry_path(&name)?;
        if !seen.insert(relative.to_string_lossy().to_lowercase()) {
            return Err(io::Error::other("Archive contains duplicate demo paths."));
        }
        result.push((name, relative));
    }
    if result.is_empty() {
        return Err(io::Error::other(
            "Archive contains no .dem or .dem.zst files.",
        ));
    }
    if result.len() > remaining {
        return Err(io::Error::other(format!(
            "Import at most {MAX_BATCH_ITEMS} demos at a time, including files inside archives."
        )));
    }
    Ok(result)
}

fn archive_key(file: &mut File) -> io::Result<String> {
    use sha2::{Digest, Sha256};
    let mut hash = Sha256::new();
    let mut buffer = vec![0; 256 * 1024];
    loop {
        let count = file.read(&mut buffer)?;
        if count == 0 {
            break;
        }
        hash.update(&buffer[..count]);
    }
    Ok(hash
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect())
}

fn cached_members(dir: &Path, remaining: usize, budget: &mut u64) -> io::Result<Vec<PathBuf>> {
    let index: Vec<(String, u64, String)> =
        serde_json::from_slice(&fs::read(dir.join("members.json"))?)?;
    if index.is_empty() || index.len() > remaining {
        return Err(io::Error::other("Import at most 8 demos at a time."));
    }
    let mut files = Vec::new();
    for (name, size, checksum) in index {
        let path = safe_entry_path(&name)?;
        let meta = fs::symlink_metadata(dir.join(&path))?;
        if !meta.is_file()
            || crate::catalog::is_symlink_or_reparse(&meta)
            || meta.len() != size
            || !is_supported_demo_path(&path)
            || archive_key(&mut File::open(dir.join(&path))?)? != checksum
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "Imported demo is missing or has changed.",
            ));
        }
        *budget = budget
            .checked_sub(size)
            .ok_or_else(|| io::Error::other("Archive exceeds the import size limit."))?;
        files.push(path);
    }
    Ok(files)
}

// Successful imports are source files, not temporary files: source pointers and paused
// batch ledgers must still work after restarting the GUI (including sensitivity analysis).
fn prepare_import(root: &Path, paths: &[String]) -> CommandResult<Vec<String>> {
    if paths.is_empty() || paths.len() > MAX_BATCH_ITEMS {
        return Err(import_error(root, "Select 1–8 demos or archives."));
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
        for value in paths {
            let source = fs::canonicalize(value).map_err(|e| import_error(Path::new(value), e))?;
            if is_supported_demo_path(&source) {
                output.push(source.display().to_string());
            } else {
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
                let key = archive_key(&mut handle).map_err(|e| import_error(&source, e))?;
                let published = root.join(&key);
                let staging = session.join(&key);
                let remaining = MAX_BATCH_ITEMS.saturating_sub(output.len());
                let cached = if staging.is_dir() {
                    &staging
                } else {
                    &published
                };
                let mut cache_budget = remaining_bytes;
                let hit = if cached.is_dir() {
                    match cached_members(cached, remaining, &mut cache_budget) {
                        Ok(files) => Some(files),
                        Err(e)
                            if matches!(
                                e.kind(),
                                io::ErrorKind::NotFound | io::ErrorKind::InvalidData
                            ) =>
                        {
                            None
                        }
                        Err(e) => return Err(import_error(cached, e)),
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
                        "zip" => {
                            extract_zip(&source, &destination, remaining, &mut remaining_bytes)
                        }
                        "rar" => {
                            extract_rar(&source, &destination, remaining, &mut remaining_bytes)
                        }
                        _ => Err(io::Error::other(
                            "Choose .dem, .dem.zst, .zip or .rar files.",
                        )),
                    }
                    .map_err(|e| import_error(&source, e))?;
                    let mut index = Vec::new();
                    let mut files = Vec::new();
                    for path in extracted {
                        let relative = path.strip_prefix(&staging).unwrap();
                        let mut member = File::open(&path).map_err(|e| import_error(&path, e))?;
                        index.push((
                            relative.to_string_lossy().into_owned(),
                            member.metadata().map_err(|e| import_error(&path, e))?.len(),
                            archive_key(&mut member).map_err(|e| import_error(&path, e))?,
                        ));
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
                return Err(import_error(&source, "Import at most 8 demos at a time."));
            }
        }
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
    result
}

fn output_file(destination: &Path) -> io::Result<File> {
    fs::create_dir_all(destination.parent().unwrap())?;
    File::options()
        .write(true)
        .create_new(true)
        .open(destination)
}

fn extract_zip(
    source: &Path,
    destination: &Path,
    remaining: usize,
    bytes: &mut u64,
) -> io::Result<Vec<PathBuf>> {
    let mut archive = zip::ZipArchive::new(File::open(source)?)?;
    let entries = validate_entries(archive.file_names().map(str::to_owned).collect(), remaining)?;
    let mut output = Vec::new();
    for (name, relative) in entries {
        let mut entry = archive.by_name(&name)?;
        if entry.is_symlink() || entry.size() > *bytes {
            return Err(io::Error::other(
                "Archive demo is a link or exceeds the 32 GiB import limit.",
            ));
        }
        let target = destination.join(relative);
        let mut file = output_file(&target)?;
        let size = io::copy(&mut (&mut entry).take(*bytes + 1), &mut file)?;
        if size > *bytes || size != entry.size() {
            return Err(io::Error::other(
                "Archive demo size is invalid or exceeds the 32 GiB import limit.",
            ));
        }
        *bytes -= size;
        output.push(target);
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
        return Err(io::Error::other("Archive exceeds the import size limit."));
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
) -> io::Result<Vec<PathBuf>> {
    let mut listing = Vec::new();
    read_rar(source, None, &mut listing, 1024 * 1024)?;
    let names = String::from_utf8(listing).map_err(io::Error::other)?;
    let entries = validate_entries(names.lines().map(str::to_owned).collect(), remaining)?;
    let mut output = Vec::new();
    for (name, relative) in entries {
        let target = destination.join(relative);
        let mut file = output_file(&target)?;
        let size = read_rar(source, Some(&name), &mut file, *bytes)?;
        if size == 0 {
            return Err(io::Error::other(
                "Archive demo is empty or is not a regular file.",
            ));
        }
        *bytes -= size;
        output.push(target);
    }
    Ok(output)
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::Engine;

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
        assert!(extract_zip(&archive, &dir.0.join("small"), 8, &mut bytes).is_err());
        let paths = vec![archive.display().to_string(); 5];
        let root = dir.0.join("sources");
        assert!(prepare_import(&root, &paths).is_err());
        assert_eq!(fs::read_dir(&root).unwrap().count(), 0);
        assert!(validate_entries(vec!["one.dem".into(), "two.dem".into()], 1).is_err());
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
        let selections = crate::preflight_demo_sources_for(&files, &[]).unwrap();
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
