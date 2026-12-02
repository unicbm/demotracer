/*---------------------------------------------------------------------------------------------
 * Copyright (c) 2026 unicbm. All rights reserved.
 * Licensed under the GNU Affero General Public License v3.0 only.
 * See LICENSE in the project root for license information.
 *--------------------------------------------------------------------------------------------*/

using CounterStrikeSharp.API.Core;
using CounterStrikeSharp.API.Modules.Memory.DynamicFunctions;

namespace DemoTracer;

public sealed partial class DemoTracerPlugin
{
    // Windows CCSPlayer_WeaponServices receive preference, before it drops the old primary.
    private const string WeaponReceivePreferenceSignature =
        "40 53 57 41 56 48 83 EC 40 48 83 79 38 00 48 8B FA 4C 8B F1 75 ? E8 ? ? ? ? 49 8B 5E 38 48 89 74 24 68";
    private MemoryFunctionWithReturn<nint, nint, bool>? _weaponReceivePreference;

    private HookResult OnWeaponReceivePreference(DynamicHook hook)
    {
        // The native SelectItem lock follows replay ownership even when managed loadout grants are off.
        if (_session.ReplaySlots.PlayingCount == 0)
            return HookResult.Continue;

        var services = hook.GetParam<nint>(0);
        var pawn = new CCSPlayer_WeaponServices(services).Pawn.Value?.As<CCSPlayerPawn>();
        var player = pawn?.Controller.Value?.As<CCSPlayerController>();
        if (pawn is not { IsValid: true } || player is not { IsValid: true } ||
            player.PlayerPawn.Raw != pawn.EntityHandle.Raw || pawn.WeaponServices?.Handle != services ||
            !_session.ReplaySlots.IsPlaying(player.Slot) ||
            !_session.LoadedReplays.TryGetValue(player.Slot, out var replay))
            return HookResult.Continue;

        var candidate = hook.GetParam<CBasePlayerWeapon>(1);
        if (!candidate.IsValid || GetReplayWeaponSlot(ObservedReplayWeaponClassName(candidate)) != ReplayWeaponSlot.Primary)
            return HookResult.Continue;

        var held = GetWeaponsInReplaySlot(pawn, ReplayWeaponSlot.Primary).FirstOrDefault();
        if (held == null) return HookResult.Continue;
        int heldDef = held.AttributeManager.Item.ItemDefinitionIndex;
        int incomingDef = candidate.AttributeManager.Item.ItemDefinitionIndex;
        if (heldDef == incomingDef) return HookResult.Continue;

        if (!BotControllerNative.TryGetReplaySimulationWeapon(player.Slot, out var tick, out var activeDef) ||
            !ReplayInventoryTimeline.WouldDisplaceRecordedPrimary(replay.InventorySnapshots,
                (uint)tick, activeDef, heldDef, incomingDef) ||
            !IsReplayTargetBot(player))
            return HookResult.Continue;

        hook.SetReturn(false);
        return HookResult.Handled;
    }
}
