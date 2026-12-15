/*---------------------------------------------------------------------------------------------
 * Copyright (c) 2026 unicbm. All rights reserved.
 * Licensed under the GNU Affero General Public License v3.0 only.
 * See LICENSE in the project root for license information.
 *--------------------------------------------------------------------------------------------*/

import { useId, useState, type ReactNode } from "react";
import { Tabs, Tooltip } from "@mantine/core";
import { CheckIcon, ChevronIcon, CopyIcon } from "../icons";
import type { TextDictionary } from "../i18n";
import type { ConversionSummary } from "../types";
import { SwitchControl, type SwitchControlProps } from "./SwitchControl";
import {
  buildPlaybackCommand,
  type PlaybackPresetOptions,
} from "../playbackCommand";
import type { CommandMode } from "./TaskViews";

interface PlaybackCommandBuilderProps {
  lastResult?: { time: string; message: string };
  words: TextDictionary;
  result: ConversionSummary;
  map: string;
  options: PlaybackPresetOptions;
  commandMode: CommandMode;
  sequenceDisabled?: boolean;
  retentionCommand?: string | null;
  /** Selected-round summary and stepper, shown between the mode switch and the options. */
  roundPanel?: ReactNode;
  copied: boolean;
  onOptionsChange: (patch: Partial<PlaybackPresetOptions>) => void;
  onCommandModeChange: (mode: CommandMode) => void;
  onCopy: (command: string) => void;
}

const PRESET_WEAPONS = 0x01;
const PRESET_COSMETICS = 0x02;
const PRESET_STEAM_IDENTITY = 0x04;
const PRESET_AVATAR = 0x08;
const PRESET_VOICE = 0x10;
const PRESET_PLAYOFF = 0x20;

function PlaybackOption({
  checked,
  disabled,
  label,
  description,
  onChange,
}: SwitchControlProps & { description?: string }) {
  const id = useId();
  return (
    <div className="playback-option">
      <label htmlFor={id}>
        {label}
        {description && <small>{description}</small>}
      </label>
      <SwitchControl id={id} checked={checked} disabled={disabled} label={label} onChange={onChange} />
    </div>
  );
}

export function PlaybackCommandBuilder({
  words,
  result,
  map,
  options,
  commandMode,
  sequenceDisabled = false,
  retentionCommand = null,
  lastResult,
  roundPanel = null,
  copied,
  onOptionsChange,
  onCommandModeChange,
  onCopy,
}: PlaybackCommandBuilderProps) {
  const [lastCopiedCommand, setLastCopiedCommand] = useState("");
  const copyCommand = (value: string) => {
    setLastCopiedCommand(value);
    onCopy(value);
  };
  const cosmeticsAvailable = result.cosmetics.files > 0;
  const voiceAvailable = result.voice.sidecars > 0;
  const effectiveCommandMode: CommandMode = sequenceDisabled && commandMode === "sequence" ? "round" : commandMode;
  const sequenceMode = effectiveCommandMode === "sequence";

  // Normalize dependencies here as well as in the handlers so stale or
  // manually edited localStorage can never produce an invalid preset.
  const cosmetics = cosmeticsAvailable && options.cosmetics;
  const weapons = options.weapons || cosmetics;
  const avatar = options.avatar;
  const steamIdentity = options.steamIdentity || avatar;
  const voice = voiceAvailable && options.voice;
  const playoff = sequenceMode && options.playoff;

  let mask = 0;
  if (weapons) mask |= PRESET_WEAPONS;
  if (cosmetics) mask |= PRESET_COSMETICS;
  if (steamIdentity) mask |= PRESET_STEAM_IDENTITY;
  if (avatar) mask |= PRESET_AVATAR;
  if (voice) mask |= PRESET_VOICE;
  if (playoff) mask |= PRESET_PLAYOFF;

  const goCommand = sequenceMode ? result.commands.goSequence : result.commands.goRound;
  const command = buildPlaybackCommand(goCommand, mask, options, retentionCommand);
  const commandCopied = copied && lastCopiedCommand === command;
  const effectiveFriendlyFire = options.friendlyFire === "on";

  return (
    <section className="playback-command-builder" aria-label={words.playDemoCommand}>
      <section className="playback-config" aria-label={words.playDemoMode}>
        {result.roundsExported > 1 && (
          <header className="playback-config-heading">
            <Tooltip label={words.sequenceUnavailable} disabled={!sequenceDisabled} position="top" withArrow>
              <Tabs
                value={effectiveCommandMode}
                variant="pills"
                radius="sm"
                color="blue"
                onChange={(value) => {
                  if (value === "sequence" || value === "round") onCommandModeChange(value);
                }}
              >
                <Tabs.List aria-label={words.playDemoMode}>
                  <Tabs.Tab value="sequence" disabled={sequenceDisabled}>{words.sequenceMode}</Tabs.Tab>
                  <Tabs.Tab value="round">{words.roundMode}</Tabs.Tab>
                </Tabs.List>
              </Tabs>
            </Tooltip>
          </header>
        )}
        {roundPanel}
      </section>

      <div className="playback-start">
        <button className="primary-button" type="button" onClick={() => copyCommand(command)} aria-live="polite">
          {commandCopied ? <CheckIcon size={16} /> : <CopyIcon size={16} />}
          {commandCopied ? words.copied : words.copyPlaybackCommand}
        </button>
        <p>{words.playbackStartHelp.replace("{map}", map)}</p>
      </div>
      <details className="playback-options-details">
        <summary>{words.playbackOptions}<ChevronIcon size={15} /></summary>
        <div className="playback-options" role="group" aria-label={words.playbackOptions}>
          <PlaybackOption
            checked={weapons}
            label={words.syncWeapons}
            description={words.syncWeaponsHelp}
            onChange={(checked) => onOptionsChange(checked
              ? { weapons: true }
              : { weapons: false, cosmetics: false })}
          />
          <PlaybackOption
            checked={steamIdentity}
            label={words.syncSteamIdentity}
            description={words.syncSteamIdentityHelp}
            onChange={(checked) => onOptionsChange(checked
              ? { steamIdentity: true }
              : { steamIdentity: false, avatar: false })}
          />
          {voiceAvailable ? <PlaybackOption checked={voice} label={words.syncVoice} description={words.syncVoiceHelp} onChange={(checked) => onOptionsChange({ voice: checked })} /> : null}
          {cosmeticsAvailable ? (
            <PlaybackOption
              checked={cosmetics}
              label={words.syncCosmetics}
              description={words.syncCosmeticsHelp}
              onChange={(checked) => onOptionsChange(checked
                ? { cosmetics: true, weapons: true }
                : { cosmetics: false })}
            />
          ) : null}
          <PlaybackOption
            checked={avatar}
            label={words.syncAvatar}
            description={words.syncAvatarHelp}
            onChange={(checked) => onOptionsChange(checked
              ? { avatar: true, steamIdentity: true }
              : { avatar: false })}
          />
          <PlaybackOption checked={playoff} disabled={!sequenceMode} label={words.playoffBeta} description={words.playoffHelp} onChange={(checked) => onOptionsChange({ playoff: checked })} />
          <PlaybackOption
            checked={effectiveFriendlyFire}
            label={words.friendlyFirePlayback}
            onChange={(checked) => onOptionsChange({ friendlyFire: checked ? "on" : "off" })}
          />
        </div>
      </details>
      <details className="playback-command-details">
        <summary>{words.playbackCommandDetails}<ChevronIcon size={15} /></summary>
        <code>{command}</code>
      </details>
      {lastResult && (
        <div className="playback-last-result" role="status">
          <small>{words.playbackLastResult} · {lastResult.time}</small>
          <span>{lastResult.message}</span>
        </div>
      )}
    </section>
  );
}
