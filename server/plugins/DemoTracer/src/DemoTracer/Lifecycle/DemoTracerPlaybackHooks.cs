/*---------------------------------------------------------------------------------------------
 * Copyright (c) 2026 unicbm. All rights reserved.
 * Licensed under the GNU Affero General Public License v3.0 only.
 * See LICENSE in the project root for license information.
 *--------------------------------------------------------------------------------------------*/

using CounterStrikeSharp.API.Core;

namespace DemoTracer;

public sealed partial class DemoTracerPlugin
{
    // Unimplemented partial methods and their calls are omitted by the compiler.
    partial void OnPlaybackLoaded();
    partial void OnPlaybackUnloading();
    partial void OnReplayRoundStarting();
    partial void OnReplayPlayerSpawned(CCSPlayerController player);
    partial void OnReplayArchiveLoaded(string manifestPath);
    partial void OnReplaySessionCleared();
    partial void OnReplaySlotIdentityAvailable(int slot);
    partial void OnReplayMetadataForgotten(int slot);
    partial void OnReplaySlotReleased(int slot, ReplayReleaseKind releaseKind);
}
