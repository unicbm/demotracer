/*---------------------------------------------------------------------------------------------
 * Copyright (c) 2026 unicbm. All rights reserved.
 * Licensed under the GNU Affero General Public License v3.0 only.
 * See LICENSE in the project root for license information.
 *--------------------------------------------------------------------------------------------*/

using CounterStrikeSharp.API.Core.Attributes.Registration;
using CounterStrikeSharp.API.Core.Capabilities;
using CounterStrikeSharp.API.Core;
using CounterStrikeSharp.API.Modules.Commands;
using CounterStrikeSharp.API.Modules.Cvars;
using CounterStrikeSharp.API.Modules.Memory;
using CounterStrikeSharp.API.Modules.Timers;
using CounterStrikeSharp.API.Modules.Utils;
using CounterStrikeSharp.API;
using DemoTracerApi;
using DtrHiderApi;
using System.Globalization;
using System.Security.Cryptography;
using System.Text;
using System.Text.Json;

namespace DemoTracer;

public sealed partial class DemoTracerPlugin
{
    internal struct ObservedItemCount
    {
        private int _entities;
        private int _ammo;

        public readonly int Count => Math.Max(_entities, _ammo);

        public void AddEntity(int ammoCount)
        {
            _entities++;
            // Stacked grenades of the same type share the pawn's ammo counter.
            _ammo = Math.Max(_ammo, ammoCount);
        }
    }

    private Dictionary<string, ObservedItemCount> CountCurrentLoadoutItems(CCSPlayerController player)
    {
        var counts = new Dictionary<string, ObservedItemCount>(StringComparer.OrdinalIgnoreCase);
        var pawn = player.PlayerPawn.Value;
        if (pawn?.WeaponServices == null)
            return counts;

        foreach (var handle in pawn.WeaponServices.MyWeapons)
        {
            var weapon = handle.Value;
            if (weapon == null || !weapon.IsValid)
                continue;

            var itemName = ObservedReplayWeaponClassName(weapon);
            var slot = GetReplayWeaponSlot(itemName);
            if (slot is ReplayWeaponSlot.Knife or ReplayWeaponSlot.C4 or ReplayWeaponSlot.Other)
                continue;

            var count = counts.GetValueOrDefault(itemName);
            count.AddEntity(ReadReplayUtilityAmmoCount(pawn, weapon, slot));
            counts[itemName] = count;
        }
        return counts;
    }

    private int CountCurrentReplayItems(CCSPlayerController player, string className)
    {
        var pawn = player.PlayerPawn.Value;
        if (pawn?.WeaponServices == null)
            return 0;

        var count = new ObservedItemCount();
        var slot = GetReplayWeaponSlot(className);
        foreach (var handle in pawn.WeaponServices.MyWeapons)
        {
            var weapon = handle.Value;
            if (weapon == null || !weapon.IsValid ||
                !ReplayWeaponMatches(weapon, className))
            {
                continue;
            }

            count.AddEntity(ReadReplayUtilityAmmoCount(pawn, weapon, slot));
        }

        return count.Count;
    }

    private static int ReadReplayUtilityAmmoCount(CCSPlayerPawn pawn, CBasePlayerWeapon weapon, ReplayWeaponSlot slot)
    {
        if (slot != ReplayWeaponSlot.Utility)
            return 0;

        try
        {
            var weaponServices = pawn.WeaponServices?.As<CCSPlayer_WeaponServices>();
            var weaponData = weapon.VData;
            if (weaponServices == null || weaponData == null)
                return 0;

            var ammo = weaponServices.Ammo;
            var ammoType = weaponData.PrimaryAmmoType;
            return ammoType < ammo.Length ? ammo[ammoType] : 0;
        }
        catch
        {
            return 0;
        }
    }

    private IEnumerable<CBasePlayerWeapon> GetWeaponsInReplaySlot(CCSPlayerPawn pawn, ReplayWeaponSlot slot)
    {
        if (pawn.WeaponServices == null)
            yield break;

        foreach (var handle in pawn.WeaponServices.MyWeapons)
        {
            var weapon = handle.Value;
            if (weapon == null || !weapon.IsValid)
                continue;

            if (GetReplayWeaponSlot(ObservedReplayWeaponClassName(weapon)) == slot)
                yield return weapon;
        }
    }

    private bool HasReplayWeapon(CCSPlayerPawn pawn, string className)
    {
        if (pawn.WeaponServices == null)
            return false;

        var activeWeapon = pawn.WeaponServices.ActiveWeapon.Value;
        if (activeWeapon != null &&
            activeWeapon.IsValid &&
            ReplayWeaponMatches(activeWeapon, className))
        {
            return true;
        }

        foreach (var handle in pawn.WeaponServices.MyWeapons)
        {
            var weapon = handle.Value;
            if (weapon == null || !weapon.IsValid)
                continue;
            if (ReplayWeaponMatches(weapon, className))
                return true;
        }
        return false;
    }

    private bool HasConflictingWeaponInSlot(
        CCSPlayerPawn pawn,
        ReplayWeaponSlot slot,
        string expectedClassName)
    {
        if (slot is not (ReplayWeaponSlot.Primary or ReplayWeaponSlot.Secondary))
            return false;
        if (pawn.WeaponServices == null)
            return false;

        foreach (var handle in pawn.WeaponServices.MyWeapons)
        {
            var weapon = handle.Value;
            if (weapon == null || !weapon.IsValid)
                continue;
            if (ReplayWeaponMatches(weapon, expectedClassName))
                continue;
            if (GetReplayWeaponSlot(ObservedReplayWeaponClassName(weapon)) == slot)
                return true;
        }

        return false;
    }

    private string ObservedReplayWeaponClassName(CBasePlayerWeapon weapon)
    {
        var itemDefinitionIndex = (int)(weapon.AttributeManager?.Item?.ItemDefinitionIndex ?? 0);
        return NormalizeWeaponClassName(_replayEquipment.ResolveObservedClassName(
            weapon.DesignerName,
            itemDefinitionIndex));
    }

    private bool ReplayWeaponMatches(CBasePlayerWeapon weapon, string expectedClassName)
        => WeaponClassMatches(ObservedReplayWeaponClassName(weapon), expectedClassName);
}
