/*---------------------------------------------------------------------------------------------
 * Copyright (c) 2026 unicbm. All rights reserved.
 * Licensed under the GNU Affero General Public License v3.0 only.
 * See LICENSE in the project root for license information.
 *--------------------------------------------------------------------------------------------*/

import { invoke } from "@tauri-apps/api/core";
import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, type Dispatch, type SetStateAction } from "react";
import type { CustomCssProfile, ThemeCustomization } from "../appearance";
import type { BackgroundCrop } from "../workspaceBackground";
import { parseCommandError } from "../appSupport";
import {
  createGuiPreferences,
  normalizeGuiPreferences,
  type GuiPreferencesV1,
} from "../guiPreferences";
import type { CommandErrorDto, Language, Theme } from "../types";

interface GuiPreferencesPersistenceOptions {
  language: Language;
  setLanguage: Dispatch<SetStateAction<Language>>;
  theme: Theme;
  setTheme: Dispatch<SetStateAction<Theme>>;
  uiFontSize: number;
  setUiFontSize: Dispatch<SetStateAction<number>>;
  sidebarCollapsed: boolean;
  setSidebarCollapsed: Dispatch<SetStateAction<boolean>>;
  backgroundCrop: BackgroundCrop;
  setBackgroundCrop: Dispatch<SetStateAction<BackgroundCrop>>;
  themeCustomization: ThemeCustomization;
  setThemeCustomization: Dispatch<SetStateAction<ThemeCustomization>>;
  customCssProfiles: CustomCssProfile[];
  setCustomCssProfiles: Dispatch<SetStateAction<CustomCssProfile[]>>;
  activeCustomCssProfileId: string | null;
  setActiveCustomCssProfileId: Dispatch<SetStateAction<string | null>>;
  onError: (error: CommandErrorDto) => void;
}

export function useGuiPreferencesPersistence({
  language,
  setLanguage,
  theme,
  setTheme,
  uiFontSize,
  setUiFontSize,
  sidebarCollapsed,
  setSidebarCollapsed,
  backgroundCrop,
  setBackgroundCrop,
  themeCustomization,
  setThemeCustomization,
  customCssProfiles,
  setCustomCssProfiles,
  activeCustomCssProfileId,
  setActiveCustomCssProfileId,
  onError,
}: GuiPreferencesPersistenceOptions) {
  const values = useMemo(() => ({
    language, theme, uiFontSize, sidebarCollapsed, backgroundCrop, themeCustomization,
    customCssProfiles, activeCustomCssProfileId,
  }), [language, theme, uiFontSize, sidebarCollapsed, backgroundCrop, themeCustomization,
    customCssProfiles, activeCustomCssProfileId]);
  const latest = useRef(values);
  const dirty = useRef(new Set<keyof typeof values>());
  const loading = useRef<Promise<void>>(Promise.resolve());
  const ready = useRef(false);
  const timer = useRef<number | undefined>(undefined);
  const queue = useRef(Promise.resolve());
  const saved = useRef("");
  const flush = useCallback(async () => {
    if (!("__TAURI_INTERNALS__" in window)) return;
    await loading.current;
    window.clearTimeout(timer.current);
    const preferences = createGuiPreferences(latest.current);
    const serialized = JSON.stringify(preferences);
    const write = queue.current.catch(() => undefined).then(async () => {
      if (saved.current === serialized) return;
      await invoke<void>("save_gui_preferences", { preferences });
      saved.current = serialized;
    });
    queue.current = write;
    await write;
  }, []);

  useLayoutEffect(() => {
    for (const key of Object.keys(values) as (keyof typeof values)[]) {
      if (values[key] !== latest.current[key]) dirty.current.add(key);
    }
    latest.current = values;
    if (ready.current) {
      timer.current = window.setTimeout(() => { void flush().catch(reason => onError(parseCommandError(reason))); }, 120);
    }
    return () => window.clearTimeout(timer.current);
  }, [values, flush, onError]);

  useEffect(() => {
    if (!("__TAURI_INTERNALS__" in window)) return;
    let disposed = false;
    loading.current = (async () => {
      let missing = false;
      try {
        const stored = await invoke<GuiPreferencesV1 | null>("load_gui_preferences");
        if (disposed) return;
        if (!stored) {
          missing = true;
          return;
        }
        const preferences = normalizeGuiPreferences(stored);
        if (!preferences) {
          onError({ code: "gui_preferences_invalid", message: "The saved GUI preferences use an unsupported format." });
          return;
        }
        const merged = { language: preferences.language, ...preferences.appearance };
        const retainEdit = <K extends keyof typeof merged>(key: K) => { merged[key] = latest.current[key]; };
        dirty.current.forEach(retainEdit);
        latest.current = merged;
        saved.current = JSON.stringify(preferences);
        setLanguage(merged.language);
        setTheme(merged.theme);
        setUiFontSize(merged.uiFontSize);
        setSidebarCollapsed(merged.sidebarCollapsed);
        setBackgroundCrop(merged.backgroundCrop);
        setThemeCustomization(merged.themeCustomization);
        setCustomCssProfiles(merged.customCssProfiles);
        setActiveCustomCssProfileId(merged.activeCustomCssProfileId);
      } catch (reason) {
        if (!disposed) onError(parseCommandError(reason));
      } finally {
        if (!disposed) {
          ready.current = true;
          if (missing || dirty.current.size) void flush().catch(reason => onError(parseCommandError(reason)));
          else if (!saved.current) saved.current = JSON.stringify(createGuiPreferences(latest.current));
        }
      }
    })();
    return () => { disposed = true; ready.current = false; };
  }, [flush, onError, setLanguage, setTheme, setUiFontSize, setSidebarCollapsed, setBackgroundCrop,
    setThemeCustomization, setCustomCssProfiles, setActiveCustomCssProfileId]);
  return flush;
}
