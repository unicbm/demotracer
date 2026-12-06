/*---------------------------------------------------------------------------------------------
 * Copyright (c) 2026 unicbm. All rights reserved.
 * Licensed under the GNU Affero General Public License v3.0 only.
 * See LICENSE in the project root for license information.
 *--------------------------------------------------------------------------------------------*/

import type { ProfessionalPlayerSummary } from "../src/professionalPlayersCatalog.ts";

interface RegistryPlayer {
  steamId: string;
  handle: string;
  aliases: string[];
  nameNative?: string;
  nameLatin?: string;
  country?: string;
  countryCode?: string;
  birthDate?: string;
  roles?: string[];
}

// Pinned snapshots are validated on import; project only the fields used by the GUI.
export function buildProfessionalPlayerRuntime(registrySource: string) {
  const registryPlayers: RegistryPlayer[] = registrySource.trim().split(/\r?\n/).slice(1).map((line) => JSON.parse(line));
  const registry = new Map(registryPlayers.map((player) => [player.steamId, player]));
  return Object.fromEntries([...registry.keys()].sort().map((steamId) => {
    const player = registry.get(steamId)!;
    const handle = player.handle;
    const aliases = [...new Set(player.aliases.map((alias) => alias.trim().toLowerCase()))]
      .filter((alias) => alias && alias !== handle.toLowerCase());
    return [steamId, {
      handle,
      realName: player.nameLatin ?? player.nameNative ?? null,
      country: player.country ?? null,
      countryCode: player.countryCode ?? null,
      birthDate: player.birthDate ?? null,
      roles: player.roles ?? [],
      searchText: [
        handle,
        ...aliases,
        player.nameNative,
        player.nameLatin,
        player.country,
      ].filter(Boolean).join(" ").toLowerCase(),
    } satisfies ProfessionalPlayerSummary];
  }));
}
