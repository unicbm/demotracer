/*---------------------------------------------------------------------------------------------
 * Copyright (c) 2026 unicbm. All rights reserved.
 * Licensed under the GNU Affero General Public License v3.0 only.
 * See LICENSE in the project root for license information.
 *--------------------------------------------------------------------------------------------*/

namespace DemoTracer;

// Only acquisitions enqueue work. Consumption, damage and unrelated live items
// never cause a snapshot to be imposed on the pawn again.
internal sealed class ReplayInventoryTimeline(ReplayInventorySnapshot[] snapshots)
{
    private int _next;
    private readonly Dictionary<int, int> _snapshotCounts = [];
    public Dictionary<int, int> PendingWeapons { get; } = [];
    public int? Armor { get; private set; }
    public bool? Helmet { get; private set; }
    public bool? Defuser { get; private set; }

    internal static bool WouldDisplaceRecordedPrimary(ReplayInventorySnapshot[] snapshots,
        uint tick, int activeDef, int heldDef, int incomingDef)
    {
        if (heldDef <= 0 || incomingDef <= 0 || incomingDef == heldDef || incomingDef == activeDef)
            return false;

        // Receives run inside engine simulation. The managed inventory consumer
        // may not have advanced yet, and completed grants are removed from its queue.
        var next = FirstSnapshotAfter(snapshots, tick);
        var protectsHeld = activeDef == heldDef;
        if (next > 0)
        {
            foreach (var item in snapshots[next - 1].WeaponDefCounts)
            {
                if (item.WeaponDefIndex == incomingDef) return false;
                if (item.WeaponDefIndex == heldDef) protectsHeld = true;
            }
        }
        return protectsHeld;
    }

    public void Start(uint cursor)
    {
        _next = FirstSnapshotAfter(snapshots, cursor);
        PendingWeapons.Clear();
        _snapshotCounts.Clear();
        ClearGear();
        if (_next == 0)
            return;
        var initial = snapshots[_next - 1];
        foreach (var item in initial.WeaponDefCounts)
            if (item.Count > 0) PendingWeapons[item.WeaponDefIndex] = item.Count;
        Armor = initial.ArmorValue;
        Helmet = initial.HasHelmet;
        Defuser = initial.HasDefuser;
    }

    private static int FirstSnapshotAfter(ReplayInventorySnapshot[] snapshots, uint tick)
    {
        var lo = 0;
        var hi = snapshots.Length;
        while (lo < hi)
        {
            var mid = lo + (hi - lo) / 2;
            if (snapshots[mid].TickIndex <= tick) lo = mid + 1;
            else hi = mid;
        }
        return lo;
    }

    public bool Advance(uint cursor)
    {
        var changed = false;
        while (_next < snapshots.Length && snapshots[_next].TickIndex <= cursor)
        {
            var snapshot = snapshots[_next++];
            // Invalidate a deferred grant if the demo no longer holds that item.
            if (PendingWeapons.Count > 0)
            {
                _snapshotCounts.Clear();
                foreach (var item in snapshot.WeaponDefCounts)
                    _snapshotCounts.Add(item.WeaponDefIndex, item.Count);
                // .NET permits removing entries and replacing existing values
                // during Dictionary enumeration; acquisitions are added below.
                foreach (var (def, pending) in PendingWeapons)
                {
                    var remaining = _snapshotCounts.GetValueOrDefault(def);
                    if (remaining <= 0) PendingWeapons.Remove(def);
                    else PendingWeapons[def] = Math.Min(pending, remaining);
                }
            }
            foreach (var item in snapshot.WeaponDefCounts)
                if (item.Acquired) PendingWeapons[item.WeaponDefIndex] = item.Count;

            if ((snapshot.GearAcquired & 1) != 0) Armor = snapshot.ArmorValue;
            else if (Armor.HasValue) Armor = Math.Min(Armor.Value, snapshot.ArmorValue);
            if ((snapshot.GearAcquired & 2) != 0) Helmet = snapshot.HasHelmet;
            else if (!snapshot.HasHelmet) Helmet = null;
            if ((snapshot.GearAcquired & 4) != 0) Defuser = snapshot.HasDefuser;
            else if (!snapshot.HasDefuser) Defuser = null;
            changed = true;
        }
        return changed;
    }

    public void ClearGear() => (Armor, Helmet, Defuser) = (null, null, null);
}
