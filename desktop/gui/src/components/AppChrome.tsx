/*---------------------------------------------------------------------------------------------
 * Copyright (c) 2026 unicbm. All rights reserved.
 * Licensed under the GNU Affero General Public License v3.0 only.
 * See LICENSE in the project root for license information.
 *--------------------------------------------------------------------------------------------*/

import { getCurrentWindow } from "@tauri-apps/api/window";
import { useEffect, useState } from "react";
import {
  ArrowIcon,
  CloseIcon,
  FolderIcon,
  GithubIcon,
  LibraryIcon,
  MaximizeIcon,
  MinimizeIcon,
  NoteIcon,
  ImportIcon,
  TraceMark,
  AnalysisIcon,
  RestoreIcon,
  MenuIcon,
  SlidersIcon,
  ToolsIcon,
} from "../icons";
import type { TextDictionary } from "../i18n";

interface AppChromeProps {
  words: TextDictionary;
  appVersion: string;
  collapsed: boolean;
  canOpenReplay: boolean;
  onOpenReplay: () => void;
  onToggleSidebar: () => void;
  onOpenGithub: () => void;
  onRequestClose: () => void;
}

interface AppSidebarProps {
  words: TextDictionary;
  busy: boolean;
  batchRunning: boolean;
  importActive: boolean;
  libraryActive: boolean;
  analysisActive: boolean;
  analysisAvailable: boolean;
  toolsActive: boolean;
  logsActive: boolean;
  settingsActive: boolean;
  updateAvailable: boolean;
  updateLabel: string;
  onOpenUpdate: () => void;
  onOpenImport: () => void;
  onOpenLibrary: () => void;
  onOpenAnalysis: () => void;
  onOpenTools: () => void;
  onOpenLogs: () => void;
  onOpenSettings: () => void;
}

export function AppChrome({
  words,
  appVersion,
  collapsed,
  canOpenReplay,
  onOpenReplay,
  onToggleSidebar,
  onOpenGithub,
  onRequestClose,
}: AppChromeProps) {
  const [maximized, setMaximized] = useState(false);

  useEffect(() => {
    if (!("__TAURI_INTERNALS__" in window)) return;
    const appWindow = getCurrentWindow();
    let disposed = false;
    let unlisten: (() => void) | undefined;
    const syncMaximized = () => {
      void appWindow.isMaximized().then((value) => {
        if (!disposed) setMaximized(value);
      }).catch(() => undefined);
    };
    syncMaximized();
    void appWindow.onResized(syncMaximized).then((stop) => {
      if (disposed) stop();
      else unlisten = stop;
    });
    return () => {
      disposed = true;
      unlisten?.();
    };
  }, []);

  const minimizeWindow = () => {
    if ("__TAURI_INTERNALS__" in window) void getCurrentWindow().minimize().catch(() => undefined);
  };

  const toggleMaximizeWindow = () => {
    if (!("__TAURI_INTERNALS__" in window)) return;
    const appWindow = getCurrentWindow();
    void appWindow.toggleMaximize()
      .then(() => appWindow.isMaximized())
      .then(setMaximized)
      .catch(() => undefined);
  };

  return (
    <header className="app-chrome">
      <div className="application-toolbar">
        <button type="button" className="titlebar-utility sidebar-collapse-button"
          onClick={onToggleSidebar} aria-controls="app-sidebar-navigation" aria-expanded={!collapsed}
          title={collapsed ? words.showNavLabels : words.hideNavLabels} aria-label={collapsed ? words.showNavLabels : words.hideNavLabels}>
          <MenuIcon size={17} />
        </button>
        <div className="product-lockup" data-tauri-drag-region="deep">
          <TraceMark size={23} /><strong>DemoTracer</strong><span>v{appVersion}</span>
        </div>
        <div className="titlebar-drag-surface" data-tauri-drag-region />
        <div className="titlebar-utilities" role="group" aria-label={words.mainNavigation}>
          <button className="titlebar-utility titlebar-open-replay" type="button" onClick={onOpenReplay}
            disabled={!canOpenReplay} aria-keyshortcuts="Control+Shift+o" title={`${words.openReplayFile} (Ctrl+Shift+O)`}>
            <FolderIcon size={16} />{words.openReplayFile}
          </button>
          <button className="titlebar-utility" type="button" onClick={onOpenGithub} aria-label="GitHub" title="GitHub">
            <GithubIcon size={18} />
          </button>
        </div>
        <div className="window-controls" role="group" aria-label={words.windowControls}>
          <button className="window-control" type="button" onClick={minimizeWindow} aria-label={words.minimizeWindow} title={words.minimizeWindow}>
            <MinimizeIcon />
          </button>
          <button className="window-control" type="button" onClick={toggleMaximizeWindow} aria-label={maximized ? words.restoreWindow : words.maximizeWindow} title={maximized ? words.restoreWindow : words.maximizeWindow}>
            {maximized ? <RestoreIcon /> : <MaximizeIcon />}
          </button>
          <button className="window-control window-close-control" type="button" onClick={onRequestClose} aria-label={words.closeWindow} title={words.closeWindow}>
            <CloseIcon size={16} />
          </button>
        </div>
      </div>
    </header>
  );
}

export function AppSidebar({
  words,
  busy,
  batchRunning,
  importActive,
  libraryActive,
  analysisActive,
  analysisAvailable,
  toolsActive,
  logsActive,
  settingsActive,
  updateAvailable,
  updateLabel,
  onOpenUpdate,
  onOpenImport,
  onOpenLibrary,
  onOpenAnalysis,
  onOpenTools,
  onOpenLogs,
  onOpenSettings,
}: AppSidebarProps) {
  const itemClass = (active: boolean) => `sidebar-nav-item${active ? " is-active" : ""}`;
  return (
    <aside className="app-sidebar" aria-label={words.mainNavigation}>
      <div className="sidebar-quick-actions">
        <button
          className={`${itemClass(importActive)} sidebar-import-button`}
          type="button"
          disabled={busy && !batchRunning}
          aria-keyshortcuts="Control+o"
          title={words.navImport + " (Ctrl+O)"}
          onClick={onOpenImport}
          aria-current={importActive ? "page" : undefined}
          aria-label={words.navImport}
        >
          <ImportIcon />
          <span>{words.navImportShort}</span>
        </button>
      </div>
      <nav id="app-sidebar-navigation" className="sidebar-navigation" aria-label={words.mainNavigation}>
        <button className={itemClass(libraryActive)} type="button" onClick={onOpenLibrary} aria-current={libraryActive ? "page" : undefined} aria-label={words.navLibrary} title={words.navLibrary}>
          <LibraryIcon size={17} />
          <span>{words.navLibrary}</span>
        </button>
        <button className={itemClass(analysisActive)} type="button" disabled={!analysisAvailable} onClick={onOpenAnalysis} aria-current={analysisActive ? "page" : undefined} aria-label={words.navAnalysis} title={analysisAvailable ? words.navAnalysis : words.navAnalysisUnavailable}>
          <AnalysisIcon size={21} />
          <span>{words.navAnalysis}</span>
        </button>
        <button className={itemClass(toolsActive)} type="button" onClick={onOpenTools} aria-current={toolsActive ? "page" : undefined} aria-label={words.navTools} title={words.navTools}>
          <ToolsIcon size={17} />
          <span>{words.navTools}</span>
        </button>
        <button className={itemClass(logsActive)} type="button" onClick={onOpenLogs} aria-current={logsActive ? "page" : undefined} aria-label={words.navLogs} title={words.navLogs}>
          <NoteIcon size={17} />
          <span>{words.navLogs}</span>
        </button>

      </nav>

      {updateAvailable ? (
        <button className="sidebar-nav-item sidebar-update-action" type="button" disabled={busy} onClick={onOpenUpdate} aria-label={updateLabel} title={updateLabel}>
          <ArrowIcon size={17} aria-hidden="true" />
          <span>{words.settingsNavUpdates}</span>
        </button>
      ) : null}
      <div className="sidebar-footer">
        <button
          className={itemClass(settingsActive)}
          type="button"
          onClick={onOpenSettings}
          aria-current={settingsActive ? "page" : undefined}
          aria-label={words.navSettings}
          title={words.navSettings}
        >
          <SlidersIcon size={17} />
          <span>{words.navSettings}</span>
        </button>
      </div>
    </aside>
  );
}
