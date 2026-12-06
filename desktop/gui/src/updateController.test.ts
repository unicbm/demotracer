/*---------------------------------------------------------------------------------------------
 * Copyright (c) 2026 unicbm. All rights reserved.
 * Licensed under the GNU Affero General Public License v3.0 only.
 * See LICENSE in the project root for license information.
 *--------------------------------------------------------------------------------------------*/

import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import ts from "typescript";
import * as prompts from "./updatePrompt.ts";

const metadata = JSON.parse(readFileSync(new URL("../package.json", import.meta.url), "utf8"));
const source = ts.transpileModule(readFileSync(new URL("./hooks/useUpdateController.ts", import.meta.url), "utf8"), {
  compilerOptions: { module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2022, esModuleInterop: true },
}).outputText;

function deferred<T>() {
  let resolve!: (value: T) => void;
  let reject!: (reason: unknown) => void;
  const promise = new Promise<T>((yes, no) => { resolve = yes; reject = no; });
  return { promise, resolve, reject };
}

// Run the production hook with controlled checks and effects, without a browser
// or live updater. Each test chooses when the independent promises finish.
function controller() {
  const gui = deferred<null>();
  const playback = deferred<unknown>();
  const installation = deferred<unknown>();
  const storage = new Map<string, string>([[prompts.PENDING_PLAYBACK_UPDATE_STORAGE_KEY, JSON.stringify({
    guiVersion: metadata.version, playbackVersion: metadata.version,
  })]]);
  const slots: { value?: unknown; deps?: unknown[] }[] = [];
  let index = 0;
  let dirty = true;
  let effects: (() => void)[] = [];
  let installs = 0;
  const mocks: Record<string, unknown> = {
    react: {
      useState(initial: unknown) {
        const at = index++;
        slots[at] ??= { value: typeof initial === "function" ? initial() : initial };
        return [slots[at].value, (next: unknown) => {
          const value = typeof next === "function" ? next(slots[at].value) : next;
          if (!Object.is(value, slots[at].value)) { slots[at].value = value; dirty = true; }
        }];
      },
      useRef(initial: unknown) { return slots[index++] ??= { value: undefined, current: initial } as typeof slots[number]; },
      useEffect(effect: () => void, deps: unknown[]) {
        const at = index++;
        const old = slots[at]?.deps;
        if (!old || deps.some((dep, i) => !Object.is(dep, old[i]))) {
          slots[at] = { deps };
          effects.push(effect);
        }
      },
      useEffectEvent: (fn: unknown) => fn,
    },
    "@tauri-apps/api/app": { getVersion: async () => metadata.version },
    "@tauri-apps/plugin-updater": { check: () => gui.promise },
    "@tauri-apps/plugin-process": { relaunch: async () => {} },
    "@tauri-apps/api/core": {
      Channel: class { onmessage = () => {}; },
      invoke(command: string) {
        if (command === "cancel_playback_download") return Promise.resolve();
        if (command === "playback_update_status") return playback.promise;
        if (command === "playback_release_status") return Promise.resolve({});
        if (command === "install_latest_playback_bundle") { installs++; return installation.promise; }
        throw new Error(`Unexpected command: ${command}`);
      },
    },
    "../../package.json": metadata,
    "../updatePrompt": prompts,
    "../i18n": { TEXT: { en: new Proxy({}, { get: () => "{version}" }) } },
    "../appSupport": {
      parseCommandError: (reason: unknown) => reason,
      playbackUpdateFailureStatus: () => ({ phase: "error" }),
      userFacingErrorMessage: () => "failed",
    },
  };
  const exports: Record<string, unknown> = {};
  new Function("require", "exports", "window", "navigator", "localStorage", source)(
    (name: string) => {
      assert.ok(name in mocks, `Unexpected import: ${name}`);
      return mocks[name];
    }, exports,
    { __TAURI_INTERNALS__: {}, addEventListener() {}, removeEventListener() {} },
    { onLine: true },
    { getItem: (key: string) => storage.get(key) ?? null, removeItem: (key: string) => storage.delete(key), setItem: (key: string, value: string) => storage.set(key, value) },
  );
  const hook = exports.useUpdateController as typeof import("./hooks/useUpdateController").useUpdateController;
  let current: ReturnType<typeof hook>;
  return {
    gui, playback, installation, storage,
    get installs() { return installs; },
    get current() { return current; },
    async flush() {
      for (let turn = 0; turn < 12; turn++) {
        if (dirty) {
          dirty = false; index = 0; effects = [];
          current = hook({ language: "en", cs2Path: "game", flushPreferences: async () => {} });
          for (const effect of effects) effect();
        }
        await new Promise(resolve => setImmediate(resolve));
      }
      assert.equal(dirty, false, "hook did not settle");
    },
  };
}

for (const playbackFirst of [true, false]) {
  test(`update continuation waits for both checks (Playback first: ${playbackFirst})`, async () => {
    const c = controller();
    await c.flush();
    const ready = { updateAvailable: true, latestVersion: metadata.version };
    if (playbackFirst) c.playback.resolve(ready); else c.gui.resolve(null);
    await c.flush();
    assert.equal(c.installs, 0);
    assert.ok(c.storage.has(prompts.PENDING_PLAYBACK_UPDATE_STORAGE_KEY));
    if (playbackFirst) c.gui.resolve(null); else c.playback.resolve(ready);
    await c.flush();
    assert.equal(c.installs, 1);
    assert.ok(c.storage.has(prompts.PENDING_PLAYBACK_UPDATE_STORAGE_KEY));
    c.installation.resolve({ version: metadata.version });
    await c.flush();
    assert.equal(c.storage.has(prompts.PENDING_PLAYBACK_UPDATE_STORAGE_KEY), false);
    assert.equal(c.installs, 1);
  });
}

test("failed continuation keeps the pending update without an automatic retry loop", async () => {
  const c = controller();
  c.gui.resolve(null);
  c.playback.resolve({ updateAvailable: true, latestVersion: metadata.version });
  await c.flush();
  c.installation.reject({ code: "cs2_running", message: "busy" });
  await c.flush();
  assert.equal(c.installs, 1);
  assert.ok(c.storage.has(prompts.PENDING_PLAYBACK_UPDATE_STORAGE_KEY));
  assert.equal(c.current.playbackInstallBlockedByCs2, true);
});

test("incomplete installation clears the installed status and stops", async () => {
  const c = controller();
  c.gui.resolve(null);
  c.playback.resolve({ updateAvailable: true, latestVersion: metadata.version });
  await c.flush();
  assert.notEqual(c.current.playbackRelease, null);
  c.installation.reject({ code: "playback_install_incomplete", message: "write failed" });
  await c.flush();
  assert.equal(c.current.playbackRelease, null);
  assert.equal(c.current.playbackReleaseError, "failed");
  assert.equal(c.installs, 1);
  assert.ok(c.storage.has(prompts.PENDING_PLAYBACK_UPDATE_STORAGE_KEY));
});


test("exit waits for the active playback worker before allowing shutdown", async () => {
  const c = controller();
  c.gui.resolve(null);
  c.playback.resolve({ updateAvailable: true, latestVersion: metadata.version });
  await c.flush();
  let exited = false;
  const closing = c.current.prepareExit().then(() => { exited = true; });
  await c.flush();
  assert.equal(exited, false);
  c.installation.reject({ code: "playback_update_canceled", message: "canceled" });
  await closing;
  assert.equal(exited, true);
  assert.equal(await c.current.installLatestPlaybackBundle(), false);
});
