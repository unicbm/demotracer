/*---------------------------------------------------------------------------------------------
 * Copyright (c) 2026 unicbm. All rights reserved.
 * Licensed under the GNU Affero General Public License v3.0 only.
 * See LICENSE in the project root for license information.
 *--------------------------------------------------------------------------------------------*/

use super::*;
use crate::playback_installation::{embedded_playback_contract, ReceiptFileWire};
use std::io::Write;

const CONTROLLER: &str = "addons/dtr-controller/bin/win64/dtr-controller.dll";
const OLD_HIDER: &str =
    "addons/counterstrikesharp/plugins/DemoTracerBotHider/DemoTracerBotHider.dll";
const USER_CONFIG: &str = "addons/counterstrikesharp/plugins/DemoTracerBotHider/settings.json";
const RECORDING: &str = "addons/counterstrikesharp/plugins/DtrController/recordings/user.json";

#[test]
#[ignore = "requires DTR_CANDIDATE_BUNDLE; validates only an isolated temporary game directory"]
fn candidate_bundle_upgrades_legacy_receipt_in_temporary_directory() {
    let package =
        fs::read(std::env::var_os("DTR_CANDIDATE_BUNDLE").expect("candidate zip")).unwrap();
    let fixture = InstallFixture::new();
    seed_legacy_runtime(&fixture);
    let receipt_path = fixture.game().join(INSTALL_RECEIPT_RELATIVE_PATH);
    let mut old: serde_json::Value =
        serde_json::from_slice(&fs::read(&receipt_path).unwrap()).unwrap();
    let compatibility = old["compatibility"].as_object_mut().unwrap();
    compatibility.remove("dtr_record_writer");
    compatibility.remove("dtr_record_reader");
    fixture.write(
        INSTALL_RECEIPT_RELATIVE_PATH,
        &serde_json::to_vec(&old).unwrap(),
    );
    fixture.write("addons/dtr-hider/bot_info.json", b"user identities");
    let installed = install_package_bytes(
        &fixture.local(),
        fixture.game().to_str().unwrap(),
        &package,
        env!("CARGO_PKG_VERSION"),
    )
    .unwrap();
    assert_eq!(installed.version, env!("CARGO_PKG_VERSION"));
    let receipt = read_installed_receipt(&fixture.game()).unwrap().unwrap();
    assert!(receipt_contract_errors(&receipt).is_empty());
    for file in &receipt.files {
        let bytes = fs::read(fixture.game().join(&file.path)).unwrap();
        assert_eq!(bytes.len() as u64, file.size);
        assert_eq!(sha256_hex(&bytes), file.sha256);
    }
    assert_eq!(
        fs::read(fixture.game().join("addons/dtr-hider/bot_info.json")).unwrap(),
        b"user identities"
    );
}

struct InstallFixture(PathBuf);

impl InstallFixture {
    fn new() -> Self {
        let fixture =
            Self(std::env::temp_dir().join(format!("dtr-install-{}", uuid::Uuid::new_v4())));
        fixture.write("gameinfo.gi", b"GameInfo");
        fixture
    }

    fn game(&self) -> PathBuf {
        self.0.join("cs2/game/csgo")
    }
    fn local(&self) -> PathBuf {
        self.0.join("local")
    }
    fn write(&self, path: &str, bytes: &[u8]) {
        let target = self.game().join(path);
        fs::create_dir_all(target.parent().unwrap()).unwrap();
        fs::write(target, bytes).unwrap();
    }
    fn install(&self, version: &str) -> CommandResult<PlaybackInstallResultDto> {
        install_package_bytes(
            &self.local(),
            self.game().to_str().unwrap(),
            &package_bytes(version),
            version,
        )
    }
    fn snapshot(&self) -> BTreeMap<String, String> {
        collect_normal_files(&self.game(), MAX_ZIP_ENTRIES)
            .unwrap()
            .into_iter()
            .map(|path| {
                (
                    normalized_receipt_path(
                        &path.strip_prefix(self.game()).unwrap().to_string_lossy(),
                    ),
                    sha256_hex(&fs::read(path).unwrap()),
                )
            })
            .collect()
    }
}

impl Drop for InstallFixture {
    fn drop(&mut self) {
        assert_eq!(self.0.parent(), Some(std::env::temp_dir().as_path()));
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn package_bytes(version: &str) -> Vec<u8> {
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let options = zip::write::SimpleFileOptions::default();
    let files = REQUIRED_RECEIPT_PATHS
        .iter()
        .chain(["addons/dtr-hider/map_whitelist.json"].iter())
        .map(|path| {
            let content = format!("{version}:{path}").into_bytes();
            zip.start_file(*path, options).unwrap();
            zip.write_all(&content).unwrap();
            ReceiptFileWire {
                path: path.to_string(),
                component: receipt_component(path).unwrap().to_string(),
                size: content.len() as u64,
                sha256: sha256_hex(&content),
            }
        })
        .collect();
    let receipt = InstallReceiptWire {
        schema_version: 1,
        product: "CS2 DemoTracer Playback Bundle".to_string(),
        bundle_version: version.to_string(),
        git_commit: None,
        platform: "windows-x64".to_string(),
        compatibility: embedded_playback_contract().unwrap(),
        files,
    };
    zip.start_file(INSTALL_RECEIPT_RELATIVE_PATH, options)
        .unwrap();
    zip.write_all(&serde_json::to_vec(&receipt).unwrap())
        .unwrap();
    zip.finish().unwrap().into_inner()
}

const LEGACY_RUNTIME_FILES: &[&str] = &[
    "addons/BotController/bin/win64/BotController.dll",
    "addons/metamod/BotController.vdf",
    "addons/counterstrikesharp/plugins/BotControllerImpl/BotControllerImpl.dll",
    "addons/counterstrikesharp/shared/BotControllerApi/BotControllerApi.dll",
    "addons/BotHider/bin/win64/BotHider.dll",
    "addons/metamod/BotHider.vdf",
    "addons/counterstrikesharp/plugins/BotHiderImpl/BotHiderImpl.dll",
    "addons/counterstrikesharp/shared/DemoTracerBotHiderApi/DemoTracerBotHiderApi.dll",
];

fn seed_legacy_runtime(fixture: &InstallFixture) {
    let files = LEGACY_RUNTIME_FILES
        .iter()
        .map(|path| {
            fixture.write(path, b"old bundled runtime");
            ReceiptFileWire {
                path: path.to_string(),
                component: "legacy".to_string(),
                size: 19,
                sha256: sha256_hex(b"old bundled runtime"),
            }
        })
        .collect();
    let mut compatibility = embedded_playback_contract().unwrap();
    compatibility.bot_controller.native_library.clear();
    compatibility.bot_hider.native_library.clear();
    let receipt = InstallReceiptWire {
        schema_version: 1,
        product: "CS2 DemoTracer Playback Bundle".to_string(),
        bundle_version: "1.5.0".to_string(),
        git_commit: None,
        platform: "windows-x64".to_string(),
        compatibility,
        files,
    };
    fixture.write(
        INSTALL_RECEIPT_RELATIVE_PATH,
        &serde_json::to_vec(&receipt).unwrap(),
    );
}

#[test]
fn corrupt_installed_receipt_does_not_turn_an_upgrade_into_a_fresh_install() {
    let fixture = InstallFixture::new();
    seed_legacy_runtime(&fixture);
    fixture.write(INSTALL_RECEIPT_RELATIVE_PATH, b"{broken receipt");
    let original = fixture.snapshot();

    let error = fixture.install("1.5.0").unwrap_err();

    assert_eq!(error.code, "playback_receipt_invalid");
    assert_eq!(fixture.snapshot(), original);
}

#[test]
fn pre_v13_installed_receipt_can_be_detected_and_upgraded() {
    let fixture = InstallFixture::new();
    seed_legacy_runtime(&fixture);
    let receipt_path = fixture.game().join(INSTALL_RECEIPT_RELATIVE_PATH);
    let mut old: serde_json::Value =
        serde_json::from_slice(&fs::read(&receipt_path).unwrap()).unwrap();
    let compatibility = old["compatibility"].as_object_mut().unwrap();
    // Released 1.5.x receipts predate the archive/record version split.
    compatibility.remove("dtr_record_writer");
    compatibility.remove("dtr_record_reader");
    compatibility.insert("manifest_abi".into(), serde_json::json!(19));
    compatibility.insert("dtr_writer".into(), serde_json::json!(12));
    compatibility.insert(
        "dtr_reader".into(),
        serde_json::json!({"min": 12, "max": 12}),
    );
    fixture.write(
        INSTALL_RECEIPT_RELATIVE_PATH,
        &serde_json::to_vec(&old).unwrap(),
    );
    fixture.write("addons/BotHider/bot_info.json", b"user identities");
    let original = fixture.snapshot();

    let previous = read_installed_receipt(&fixture.game()).unwrap().unwrap();
    assert_eq!(previous.bundle_version, "1.5.0");
    assert_eq!(
        local_playback_version(fixture.game().to_str())
            .unwrap()
            .as_deref(),
        Some("1.5.0")
    );
    assert_eq!(fixture.snapshot(), original);
    // Readable old ownership metadata is not a compatible incoming package.
    assert_eq!(
        validate_receipt_contract(&previous, "1.5.0")
            .unwrap_err()
            .code,
        "playback_receipt_contract_mismatch"
    );

    fixture.install(env!("CARGO_PKG_VERSION")).unwrap();
    let installed = read_installed_receipt(&fixture.game()).unwrap().unwrap();
    assert_eq!(installed.bundle_version, env!("CARGO_PKG_VERSION"));
    assert_eq!(
        installed.compatibility,
        embedded_playback_contract().unwrap()
    );
    for path in LEGACY_RUNTIME_FILES {
        assert!(!fixture.game().join(path).exists(), "{path}");
    }
    assert_eq!(
        fs::read(fixture.game().join("addons/dtr-hider/bot_info.json")).unwrap(),
        b"user identities"
    );
    assert_eq!(
        fs::read(fixture.game().join("addons/BotHider/bot_info.json")).unwrap(),
        b"user identities"
    );
}

#[test]
fn renamed_runtime_preserves_upstream_without_a_dtr_receipt() {
    let fixture = InstallFixture::new();
    for path in LEGACY_RUNTIME_FILES {
        fixture.write(path, b"upstream runtime");
    }
    fixture.install("1.5.0").unwrap();
    for path in LEGACY_RUNTIME_FILES {
        assert_eq!(
            fs::read(fixture.game().join(path)).unwrap(),
            b"upstream runtime"
        );
    }
}

#[test]
fn renamed_runtime_migrates_receipt_owned_code_and_user_data() {
    let fixture = InstallFixture::new();
    seed_legacy_runtime(&fixture);
    let data = [
        (
            "addons/BotHider/bot_info.json",
            "addons/dtr-hider/bot_info.json",
        ),
        (
            "addons/BotHider/map_whitelist.json",
            "addons/dtr-hider/map_whitelist.json",
        ),
        (
            "addons/counterstrikesharp/plugins/BotControllerImpl/recordings/user.json",
            "addons/counterstrikesharp/plugins/DtrController/recordings/user.json",
        ),
    ];
    for (old, _) in data {
        fixture.write(old, b"user data");
    }
    fixture.install("1.5.0").unwrap();
    for path in LEGACY_RUNTIME_FILES {
        assert!(!fixture.game().join(path).exists(), "{path}");
    }
    for (old, new) in data {
        assert_eq!(fs::read(fixture.game().join(old)).unwrap(), b"user data");
        assert_eq!(fs::read(fixture.game().join(new)).unwrap(), b"user data");
    }
}

#[test]
fn renamed_runtime_keeps_dependencies_of_an_externally_replaced_provider() {
    let fixture = InstallFixture::new();
    seed_legacy_runtime(&fixture);
    fixture.write(LEGACY_RUNTIME_FILES[4], b"new upstream native");
    fixture.write("addons/BotHider/bot_info.json", b"external config");
    fixture.write(
        "addons/dtr-hider/map_whitelist.json",
        b"existing DTR config",
    );
    fixture.install("1.5.0").unwrap();
    for path in &LEGACY_RUNTIME_FILES[4..] {
        assert!(fixture.game().join(path).is_file());
    }
    assert!(!fixture
        .game()
        .join("addons/dtr-hider/bot_info.json")
        .exists());
    assert_eq!(
        fs::read(fixture.game().join("addons/dtr-hider/map_whitelist.json")).unwrap(),
        b"existing DTR config"
    );
}

#[test]
fn provider_migration_preserves_user_data_and_unrelated_code() {
    let fixture = InstallFixture::new();
    fixture.install("1.2.1").unwrap();
    let retired = [
        "addons/counterstrikesharp/plugins/DtrController/DtrController.dll",
        "addons/counterstrikesharp/shared/DtrControllerApi/DtrControllerApi.dll",
    ];
    let mut previous = read_installed_receipt(&fixture.game()).unwrap().unwrap();
    previous.compatibility.bot_controller.abi_major = 21;
    previous.compatibility.bot_controller.min_abi_minor = 44;
    for path in retired {
        fixture.write(path, b"retired SDK");
        previous.files.push(ReceiptFileWire {
            path: path.to_string(),
            component: "bot_controller".to_string(),
            size: 11,
            sha256: sha256_hex(b"retired SDK"),
        });
    }
    fixture.write(
        INSTALL_RECEIPT_RELATIVE_PATH,
        &serde_json::to_vec(&previous).unwrap(),
    );
    fixture.write(CONTROLLER, b"upstream controller");
    fixture.write(OLD_HIDER, b"old DTR hider");
    fixture.write(USER_CONFIG, b"user settings");
    fixture.write(RECORDING, b"user recording");
    fixture.write(
        "addons/counterstrikesharp/plugins/Unrelated/plugin.dll",
        b"unrelated",
    );
    fixture.install("1.2.2").unwrap();
    for path in retired {
        assert!(!fixture.game().join(path).exists());
    }
    assert!(!fixture.game().join(OLD_HIDER).exists());
    assert_ne!(
        fs::read(fixture.game().join(CONTROLLER)).unwrap(),
        b"upstream controller"
    );
    assert_eq!(
        fs::read(fixture.game().join(USER_CONFIG)).unwrap(),
        b"user settings"
    );
    assert_eq!(
        fs::read(fixture.game().join(RECORDING)).unwrap(),
        b"user recording"
    );
    assert_eq!(
        fs::read(
            fixture
                .game()
                .join("addons/counterstrikesharp/plugins/Unrelated/plugin.dll")
        )
        .unwrap(),
        b"unrelated"
    );
}

#[test]
fn install_excludes_another_writer_for_the_same_game_directory() {
    let fixture = InstallFixture::new();
    fixture.install("1.2.2").unwrap();
    let lock = lock_playback_installation(&fixture.game()).unwrap();
    assert_eq!(
        fixture.install("1.2.3").unwrap_err().code,
        "playback_install_busy"
    );
    drop(lock);
    fixture.install("1.2.3").unwrap();
}

#[test]
fn interrupted_apply_stops_without_restoring_and_reinstallation_completes() {
    let fixture = InstallFixture::new();
    fixture.install("1.2.2").unwrap();
    fixture.write(USER_CONFIG, b"user settings");
    fixture.write(RECORDING, b"user recording");
    let payload = fixture.0.join("payload");
    let bytes = package_bytes("1.2.3");
    let package = extract_and_validate_package(&bytes, &payload, "1.2.3").unwrap();
    let first = package.receipt.files[0].path.clone();
    let changed = fs::read(package.payload_root.join(&first)).unwrap();
    // Simulate an I/O failure after the package has passed validation.
    fs::remove_file(package.payload_root.join(&package.receipt.files[2].path)).unwrap();
    let paths = resolve_install_paths(&fixture.game()).unwrap();
    let error = apply_validated_package(&paths, package).unwrap_err();
    assert_eq!(error.code, "playback_install_incomplete");
    assert!(error.message.contains("Reinstall the bundle"));
    assert_eq!(fs::read(fixture.game().join(first)).unwrap(), changed);
    assert!(read_installed_receipt(&fixture.game()).unwrap().is_none());
    fixture.install("1.2.3").unwrap();
    assert_eq!(
        read_installed_receipt(&fixture.game())
            .unwrap()
            .unwrap()
            .bundle_version,
        "1.2.3"
    );
    assert_eq!(
        fs::read(fixture.game().join(USER_CONFIG)).unwrap(),
        b"user settings"
    );
    assert_eq!(
        fs::read(fixture.game().join(RECORDING)).unwrap(),
        b"user recording"
    );
    assert!(!fixture.local().join("playback-backups-v1").exists());
    assert!(!fixture.local().join("playback-installs-v1").exists());
}

#[test]
fn interrupted_legacy_upgrade_recovers_ownership_and_migrates_user_data() {
    let fixture = InstallFixture::new();
    seed_legacy_runtime(&fixture);
    fixture.write("addons/BotHider/map_whitelist.json", b"user whitelist");
    let package =
        extract_and_validate_package(&package_bytes("1.5.0"), &fixture.0.join("payload"), "1.5.0")
            .unwrap();
    fs::remove_file(package.payload_root.join(&package.receipt.files[2].path)).unwrap();
    let paths = resolve_install_paths(&fixture.game()).unwrap();
    assert_eq!(
        apply_validated_package(&paths, package).unwrap_err().code,
        "playback_install_incomplete"
    );
    assert!(read_installed_receipt(&fixture.game()).unwrap().is_none());
    fixture.install("1.5.0").unwrap();
    for path in LEGACY_RUNTIME_FILES {
        assert!(!fixture.game().join(path).exists(), "{path}");
    }
    assert_eq!(
        fs::read(fixture.game().join("addons/dtr-hider/map_whitelist.json")).unwrap(),
        b"user whitelist"
    );
}

#[test]
fn obsolete_install_journal_does_not_block_installation_or_get_rewritten() {
    let fixture = InstallFixture::new();
    let key = sha256_hex(normalized_receipt_path(&fixture.game().to_string_lossy()).as_bytes());
    let journal = fixture
        .local()
        .join("playback-installs-v1")
        .join(format!("{key}.json"));
    fs::create_dir_all(journal.parent().unwrap()).unwrap();
    fs::write(&journal, b"invalid obsolete state").unwrap();
    fixture.install("1.2.3").unwrap();
    assert_eq!(fs::read(journal).unwrap(), b"invalid obsolete state");
    assert!(!fixture.local().join("playback-backups-v1").exists());
}

#[test]
fn unsafe_install_target_is_rejected_before_changing_existing_files() {
    let fixture = InstallFixture::new();
    fixture.install("1.2.2").unwrap();
    fs::remove_file(fixture.game().join(CONTROLLER)).unwrap();
    fs::create_dir(fixture.game().join(CONTROLLER)).unwrap();
    let original = fixture.snapshot();
    assert_eq!(
        fixture.install("1.2.3").unwrap_err().code,
        "playback_target_unsafe"
    );
    assert_eq!(fixture.snapshot(), original);
}

#[test]
fn install_rejects_changed_event_semantics_even_when_tick_size_and_abi_match() {
    let fixture = InstallFixture::new();
    let bytes = package_bytes("1.2.2");
    let package =
        extract_and_validate_package(&bytes, &fixture.0.join("payload"), "1.2.2").unwrap();
    let mut receipt = package.receipt;
    receipt.compatibility.bot_controller.replay_tick_event_tail = "drop_events".to_string();
    assert_eq!(
        validate_receipt_contract(&receipt, "1.2.2")
            .unwrap_err()
            .code,
        "playback_receipt_contract_mismatch"
    );
    // Old receipts remain readable for migration, while missing new fields
    // cannot pass this build's compatibility check.
    let mut old = serde_json::to_value(&receipt).unwrap();
    let controller = old["compatibility"]["bot_controller"]
        .as_object_mut()
        .unwrap();
    for key in [
        "movement_intent_version",
        "replay_tick_bytes",
        "replay_tick_event_tail",
    ] {
        controller.remove(key);
    }
    let old: InstallReceiptWire = serde_json::from_value(old).unwrap();
    assert!(validate_receipt_contract(&old, "1.2.2").is_err());
}

#[test]
fn package_receipts_require_matching_playback_contracts() {
    let fixture = InstallFixture::new();
    let package =
        extract_and_validate_package(&package_bytes("1.2.2"), &fixture.0.join("payload"), "1.2.2")
            .unwrap();
    let receipt = package.receipt;
    assert!(receipt_contract_errors(&receipt).is_empty());
    assert!(validate_receipt_contract(&receipt, "1.2.2").is_ok());

    let mut newer_native = receipt.clone();
    newer_native.compatibility.bot_controller.min_abi_minor += 1;
    let mut newer_reader = receipt.clone();
    newer_reader.compatibility.dtr_reader.max += 1;
    let mut old_inventory_reader = receipt.clone();
    old_inventory_reader.compatibility.inventory_plan_reader = None;
    let mut changed_hider = receipt.clone();
    changed_hider.compatibility.bot_hider.native_abi += 1;
    let mut changed_layout = receipt.clone();
    changed_layout.compatibility.bot_hider.native_slot_bytes += 1;
    let mut changed_codec = receipt.clone();
    changed_codec.compatibility.dtr_section_writer_codec = "unsupported".to_string();
    let mut newer_css = receipt;
    newer_css.compatibility.counterstrikesharp.minimum_version = "99.0.0".to_string();
    for changed in [
        newer_native,
        newer_reader,
        old_inventory_reader,
        newer_css,
        changed_hider,
        changed_layout,
        changed_codec,
    ] {
        assert!(!receipt_contract_errors(&changed).is_empty());
        assert!(validate_receipt_contract(&changed, "1.2.2").is_err());
    }

    // Older desktop builds discarded these declarations when saving receipts.
    // Keep those receipts readable for migration, but do not certify them.
    let mut legacy = serde_json::to_value(
        extract_and_validate_package(&package_bytes("1.2.2"), &fixture.0.join("legacy"), "1.2.2")
            .unwrap()
            .receipt,
    )
    .unwrap();
    for field in [
        "native_abi",
        "native_slot_bytes",
        "native_provider_version",
        "managed_provider_version",
    ] {
        legacy["compatibility"]["bot_hider"]
            .as_object_mut()
            .unwrap()
            .remove(field);
    }
    let legacy: InstallReceiptWire = serde_json::from_value(legacy).unwrap();
    assert!(validate_receipt_contract(&legacy, "1.2.2").is_err());
}
