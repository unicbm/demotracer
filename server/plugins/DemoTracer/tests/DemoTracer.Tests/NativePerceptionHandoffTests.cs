/*---------------------------------------------------------------------------------------------
 * Copyright (c) 2026 unicbm. All rights reserved.
 * Licensed under the GNU Affero General Public License v3.0 only.
 * See LICENSE in the project root for license information.
 *--------------------------------------------------------------------------------------------*/

using DemoTracer;

namespace DemoTracer.Tests;

public sealed class NativePerceptionHandoffTests
{
    private static readonly DemoTracerPlugin.ReplaySightBaseline Baseline = new(10f, 41, 8f);

    [Fact]
    public void StaleVisibleEnemyCannotTriggerHandoff()
    {
        var state = VisibleEnemy(updateSerial: 41);

        Assert.False(Baseline.HasFreshSighting(state, 10f));
    }

    [Fact]
    public void FirstLiveTickCanTriggerHandoffAfterDeferredStart()
    {
        var state = VisibleEnemy(updateSerial: 42);

        Assert.True(Baseline.HasFreshSighting(state, 10f + 1f / 64));
    }

    [Theory]
    [InlineData(8f)] // Previous sighting, sampled again.
    [InlineData(9.984375f)] // Updated during pre-roll.
    [InlineData(11f)]
    [InlineData(float.NaN)]
    public void NewSampleRequiresALiveSighting(float lastSeen)
    {
        var state = VisibleEnemy(updateSerial: 42);
        state.LastSawEnemyTimestamp = lastSeen;
        Assert.False(Baseline.HasFreshSighting(state, 10f));
    }

    [Fact]
    public void ReadingTheSameSightingAgainOnTheBoundaryTickIsInsufficient()
    {
        var baseline = new DemoTracerPlugin.ReplaySightBaseline(10f, 41, 10f);
        var state = VisibleEnemy(updateSerial: 42);
        Assert.False(baseline.HasFreshSighting(state, 10f));
        state.LastSawEnemyTimestamp += 1f / 64;
        Assert.True(baseline.HasFreshSighting(state, state.LastSawEnemyTimestamp));
    }

    [Fact]
    public void FirstAvailableSampleStillRequiresALiveSighting()
    {
        var baseline = new DemoTracerPlugin.ReplaySightBaseline(10f, null, null);
        var state = VisibleEnemy(updateSerial: 0x80000001u);
        state.LastSawEnemyTimestamp = 8f;
        Assert.False(baseline.HasFreshSighting(state, 10f));
        state.LastSawEnemyTimestamp = 10f;
        Assert.True(baseline.HasFreshSighting(state, 10f));
    }

    [Fact]
    public void FreshUpdateWithoutCurrentVisibilityCannotTriggerHandoff()
    {
        var state = VisibleEnemy(updateSerial: 42);
        state.EnemyVisible = 0;

        Assert.False(Baseline.HasFreshSighting(state, 10f));
    }

    [Fact]
    public void DeadEnemyCannotTriggerHandoff()
    {
        var state = VisibleEnemy(updateSerial: 42);
        state.LastEnemyDead = 1;

        Assert.False(Baseline.HasFreshSighting(state, 10f));
    }

    [Fact]
    public void InvalidPerceptionCannotTriggerHandoff()
    {
        var state = VisibleEnemy(updateSerial: 42);
        state.Valid = 0;

        Assert.False(Baseline.HasFreshSighting(state, 10f));
    }

    [Fact]
    public void EnemyWithoutVisibleBodyPartsCannotTriggerHandoff()
    {
        var state = VisibleEnemy(updateSerial: 42);
        state.VisibleEnemyParts = 0;

        Assert.False(Baseline.HasFreshSighting(state, 10f));
    }

    [Fact]
    public void SerialWrapStillAcceptsFreshUpdate()
    {
        var state = VisibleEnemy(updateSerial: 0);

        Assert.True((Baseline with { Serial = uint.MaxValue }).HasFreshSighting(state, 10f));
    }

    private static NativePerceptionState VisibleEnemy(uint updateSerial)
    {
        return new NativePerceptionState
        {
            Valid = 1,
            EnemyHandle = 123,
            HasEnemy = 1,
            EnemyVisible = 1,
            VisibleEnemyParts = 3,
            LastEnemyDead = 0,
            LastSawEnemyTimestamp = 10f,
            UpdateSerial = updateSerial
        };
    }
}
