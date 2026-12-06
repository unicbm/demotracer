# ---------------------------------------------------------------------------------------------
# Copyright (c) 2026 unicbm. All rights reserved.
# Licensed under the GNU Affero General Public License v3.0 only.
# See LICENSE in the project root for license information.
# ---------------------------------------------------------------------------------------------

param(
    [string]$Version = "",
    [string]$PlaybackVersion = ""
)

$ErrorActionPreference = "Stop"
$repoRoot = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)

. (Join-Path $PSScriptRoot "check-playback-contract.ps1") -PlaybackVersion $PlaybackVersion

$telemetryContract = (Read-Text "shared\contracts\telemetry-contract.v1.json") | ConvertFrom-Json
$desktopPackage = (Read-Text "desktop\gui\package.json") | ConvertFrom-Json
if ([string]::IsNullOrWhiteSpace($Version)) {
    $Version = [string]$desktopPackage.version
}
Assert-Equal "GUI license" ([string]$desktopPackage.license) "AGPL-3.0-only"
foreach ($manifest in @("desktop/converter/Cargo.toml", "desktop/gui/src-tauri/Cargo.toml")) {
    Assert-TextPresent $manifest '^license = "AGPL-3\.0-only"' "desktop license"
}
$null = Read-Text "desktop\gui\pnpm-lock.yaml"
$tauriConfig = (Read-Text "desktop\gui\src-tauri\tauri.conf.json") | ConvertFrom-Json
$tauriCapability = (Read-Text "desktop\gui\src-tauri\capabilities\default.json") | ConvertFrom-Json
$playbackSourceVersion = Read-RegexValue "server\plugins\DemoTracer\src\DemoTracer\Lifecycle\DemoTracerPlugin.cs" 'ModuleVersion\s*=>\s*"([^"]+)"' "DemoTracer module version"
if ([string]::IsNullOrWhiteSpace($PlaybackVersion)) {
    $PlaybackVersion = $playbackSourceVersion
}

$converterVersion = Read-RegexValue "desktop\converter\Cargo.toml" '(?ms)^\[package\]\s*.*?^version = "([^"]+)"' "converter version"
Assert-Equal "converter Cargo.lock" (Read-CargoPackageVersion "desktop\converter\Cargo.lock" "cs2-demotracer") $converterVersion
Assert-Equal "desktop converter dependency lock" (Read-CargoPackageVersion "desktop\gui\src-tauri\Cargo.lock" "cs2-demotracer") $converterVersion
$versionSources = [ordered]@{
    "desktop package.json" = [string]$desktopPackage.version
    "desktop Tauri Cargo.toml" = Read-RegexValue "desktop\gui\src-tauri\Cargo.toml" '(?ms)^\[package\]\s*.*?^version = "([^"]+)"' "desktop Tauri version"
    "desktop Tauri Cargo.lock" = Read-CargoPackageVersion "desktop\gui\src-tauri\Cargo.lock" "cs2-demotracer-gui"
    "desktop tauri.conf.json" = [string]$tauriConfig.version
}
foreach ($entry in $versionSources.GetEnumerator()) {
    Assert-Equal $entry.Key ([string]$entry.Value) $Version
}
Assert-Equal "telemetry product version" ([string]$telemetryContract.productVersion) $Version
Assert-Equal "DemoTracer ModuleVersion" $playbackSourceVersion $PlaybackVersion
Assert-Equal "aligned GUI and Playback release versions" $PlaybackVersion $Version
$releaseNotes = (Read-Text "tooling\release\release-notes.v$Version.json") | ConvertFrom-Json
if ([string]::IsNullOrWhiteSpace([string]$releaseNotes.zh) -or [string]::IsNullOrWhiteSpace([string]$releaseNotes.en)) {
    throw "localized release notes must contain non-empty zh and en text"
}
if ($releaseNotes.PSObject.Properties.Name -contains 'playback') {
    if ([string]::IsNullOrWhiteSpace([string]$releaseNotes.playback.zh) -or [string]::IsNullOrWhiteSpace([string]$releaseNotes.playback.en)) {
        throw "playback release notes must contain non-empty zh and en text"
    }
}
$null = Read-Text "tooling\release\github-release.v$Version.md"


Assert-Equal "inventory plan writer" (Read-RegexValue "desktop/converter/src/model/mod.rs" 'HIGH_FIDELITY_SCHEMA_VERSION:\s*u32\s*=\s*(\d+)' "metadata schema") ([string]$contract.inventory_plan_schema)
Assert-Equal "inventory plan Rust adapter" (Read-RegexValue "desktop/converter/src/rec_writer/mod.rs" 'metadata\.schema_version == (\d+)' "metadata adapter") ([string]$contract.inventory_plan_reader.min)
Assert-Equal "manifest ABI" (Read-RegexValue "desktop\converter\src\model\mod.rs" 'DEMOTRACER_ABI:\s*i32\s*=\s*(\d+)' "manifest ABI") ([string]$contract.manifest_abi)
Assert-Equal "DTR writer" (Read-RegexValue "desktop\converter\src\archive.rs" 'ARCHIVE_VERSION:\s*u32\s*=\s*(\d+)' "DTR writer") ([string]$contract.dtr_writer)
Assert-Equal "DTR Zstd level" (Read-RegexValue "desktop\converter\src\rec_writer\mod.rs" 'ZSTD_LEVEL:\s*i32\s*=\s*(\d+)' "Zstd level") ([string]$contract.dtr_section_zstd_level)
Assert-Equal "Converter clan tag limit" (Read-RegexValue "desktop\converter\src\model\mod.rs" 'MAX_CLAN_TAG_UTF8_BYTES:\s*usize\s*=\s*(\d+)' "Converter clan tag limit") ([string]$contract.bot_hider.clan_tag_max_utf8_bytes)

if (-not [bool]$tauriConfig.bundle.active -or @($tauriConfig.bundle.targets) -notcontains "nsis") {
    throw "desktop release bundling must target NSIS"
}
Assert-Equal "NSIS install mode" ([string]$tauriConfig.bundle.windows.nsis.installMode) "currentUser"
if (@($tauriCapability.permissions) -notcontains "process:default") {
    throw "desktop process permission is missing"
}
if (@($tauriCapability.permissions) -notcontains "updater:default") {
    throw "desktop updater permission is missing"
}
$updaterVersion = Read-RegexValue "desktop\gui\src-tauri\Cargo.toml" '^tauri-plugin-updater\s*=\s*"=(\d+\.\d+\.\d+)"' "pinned Tauri updater version"
Assert-Equal "desktop updater dependency" ([string]((Read-Text "desktop\gui\package.json") | ConvertFrom-Json).dependencies.'@tauri-apps/plugin-updater') $updaterVersion
Assert-Equal "Tauri updater lock version" (Read-CargoPackageVersion "desktop\gui\src-tauri\Cargo.lock" "tauri-plugin-updater") $updaterVersion
# The Tauri CLI rejects different major/minor versions before building NSIS.
$tauriPairs = @{
    "tauri" = "@tauri-apps/api"
    "tauri-plugin-process" = "@tauri-apps/plugin-process"
}
foreach ($pair in $tauriPairs.GetEnumerator()) {
    $rust = [version](Read-CargoPackageVersion "desktop\gui\src-tauri\Cargo.lock" $pair.Key)
    $js = [version]$desktopPackage.dependencies.($pair.Value)
    Assert-Equal "$($pair.Value) and $($pair.Key) major/minor" $js.ToString(2) $rust.ToString(2)
}
Assert-TextPresent "desktop\gui\src-tauri\Cargo.toml" '^minisign-verify\s*=\s*"=\d+\.\d+\.\d+"' "pinned playback signature verifier"
Assert-TextPresent "desktop\gui\src-tauri\tauri.conf.json" 'https://releases\.detr\.site/channels/stable/latest\.json' "stable updater endpoint"
Assert-Equal "updater install mode" ([string]$tauriConfig.plugins.updater.windows.installMode) "passive"
$updaterPublicKey = (Read-Text "tooling\release\updater-public-key.txt").Trim()
Assert-Equal "Tauri updater public key" ([string]$tauriConfig.plugins.updater.pubkey) $updaterPublicKey
Assert-TextPresent "tooling\scripts\package-converter.ps1" 'CertificateThumbprint' "Authenticode configuration"
Assert-TextPresent "tooling\scripts\package-converter.ps1" 'demotracer-gui-v\$Version' "GUI release asset name"
Assert-TextPresent "tooling\scripts\package-release.ps1" '\$cssSignatureName\s*=\s*"\$cssName\.sig"' "CSS updater signature"
Assert-TextPresent "tooling\scripts\package-release.ps1" 'playback\s*=\s*\$playbackManifest' "playback updater manifest"
Assert-TextPresent "tooling\scripts\package-release.ps1" '\$PlaybackVersion' "explicit Playback packaging version"
Assert-TextPresent "tooling\scripts\publish-r2.ps1" 'demotracer-css-v\$PlaybackVersion\.zip' "published CSS updater asset"
Assert-TextPresent "tooling\scripts\publish-r2.ps1" 'latest\.playback\.sha256' "published CSS hash verification"
if (-not (Test-Path -LiteralPath (Join-Path $repoRoot "tooling\scripts\publish-r2.ps1") -PathType Leaf)) {
    throw "R2 updater publisher is missing"
}

& (Join-Path $PSScriptRoot "check-first-party-headers.ps1") -RepoRoot $repoRoot

Write-Host "Release contract verified for GUI v$Version and Playback v$PlaybackVersion."
