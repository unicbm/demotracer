/*---------------------------------------------------------------------------------------------
 * Copyright (c) 2026 unicbm. All rights reserved.
 * Licensed under the GNU Affero General Public License v3.0 only.
 * See LICENSE in the project root for license information.
 *--------------------------------------------------------------------------------------------*/

import { useState, type ReactNode } from "react";
import { Group, SimpleGrid, Tabs, Text, Tooltip } from "@mantine/core";
import { CheckIcon, CopyIcon } from "../icons";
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
}: SwitchControlProps & { description: string }) {
  return (
    <Tooltip label={description} openDelay={450} position="top" withArrow>
      <Group justify="space-between" wrap="nowrap" gap="xs" px="xs" py={6} opacity={disabled ? 0.5 : 1}>
        <Text span size="sm" fw={600} c="var(--text-secondary)" truncate>{label}</Text>
        <SwitchControl checked={checked} disabled={disabled} label={label} onChange={onChange} />
      </Group>
    </Tooltip>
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
      <section className="playback-config" aria-labelledby="playback-config-title">
        <header className="playback-config-heading">
          <div className="sr-only">
            <strong id="playback-config-title">{words.playDemoMode}</strong>
          </div>
          {result.roundsExported > 1 ? (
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
          ) : null}
        </header>

        {roundPanel}

        <details className="playback-options-details">
          <summary>{words.playbackOptions}</summary>
        <SimpleGrid minColWidth={150} spacing="md" verticalSpacing="xs" p="sm" role="group" aria-label={words.playbackOptions}>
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
          <Group justify="space-between" wrap="nowrap" gap="xs" px="xs" py={4}>
            <Text span size="sm" fw={600} c="var(--text-secondary)">{words.friendlyFirePlayback}</Text>
            <SwitchControl
              checked={effectiveFriendlyFire}
              label={words.friendlyFirePlayback}
              onChange={(checked) => onOptionsChange({ friendlyFire: checked ? "on" : "off" })}
            />
          </Group>
        </SimpleGrid>
        </details>

      </section>

      <div className="playback-start">
        <div>
          <p>{words.playbackStartHelp.replace("{map}", map)}</p>
        </div>
        <button className="primary-button" type="button" onClick={() => copyCommand(command)}>
          {commandCopied ? <CheckIcon size={16} /> : <CopyIcon size={16} />}
          {commandCopied ? words.copied : words.copyPlaybackCommand}
        </button>
      </div>
      {lastResult && (
        <div className="playback-last-result" role="status">
          <small>{words.playbackLastResult} · {lastResult.time}</small>
          <span>{lastResult.message}</span>
        </div>
      )}
      <details className="playback-command-details">
        <summary>{words.playbackCommandDetails}</summary>
        <code>{command}</code>
      </details>
    </section>
  );
}
