/*---------------------------------------------------------------------------------------------
 * Copyright (c) 2026 unicbm. All rights reserved.
 * Licensed under the GNU Affero General Public License v3.0 only.
 * See LICENSE in the project root for license information.
 *--------------------------------------------------------------------------------------------*/

export type PlaybackToggleOverride = "on" | "off";
export type PlaybackHandoffMode = "off" | "death" | "contact" | "death_or_contact" | "death_contact_c4";

export interface PlaybackPresetOptions {
  weapons: boolean;
  cosmetics: boolean;
  steamIdentity: boolean;
  avatar: boolean;
  voice: boolean;
  playoff: boolean;
  crosshairAlignment: PlaybackToggleOverride;
  leftHandAlignment: PlaybackToggleOverride;
  allowPartial: PlaybackToggleOverride;
  handoffMode: PlaybackHandoffMode;
  handoffScope: "slot" | "all";
  threat360: PlaybackToggleOverride;
  friendlyFire: PlaybackToggleOverride;
}

type PlaybackAdvancedOptions = Omit<PlaybackPresetOptions, "weapons" | "cosmetics" | "steamIdentity" | "avatar" | "voice" | "playoff">;

export const DEFAULT_PLAYBACK_ADVANCED_OPTIONS: PlaybackAdvancedOptions = {
  crosshairAlignment: "on",
  leftHandAlignment: "on",
  allowPartial: "on",
  handoffMode: "death_contact_c4",
  handoffScope: "slot",
  threat360: "on",
  friendlyFire: "off",
};

export function formatPlaybackPreset(mask: number): string {
  return `0x${mask.toString(16).toUpperCase().padStart(2, "0")}`;
}

export function buildPlaybackCommand(
  goCommand: string,
  mask: number,
  options: PlaybackPresetOptions,
  retentionCommand?: string | null,
): string {
  const commands = [
    `mp_friendlyfire ${options.friendlyFire === "on" ? 1 : 0}`,
    `dtr_preset ${formatPlaybackPreset(mask)}`,
    `dtr_align crosshair ${options.crosshairAlignment}`,
    `dtr_align left_hand ${options.leftHandAlignment}`,
    `dtr_partial ${options.allowPartial === "on" ? 1 : 0}`,
    `dtr_handoff ${options.handoffMode} ${options.handoffScope}`,
    `dtr_handoff_360 ${options.threat360}`,
  ];
  if (retentionCommand) commands.push(retentionCommand);
  commands.push(goCommand);
  return commands.join("; ");
}
