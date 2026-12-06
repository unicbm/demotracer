/*---------------------------------------------------------------------------------------------
 * Copyright (c) 2026 unicbm. All rights reserved.
 * Licensed under the GNU Affero General Public License v3.0 only.
 * See LICENSE in the project root for license information.
 *--------------------------------------------------------------------------------------------*/

import { readFileSync } from "node:fs";
import { isDeepStrictEqual } from "node:util";

const config = JSON.parse(readFileSync(new URL("../src-tauri/tauri.conf.json", import.meta.url), "utf8"));
const packageJson = JSON.parse(readFileSync(new URL("../package.json", import.meta.url), "utf8"));
const releaseConfig = JSON.parse(readFileSync(new URL("../src-tauri/tauri.release.conf.json", import.meta.url), "utf8"));

if (config.productName !== "DemoTracer" || config.app?.windows?.[0]?.title !== "DemoTracer"
    || config.identifier !== "com.cs2demotracer.desktop") {
  throw new Error("Use DemoTracer branding without changing the persisted application identity");
}
if (config.bundle?.windows?.nsis?.template !== "windows/installer.nsi") {
  throw new Error("NSIS must retain the installer template with stable upgrade registry keys");
}
const template = readFileSync(new URL("../src-tauri/windows/installer.nsi", import.meta.url), "utf8");
if (!template.startsWith(`; Tauri CLI ${packageJson.devDependencies["@tauri-apps/cli"]} NSIS template`)
    || !template.includes('!define UNINSTKEY "Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\CS2 DemoTracer"')
    || !template.includes('!define MANUPRODUCTKEY "Software\\cs2demotracer\\CS2 DemoTracer"')) {
  throw new Error("Review the pinned NSIS template when updating Tauri; preserve legacy install/uninstall keys");
}

if (config.build?.beforeDevCommand !== "pnpm run dev:web") {
  throw new Error("tauri.conf.json must start Vite before the Tauri development application");
}
if (config.build?.devUrl !== "http://localhost:1420") {
  throw new Error("tauri.conf.json must load the canonical Vite development URL");
}
if (packageJson.scripts?.["dev:acceptance"] !== "tauri dev --release") {
  throw new Error("package.json must keep the real-backend GUI acceptance command");
}
if (packageJson.scripts?.dev !== "pnpm run dev:acceptance") {
  throw new Error("package.json dev command must use the GUI acceptance workflow");
}

const updater = config.plugins?.updater;
if (!updater || typeof updater !== "object") {
  throw new Error("tauri.conf.json must configure the signed desktop updater");
}
if (typeof updater.pubkey !== "string" || updater.pubkey.trim().length < 100) {
  throw new Error("tauri.conf.json updater public key is missing or truncated");
}
if (!Array.isArray(updater.endpoints)
    || updater.endpoints.length !== 1
    || updater.endpoints[0] !== "https://releases.detr.site/channels/stable/latest.json") {
  throw new Error("tauri.conf.json must use the canonical HTTPS stable update manifest");
}
if (updater.windows?.installMode !== "passive") {
  throw new Error("tauri.conf.json updater install mode must remain passive on Windows");
}
if (config.bundle?.active !== true || !config.bundle.targets?.includes("nsis")) {
  throw new Error("tauri.conf.json must build the supported NSIS installer");
}
if (config.build?.frontendDist !== "../dist"
    || Object.keys(config.bundle?.resources ?? {}).length
    || (config.bundle?.externalBin?.length ?? 0)) {
  throw new Error("NSIS must embed only the checked frontend, application and generated license notices");
}
const noticeFiles = ["DESKTOP_LICENSE.txt", "THIRD_PARTY_NOTICES.txt", "professional-identity-sources.jsonl"];
const noticeResources = Object.fromEntries(noticeFiles.map(name => [`../.generated/notices/${name}`, `licenses/${name}`]));
if (!isDeepStrictEqual(releaseConfig, { bundle: { resources: noticeResources } })
    || config.build?.beforeBuildCommand !== "pnpm run build:desktop"
    || packageJson.scripts?.["build:desktop"] !== "pnpm run build && node scripts/generate-third-party-notices.mjs"
    || packageJson.scripts?.["tauri:build"] !== "tauri build --bundles nsis --config src-tauri/tauri.release.conf.json") {
  throw new Error("NSIS release builds must generate and bundle third-party notices");
}
if (config.bundle?.windows?.nsis?.installMode !== "currentUser") {
  throw new Error("tauri.conf.json NSIS install mode must remain currentUser");
}
if (config.bundle?.windows?.nsis?.installerHooks !== "windows/installer-hooks.nsh") {
  throw new Error("tauri.conf.json must keep the Windows shortcut repair hook enabled");
}

console.log("Tauri development, NSIS, and signed stable updater configuration are valid.");
