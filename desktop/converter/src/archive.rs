/*---------------------------------------------------------------------------------------------
 * Copyright (c) 2026 unicbm. All rights reserved.
 * Licensed under the GNU Affero General Public License v3.0 only.
 * See LICENSE in the project root for license information.
 *--------------------------------------------------------------------------------------------*/

//! DTR v13: indexed, independently checksummed resources; replay blocks retain v12 encoding.
use crate::{demo_id::sha256_hex, io_error, Error, Result};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::{File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::Path;

pub const ARCHIVE_VERSION: u32 = 13;
pub const ARCHIVE_FILE_NAME: &str = "replay.dtr";
pub const MAGIC: &[u8; 8] = b"CSDTRPAK";
const HEADER_BYTES: u64 = 64;
pub const MAX_ENTRY_BYTES: u64 = 64 * 1024 * 1024;
const MAX_INDEX_BYTES: u64 = 8 * 1024 * 1024;
const MAX_ENTRIES: usize = 32768;
const MAX_ARCHIVE_BYTES: u64 = 128 * 1024 * 1024 * 1024;

pub fn is_archive_path(path: &Path) -> bool {
    path.extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("dtr"))
}

pub fn manifest_path(root: &Path) -> std::path::PathBuf {
    if is_archive_path(root) {
        return root.to_path_buf();
    }
    let container = root.join(ARCHIVE_FILE_NAME);
    if container.exists() {
        container
    } else {
        root.join("manifest.json")
    }
}

/// The portable archive keeps the source basename, including Unicode and spaces.
pub fn archive_file_name(source: &Path) -> Result<String> {
    let name = source
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| invalid("source has no valid file name"))?;
    let lower = name.to_ascii_lowercase();
    let suffix = if lower.ends_with(".dem.zst") {
        8
    } else if lower.ends_with(".dem") {
        4
    } else {
        return Err(invalid("expected a .dem or .dem.zst source name"));
    };
    let stem = &name[..name.len() - suffix];
    if stem.is_empty() {
        return Err(invalid("source has an empty file name"));
    }
    Ok(format!("{stem}.dtr"))
}

pub fn read_manifest(path: &Path) -> Result<Vec<u8>> {
    if is_archive_path(path) {
        Archive::open(path)?.read("manifest.json")
    } else {
        let file = File::open(path).map_err(|e| io_error(path, e))?;
        let mut bytes = Vec::new();
        file.take(MAX_ENTRY_BYTES + 1)
            .read_to_end(&mut bytes)
            .map_err(|e| io_error(path, e))?;
        if bytes.len() as u64 > MAX_ENTRY_BYTES {
            return Err(invalid("legacy manifest exceeds size limit"));
        }
        Ok(bytes)
    }
}

/// Explicit migration; never changes or removes the legacy archive.
pub fn migrate_v12(manifest_path: &Path, destination: &Path) -> Result<()> {
    let mut manifest: crate::model::ConversionManifest =
        serde_json::from_slice(&read_manifest(manifest_path)?)?;
    if manifest.abi != 19 || manifest.format_version != 12 || manifest.files.is_empty() {
        return Err(invalid(
            "migration requires a complete v12 / ABI 19 archive",
        ));
    }
    let root = manifest_path.parent().unwrap_or_else(|| Path::new("."));
    let canonical_root = root.canonicalize().map_err(|e| io_error(root, e))?;
    let read = |name: &str| -> Result<Vec<u8>> {
        validate_entry_name(name)?;
        let path = root
            .join(name)
            .canonicalize()
            .map_err(|e| io_error(root.join(name), e))?;
        if !path.starts_with(&canonical_root) {
            return Err(invalid("legacy resource escapes archive"));
        }
        let file = File::open(&path).map_err(|e| io_error(&path, e))?;
        if file.metadata().map_err(|e| io_error(&path, e))?.len() > MAX_ENTRY_BYTES {
            return Err(invalid("legacy resource exceeds size limit"));
        }
        let mut bytes = Vec::new();
        file.take(MAX_ENTRY_BYTES + 1)
            .read_to_end(&mut bytes)
            .map_err(|e| io_error(&path, e))?;
        if bytes.len() as u64 > MAX_ENTRY_BYTES {
            return Err(invalid("legacy resource grew beyond limit"));
        }
        Ok(bytes)
    };
    let mut writer = ArchiveWriter::create(destination)?;
    let mut identities = BTreeSet::new();
    for entry in &manifest.files {
        if !identities.insert((entry.round, entry.steam_id)) {
            return Err(invalid("duplicate legacy player-round"));
        }
        let bytes = read(&entry.path)?;
        let rec = crate::rec_writer::read_rec(&mut bytes.as_slice())?;
        let side = match entry.side.as_str() {
            "t" => 2,
            "ct" => 3,
            _ => return Err(invalid("invalid legacy side")),
        };
        if rec.header.round != entry.round
            || rec.header.steam_id != entry.steam_id
            || rec.header.map != manifest.map
            || rec.header.side != side
            || rec.ticks.is_empty()
        {
            return Err(invalid("legacy replay identity mismatch"));
        }
        writer.add(&entry.path, &bytes)?;
    }
    let mut avatars = BTreeSet::new();
    for avatar in &manifest.avatar_overrides {
        if avatars.insert(&avatar.path) {
            let bytes = read(&avatar.path)?;
            if !sha256_hex(&bytes).eq_ignore_ascii_case(&avatar.sha256) {
                return Err(invalid("legacy avatar checksum mismatch"));
            }
            writer.add(&avatar.path, &bytes)?;
        }
    }
    for round in &manifest.rounds {
        let name = format!("voice/round{:02}.dtv", round.round);
        if root
            .join(&name)
            .try_exists()
            .map_err(|e| io_error(root.join(&name), e))?
        {
            writer.add(&name, &read(&name)?)?;
        }
    }
    manifest.abi = crate::model::DEMOTRACER_ABI;
    manifest.format_version = ARCHIVE_VERSION;
    manifest.demo_path = crate::model::public_demo_path(&manifest.demo_path);
    writer.add("manifest.json", &serde_json::to_vec(&manifest)?)?;
    writer.add("library.json", &library_manifest(&manifest)?)?;
    writer.finish()
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Entry {
    pub path: String,
    pub offset: u64,
    pub length: u64,
    pub sha256: String,
}

fn invalid(message: impl Into<String>) -> Error {
    Error::InvalidRec(message.into())
}

pub fn validate_entry_name(name: &str) -> Result<()> {
    if name.len() > 1024
        || name
            .chars()
            .any(|c| c.is_control() || matches!(c, '\\' | ':'))
        || name.split('/').any(|part| matches!(part, "" | "." | ".."))
    {
        return Err(invalid("invalid container resource name"));
    }
    Ok(())
}

pub struct Archive {
    file: File,
    entries: BTreeMap<String, Entry>,
    index_offset: u64,
}

impl Archive {
    pub fn open(path: &Path) -> Result<Self> {
        let mut file = File::open(path).map_err(|e| io_error(path, e))?;
        let size = file.metadata().map_err(|e| io_error(path, e))?.len();
        if !(HEADER_BYTES..=MAX_ARCHIVE_BYTES).contains(&size) {
            return Err(invalid("invalid container size"));
        }
        let mut header = [0_u8; HEADER_BYTES as usize];
        file.read_exact(&mut header)
            .map_err(|e| io_error(path, e))?;
        if &header[..8] != MAGIC
            || u32::from_le_bytes(header[8..12].try_into().unwrap()) != ARCHIVE_VERSION
            || u32::from_le_bytes(header[12..16].try_into().unwrap()) != HEADER_BYTES as u32
        {
            return Err(invalid("unsupported DTR container header; expected v13"));
        }
        let index_offset = u64::from_le_bytes(header[16..24].try_into().unwrap());
        let index_len = u64::from_le_bytes(header[24..32].try_into().unwrap());
        if index_offset < HEADER_BYTES
            || index_len > MAX_INDEX_BYTES
            || index_len == 0
            || index_offset.checked_add(index_len) != Some(size)
        {
            return Err(invalid("invalid container index bounds"));
        }
        file.seek(SeekFrom::Start(index_offset))
            .map_err(|e| io_error(path, e))?;
        let mut bytes = vec![0; index_len as usize];
        file.read_exact(&mut bytes).map_err(|e| io_error(path, e))?;
        if sha256_bytes(&bytes) != header[32..64] {
            return Err(invalid("container index checksum mismatch"));
        }
        let rows: Vec<Entry> = serde_json::from_slice(&bytes)?;
        if rows.is_empty() || rows.len() > MAX_ENTRIES {
            return Err(invalid("invalid container entry count"));
        }
        let mut entries = BTreeMap::new();
        let mut ranges = Vec::with_capacity(rows.len());
        for row in rows {
            validate_entry_name(&row.path)?;
            let end = row
                .offset
                .checked_add(row.length)
                .ok_or_else(|| invalid("container entry overflow"))?;
            if row.offset < HEADER_BYTES
                || end > index_offset
                || row.length > MAX_ENTRY_BYTES
                || row.sha256.len() != 64
                || !row.sha256.bytes().all(|c| c.is_ascii_hexdigit())
            {
                return Err(invalid("invalid container entry bounds or digest"));
            }
            ranges.push((row.offset, end));
            if entries.insert(row.path.clone(), row).is_some() {
                return Err(invalid("duplicate container resource"));
            }
        }
        ranges.sort_unstable();
        if ranges.windows(2).any(|pair| pair[0].1 > pair[1].0) {
            return Err(invalid("overlapping container resources"));
        }
        Ok(Self {
            file,
            entries,
            index_offset,
        })
    }

    pub fn entries(&self) -> &BTreeMap<String, Entry> {
        &self.entries
    }
    pub fn entry(&self, name: &str) -> Result<&Entry> {
        self.entries
            .get(name)
            .ok_or_else(|| invalid(format!("missing container resource: {name}")))
    }
    pub fn read(&mut self, name: &str) -> Result<Vec<u8>> {
        let entry = self.entry(name)?.clone();
        let bytes = self.read_prefix(name, entry.length as usize)?;
        if !sha256_hex(&bytes).eq_ignore_ascii_case(&entry.sha256) {
            return Err(invalid(format!(
                "container resource checksum mismatch: {name}"
            )));
        }
        Ok(bytes)
    }
    pub fn replay_header(&mut self, name: &str) -> Result<(crate::model::Cs2RecHeader, usize)> {
        let entry = self.entry(name)?.clone();
        self.file
            .seek(SeekFrom::Start(entry.offset))
            .map_err(|e| invalid(e.to_string()))?;
        crate::rec_writer::read_rec_header_stream((&mut self.file).take(entry.length), entry.length)
    }
    /// Browsing may inspect a bounded header without decoding or hashing the replay payload.
    pub fn read_prefix(&mut self, name: &str, limit: usize) -> Result<Vec<u8>> {
        let entry = self.entry(name)?;
        let offset = entry.offset;
        let mut bytes = vec![0; (entry.length as usize).min(limit)];
        self.file
            .seek(SeekFrom::Start(offset))
            .map_err(|e| invalid(e.to_string()))?;
        self.file
            .read_exact(&mut bytes)
            .map_err(|e| invalid(e.to_string()))?;
        Ok(bytes)
    }
    pub fn validate_all(&mut self) -> Result<()> {
        for name in self.entries.keys().cloned().collect::<Vec<_>>() {
            self.read(&name)?;
        }
        Ok(())
    }
}

pub struct ArchiveWriter {
    file: File,
    entries: BTreeMap<String, Entry>,
}

impl ArchiveWriter {
    pub fn create(path: &Path) -> Result<Self> {
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)
            .map_err(|e| io_error(path, e))?;
        file.write_all(&[0; HEADER_BYTES as usize])
            .map_err(|e| io_error(path, e))?;
        Ok(Self {
            file,
            entries: BTreeMap::new(),
        })
    }
    /// Only for unpublished staging files. Existing resources are retained; the old index is replaced.
    pub fn resume_staging(path: &Path) -> Result<Self> {
        let archive = Archive::open(path)?;
        let file = OpenOptions::new()
            .write(true)
            .open(path)
            .map_err(|e| io_error(path, e))?;
        file.set_len(archive.index_offset)
            .map_err(|e| io_error(path, e))?;
        let mut writer = Self {
            file,
            entries: archive.entries,
        };
        writer
            .file
            .seek(SeekFrom::End(0))
            .map_err(|e| io_error(path, e))?;
        Ok(writer)
    }
    pub fn add(&mut self, name: &str, bytes: &[u8]) -> Result<()> {
        validate_entry_name(name)?;
        if self.entries.contains_key(name) {
            return Err(invalid("duplicate container resource"));
        }
        if bytes.len() as u64 > MAX_ENTRY_BYTES || self.entries.len() >= MAX_ENTRIES {
            return Err(invalid("container resource exceeds limit"));
        }
        let offset = self
            .file
            .stream_position()
            .map_err(|e| invalid(e.to_string()))?;
        if offset
            .checked_add(bytes.len() as u64)
            .is_none_or(|end| end > MAX_ARCHIVE_BYTES - MAX_INDEX_BYTES)
        {
            return Err(invalid("container exceeds size limit"));
        }
        self.file
            .write_all(bytes)
            .map_err(|e| invalid(e.to_string()))?;
        self.entries.insert(
            name.into(),
            Entry {
                path: name.into(),
                offset,
                length: bytes.len() as u64,
                sha256: sha256_hex(bytes),
            },
        );
        Ok(())
    }
    pub fn finish(mut self) -> Result<()> {
        let index = serde_json::to_vec(&self.entries.values().collect::<Vec<_>>())?;
        if self.entries.is_empty() || index.len() as u64 > MAX_INDEX_BYTES {
            return Err(invalid("invalid container index size"));
        }
        let offset = self
            .file
            .stream_position()
            .map_err(|e| invalid(e.to_string()))?;
        self.file
            .write_all(&index)
            .map_err(|e| invalid(e.to_string()))?;
        self.file
            .seek(SeekFrom::Start(0))
            .map_err(|e| invalid(e.to_string()))?;
        self.file
            .write_all(MAGIC)
            .map_err(|e| invalid(e.to_string()))?;
        self.file
            .write_all(&ARCHIVE_VERSION.to_le_bytes())
            .map_err(|e| invalid(e.to_string()))?;
        self.file
            .write_all(&(HEADER_BYTES as u32).to_le_bytes())
            .map_err(|e| invalid(e.to_string()))?;
        self.file
            .write_all(&offset.to_le_bytes())
            .map_err(|e| invalid(e.to_string()))?;
        self.file
            .write_all(&(index.len() as u64).to_le_bytes())
            .map_err(|e| invalid(e.to_string()))?;
        self.file
            .write_all(&sha256_bytes(&index))
            .map_err(|e| invalid(e.to_string()))?;
        self.file.sync_all().map_err(|e| invalid(e.to_string()))
    }
}

fn sha256_bytes(bytes: &[u8]) -> [u8; 32] {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes).into()
}

/// A small manifest projection for library discovery, independent of cosmetic/trajectory metadata.
pub fn library_manifest(manifest: &crate::model::ConversionManifest) -> Result<Vec<u8>> {
    let mut value = serde_json::to_value(manifest)?;
    let keep: BTreeSet<&str> = ["round", "side", "steam_id", "player_name", "scoreboard"]
        .into_iter()
        .collect();
    for file in value["files"].as_array_mut().unwrap() {
        file.as_object_mut()
            .unwrap()
            .retain(|key, _| keep.contains(key.as_str()));
    }
    for round in value["rounds"].as_array_mut().unwrap() {
        round
            .as_object_mut()
            .unwrap()
            .retain(|key, _| matches!(key.as_str(), "round" | "scoreboard"));
    }
    Ok(serde_json::to_vec(&value)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn archive_names_preserve_source_basename() {
        assert_eq!(
            archive_file_name(Path::new("final match.dem")).unwrap(),
            "final match.dtr"
        );
        assert_eq!(
            archive_file_name(Path::new("决赛.DEM.ZST")).unwrap(),
            "决赛.dtr"
        );
        assert!(archive_file_name(Path::new(".dem")).is_err());
        assert!(archive_file_name(Path::new("match.zip")).is_err());
    }
    #[test]
    fn shared_golden_container_matches_writer_and_reader() {
        let fixture: serde_json::Value = serde_json::from_str(include_str!(
            "../../../shared/contracts/dtr-v13-golden.json"
        ))
        .unwrap();
        let hex = fixture["containerHex"].as_str().unwrap();
        let golden = (0..hex.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
            .collect::<Vec<_>>();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(ARCHIVE_FILE_NAME);
        let mut writer = ArchiveWriter::create(&path).unwrap();
        for row in fixture["resources"].as_array().unwrap() {
            writer
                .add(
                    row["path"].as_str().unwrap(),
                    row["utf8"].as_str().unwrap().as_bytes(),
                )
                .unwrap();
        }
        writer.finish().unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), golden);
        let mut archive = Archive::open(&path).unwrap();
        archive.validate_all().unwrap();
        for row in fixture["resources"].as_array().unwrap() {
            assert_eq!(
                archive.read(row["path"].as_str().unwrap()).unwrap(),
                row["utf8"].as_str().unwrap().as_bytes()
            );
        }
    }

    #[test]
    fn rejects_checksummed_invalid_index_ranges_and_duplicate_names() {
        let dir = tempfile::tempdir().unwrap();
        for (label, entries) in [
            (
                "overlap",
                vec![
                    Entry {
                        path: "a".into(),
                        offset: 64,
                        length: 2,
                        sha256: "0".repeat(64),
                    },
                    Entry {
                        path: "b".into(),
                        offset: 65,
                        length: 1,
                        sha256: "0".repeat(64),
                    },
                ],
            ),
            (
                "overflow",
                vec![Entry {
                    path: "a".into(),
                    offset: u64::MAX,
                    length: 2,
                    sha256: "0".repeat(64),
                }],
            ),
            (
                "duplicate",
                vec![
                    Entry {
                        path: "a".into(),
                        offset: 64,
                        length: 1,
                        sha256: "0".repeat(64),
                    },
                    Entry {
                        path: "a".into(),
                        offset: 65,
                        length: 1,
                        sha256: "0".repeat(64),
                    },
                ],
            ),
        ] {
            let path = dir.path().join(label);
            let index = serde_json::to_vec(&entries).unwrap();
            let mut bytes = Vec::from(*MAGIC);
            bytes.extend(ARCHIVE_VERSION.to_le_bytes());
            bytes.extend(64_u32.to_le_bytes());
            bytes.extend(66_u64.to_le_bytes());
            bytes.extend((index.len() as u64).to_le_bytes());
            bytes.extend(sha256_bytes(&index));
            bytes.extend([0, 0]);
            bytes.extend(index);
            std::fs::write(&path, bytes).unwrap();
            assert!(Archive::open(&path).is_err(), "{label}");
        }
    }
    #[test]
    fn indexed_reads_and_integrity_are_independent() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(ARCHIVE_FILE_NAME);
        let mut writer = ArchiveWriter::create(&path).unwrap();
        writer.add("round00/t/player.dtr", b"first").unwrap();
        writer.add("voice/round00.dtv", b"second").unwrap();
        writer.finish().unwrap();
        let mut archive = Archive::open(&path).unwrap();
        assert_eq!(archive.read("voice/round00.dtv").unwrap(), b"second");
        let offset = archive.entry("round00/t/player.dtr").unwrap().offset;
        drop(archive);
        let mut file = OpenOptions::new().write(true).open(&path).unwrap();
        file.seek(SeekFrom::Start(offset)).unwrap();
        file.write_all(b"!").unwrap();
        drop(file);
        let mut archive = Archive::open(&path).unwrap();
        assert!(archive.read("round00/t/player.dtr").is_err());
        assert_eq!(archive.read("voice/round00.dtv").unwrap(), b"second");
    }
    #[test]
    fn rejects_duplicates_invalid_names_and_damaged_index() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(ARCHIVE_FILE_NAME);
        let mut writer = ArchiveWriter::create(&path).unwrap();
        for name in ["../x", "/x", "a//b", "a\\b", "a:b", ""] {
            assert!(writer.add(name, b"x").is_err());
        }
        writer.add("manifest.json", b"{}").unwrap();
        assert!(writer.add("manifest.json", b"{}").is_err());
        writer.finish().unwrap();
        let mut file = OpenOptions::new().write(true).open(&path).unwrap();
        file.seek(SeekFrom::End(-1)).unwrap();
        file.write_all(b"!").unwrap();
        drop(file);
        assert!(Archive::open(&path).is_err());
    }
}
