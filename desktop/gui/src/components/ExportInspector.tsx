/*---------------------------------------------------------------------------------------------
 * Copyright (c) 2026 unicbm. All rights reserved.
 * Licensed under the GNU Affero General Public License v3.0 only.
 * See LICENSE in the project root for license information.
 *--------------------------------------------------------------------------------------------*/

import { Button } from "@mantine/core";
import { ArrowIcon, FolderIcon, ReplayIcon } from "../icons";
import type { TextDictionary } from "../i18n";
import type { ConverterSettings, SideChoice } from "../types";
import { SwitchControl } from "./SwitchControl";

interface ExportInspectorProps {
  words: TextDictionary;
  settings: ConverterSettings;
  selectedRoundCount: number;
  outputDir: string;
  outputRoot: string;
  disabled: boolean;
  onChange: (patch: Partial<ConverterSettings>) => void;
  onRestoreDefaults: () => void;
  onChooseOutput: () => void;
  onConvert: () => void;
}

export function ExportInspector({
  words,
  settings,
  selectedRoundCount,
  outputDir,
  outputRoot,
  disabled,
  onChange,
  onRestoreDefaults,
  onChooseOutput,
  onConvert,
}: ExportInspectorProps) {
  const sideOptions: Array<{ value: SideChoice; label: string }> = [
    { value: "both", label: words.both },
    { value: "t", label: words.t },
    { value: "ct", label: words.ct },
  ];
  const canConvert = selectedRoundCount > 0 && Boolean(outputDir) && !disabled;
  const target = outputRoot || outputDir;
  const basename = Math.max(target.lastIndexOf("\\"), target.lastIndexOf("/")) + 1;

  return (
    <aside className="export-inspector is-docked" aria-labelledby="export-inspector-title">
      <header className="inspector-header">
        <h2 id="export-inspector-title">{words.inspectorTitle}</h2>
        <button type="button" className="text-button" onClick={onRestoreDefaults} disabled={disabled}
          aria-label={words.restoreDefaults} title={words.restoreDefaults}>
          <ReplayIcon size={15} /><span>{words.restoreDefaults}</span>
        </button>
      </header>

      <fieldset className="inspector-controls" disabled={disabled}>
        <div className="inspector-body">
          <section className="inspector-section">
            <h3>{words.playback}</h3>
            <div className="field-group">
              <span className="field-label">{words.side}</span>
              <div className="segmented-control" role="group" aria-label={words.side}>
                {sideOptions.map(({ value, label }) => (
                  <button
                    className={settings.side === value ? "is-selected" : ""}
                    type="button"
                    aria-pressed={settings.side === value}
                    key={value}
                    onClick={() => onChange({ side: value })}
                  >
                    {label}
                  </button>
                ))}
              </div>
            </div>

            <div className="field-group playback-range-control">
              <span className="field-label">{words.playbackRange}</span>
              <div className="segmented-control" role="group" aria-label={words.playbackRange}>
                <button
                  className={!settings.fullRound ? "is-selected" : ""}
                  type="button"
                  aria-pressed={!settings.fullRound}
                  onClick={() => onChange({ fullRound: false })}
                >
                  {words.cutBeforePlant}
                </button>
                <button
                  className={settings.fullRound ? "is-selected" : ""}
                  type="button"
                  aria-pressed={settings.fullRound}
                  onClick={() => onChange({ fullRound: true })}
                >
                  {words.fullRoundLabel}
                </button>
              </div>
            </div>
            {!settings.fullRound ? (
              <p className="inspector-field-help">
                {words.cutBeforePlantHelp}
              </p>
            ) : null}
          </section>

          <section className="inspector-section">
            <h3>{words.media}</h3>
            <div className="setting-line">
              <label htmlFor="dtr-export-voice"><strong>{words.exportVoice}</strong></label>
              <SwitchControl id="dtr-export-voice" checked={settings.exportVoice} label={words.exportVoice} onChange={(exportVoice) => onChange({ exportVoice })} />
              <p className="inspector-field-help">{words.voiceHelp}</p>
            </div>
            <div className="setting-line">
              <label htmlFor="dtr-export-cosmetics">
                <strong>{words.exportCosmetics}</strong>
              </label>
              <SwitchControl
                id="dtr-export-cosmetics"
                checked={settings.exportCosmetics}
                label={words.exportCosmetics}
                onChange={(exportCosmetics) => onChange({ exportCosmetics })}
              />
            </div>
          </section>
        </div>

        <footer className="inspector-footer inspector-export-footer">
          <button className="inspector-output-path" type="button" onClick={onChooseOutput}
            title={target || words.chooseOutput} aria-label={outputDir ? words.changeOutput : words.chooseOutput}
            aria-describedby="dtr-output-target">
            <FolderIcon size={17} />
            <span>{words.outputTarget}</span>
            <strong>{outputDir ? words.changeOutput : words.chooseOutput}</strong>
            <code id="dtr-output-target">
              {target ? <><span>{target.slice(0, basename)}</span><bdi>{target.slice(basename)}</bdi></> : words.notSelected}
            </code>
          </button>
          <Button
            type="button"
            fullWidth
            size="md"
            color="var(--accent)"
            rightSection={<ArrowIcon size={16} />}
            disabled={!canConvert}
            loading={disabled}
            onClick={onConvert}
          >
            {disabled ? words.preparing : selectedRoundCount === 0 ? words.selectAtLeastOne
              : words.convertCount.replace("{count}", String(selectedRoundCount))}
          </Button>
        </footer>
      </fieldset>
    </aside>
  );
}
