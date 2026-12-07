// Exercise the production recorder with fake engine storage and engine calls.
// No CS2 process or game-module addresses are needed.
#include "MotionRecorder.h"
#include "InputInjector.h"
#include "ReplayPawnEquipment.h"
#include "ReplayNetworkState.h"
#include "WeaponLocker.h"
#include "ccsbot_slot.h"
#include "version_targets.h"

#include <array>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <vector>

namespace mr = BotController::MotionRecorder;
namespace tg = BotController::targets;
using BotController::MovementSnapshot;
using BotController::ReplayTick;

namespace
{
    constexpr int slot = 3;
    // Fake engine scene layout, used only by the teleport stub and origin assertions.
    constexpr int bodyComponentOffset = 0x30, sceneNodeOffset = 0x08, originOffset = 0xC8;
    alignas(16) std::array<std::byte, 0x3000> pawn{};
    alignas(16) std::array<std::byte, 0x1000> services{};
    alignas(16) std::array<std::byte, 0x100> body{};
    alignas(16) std::array<std::byte, 0x400> node{};
    alignas(16) std::array<std::byte, 0x1000> aim{};
    int initializations = 0;
    int inputReleases = 0;
    int equipmentReleases = 0;
    bool allowInitialization = true;
    bool humanOwnsPawn = false;
    bool replayHooksReady = true;
    bool currentBotPawn = true;
    bool clockAvailable = true;
    bool weaponsAvailable = false, weaponActive = false;
    int deploys = 0, writes = 0, equipmentStarts = 0, equipmentResumes = 0, inventorySearches = 0;
    struct Notification { void *owner; int offset; bool component; };
    std::vector<Notification> notifications;
    alignas(16) std::array<std::byte, 0x1000> weapon{}, weaponServices{};
    alignas(16) std::array<std::byte, 0x100> weaponIdentity{};

    void Check(bool ok, const char *message)
    {
        if (!ok)
        {
            std::fprintf(stderr, "%s\n", message);
            std::exit(1);
        }
    }

    template <typename T, size_t N>
    void Put(std::array<std::byte, N> &storage, int offset, T value)
    {
        Check(offset >= 0 && offset + sizeof(T) <= N, "test offset outside storage");
        std::memcpy(storage.data() + offset, &value, sizeof(value));
    }

    template <typename T, size_t N>
    T Get(const std::array<std::byte, N> &storage, int offset)
    {
        T value{};
        std::memcpy(&value, storage.data() + offset, sizeof(value));
        return value;
    }

    std::array<ReplayTick, 3> Ticks()
    {
        std::array<ReplayTick, 3> ticks{};
        for (int i = 0; i < 3; ++i)
        {
            auto &pre = ticks[i].pre;
            pre.originX = 100.0f + i * 10.0f;
            pre.originZ = 20.0f;
            pre.velX = 200.0f;
            pre.velZ = -650.0f;
            pre.moveType = pre.actualMoveType = 2;
            pre.yaw = 30.0f + i;
            pre.buttons = 4;
            pre.duckAmount = 1.0f;
            pre.duckSpeed = 8.0f;
            pre.ducked = 1;
            pre.desiresDuck = 1;
            pre.entityFlags = tg::kFL_Ducking;
            ticks[i].post = pre;
            // Deliberately unlike the simulated output: catches post rewrites.
            ticks[i].post.originX = 900.0f + i;
            ticks[i].post.velX = 999.0f;
            ticks[i].post.pitch = 45.0f;
            ticks[i].weaponDefIndex = -1;
        }
        return ticks;
    }

    void Reset()
    {
        mr::ReleaseReplayBuffer(slot);
        pawn.fill(std::byte{});
        services.fill(std::byte{});
        body.fill(std::byte{});
        node.fill(std::byte{});
        aim.fill(std::byte{});
        Put(pawn, 0x2000, static_cast<void *>(aim.data()));
        Put(pawn, bodyComponentOffset, static_cast<void *>(body.data()));
        Put(body, sceneNodeOffset, static_cast<void *>(node.data()));
        Put(pawn, tg::kPawn_Controller, uint32_t{slot + 1});
        Put(pawn, tg::kEnt_MoveType, uint8_t{2});
        Put(pawn, tg::kEnt_ActualMoveType, uint8_t{2});
        initializations = inputReleases = equipmentReleases = 0;
        allowInitialization = true;
        humanOwnsPawn = false;
        replayHooksReady = currentBotPawn = true;
        weaponsAvailable = weaponActive = false;
        deploys = writes = equipmentStarts = equipmentResumes = inventorySearches = 0;
        notifications.clear();
        weapon.fill(std::byte{}); weaponServices.fill(std::byte{}); weaponIdentity.fill(std::byte{});
        Put(weapon, tg::kEnt_Identity, static_cast<void *>(weaponIdentity.data()));
        Put(weaponIdentity, tg::kEntIdentity_EHandle, uint32_t{55});
        const auto ticks = Ticks();
        Check(mr::LoadReplay(slot, ticks.data(), static_cast<int>(ticks.size()), nullptr, 0),
              "load valid replay");
    }

    void Prepare()
    {
        mr::ReplayCommandFrame frame{};
        Check(mr::ReplayCommandFrameForSimulation(slot, frame), "read command frame");
        Check(mr::OnReplayCommandPre(slot, services.data(), *frame.pre, frame.pitch, frame.yaw),
              "prepare command");
    }

    void SimulatedOutput()
    {
        Put(node, originOffset, std::array<float, 3>{107.0f, 2.0f, 16.0f});
        Put(pawn, tg::kEnt_AbsVelocity, std::array<float, 3>{190.0f, 4.0f, -662.0f});
        Put(pawn, tg::kEnt_Flags, uint32_t{0x100});
        Put(services, tg::kServices_DuckAmount, 0.37f);
        Put(services, tg::kServices_DuckSpeed, 4.5f);
        Put(services, tg::kServices_Ducked, uint8_t{0});
        Put(services, tg::kServices_Ducking, uint8_t{1});
    }

    void CheckOutput()
    {
        Check(Get<float>(node, originOffset) == 107.0f, "engine origin was overwritten");
        Check(Get<float>(node, originOffset + 8) == 16.0f, "engine origin was nudged");
        Check(Get<float>(pawn, tg::kEnt_AbsVelocity) == 190.0f, "engine velocity was overwritten");
        Check(Get<float>(pawn, tg::kEnt_AbsVelocity + 8) == -662.0f, "fall velocity was clamped");
        Check(Get<uint32_t>(pawn, tg::kEnt_Flags) == 0x100, "engine ground/duck flags were overwritten");
        Check(Get<float>(services, tg::kServices_DuckAmount) == 0.37f, "engine duck amount was overwritten");
        Check(Get<float>(services, tg::kServices_DuckSpeed) == 4.5f, "engine duck speed was overwritten");
        Check(Get<uint8_t>(services, tg::kServices_Ducked) == 0, "engine ducked was overwritten");
        Check(Get<uint8_t>(services, tg::kServices_Ducking) == 1, "engine ducking was overwritten");
    }

    void ContinuousInputAndEngineOutput()
    {
        Reset();
        mr::SetReplayPerfEnabled(true);
        mr::ResetReplayPerfCounters();
        Check(mr::StartReplayAt(slot, false, 0), "start replay");
        // Lazy hook installation may see a FinishMove before the first
        // hooked command. It must not consume an uninitialized replay frame.
        alignas(16) std::array<std::byte, 0x200> unpreparedMove{};
        mr::OnReplaySetupMove(slot, unpreparedMove.data());
        mr::OnReplayFinalView(slot, services.data());
        mr::OnReplayCommit(slot, services.data());
        Check(mr::ReplayCursor(slot) == 0 && initializations == 0 &&
              Get<float>(unpreparedMove, tg::kMove_AbsOrigin) == 0.0f,
              "unprepared engine command consumed replay input");
        Prepare();
        Check(initializations == 1, "start did not initialize exactly once");
        Check(Get<float>(pawn, tg::kEnt_AbsVelocity + 8) == -650.0f, "initial velocity altered");
        Check(Get<float>(services, tg::kServices_DuckAmount) == 1.0f, "start duck state not seeded");
        alignas(16) std::array<std::byte, 0x200> move{};
        Put(move, tg::kMove_ForwardMove, 123.0f);
        SimulatedOutput();
        const auto pawnBeforeSetup = pawn;
        const auto servicesBeforeSetup = services;
        const auto nodeBeforeSetup = node;
        mr::OnReplaySetupMove(slot, move.data());
        Check(Get<float>(move, tg::kMove_AbsOrigin) == 100.0f, "demo pre input missing");
        Check(Get<float>(move, tg::kMove_Velocity + 8) == -650.0f, "input velocity altered");
        Check(Get<float>(move, tg::kMove_ForwardMove) == 123.0f, "setup replaced engine command axes");
        Check(pawn == pawnBeforeSetup && services == servicesBeforeSetup && node == nodeBeforeSetup,
              "SetupMove wrote outside its input buffer");
        mr::OnReplayFinalView(slot, services.data());
        mr::OnReplayCommit(slot, services.data());
        CheckOutput();
        Check(mr::ReplayCursor(slot) == 1, "cursor did not advance");
        Prepare();
        Check(initializations == 1, "continuous replay reinitialized movement");
        CheckOutput();
        mr::OnReplaySetupMove(slot, move.data());
        Check(Get<float>(move, tg::kMove_AbsOrigin) == 110.0f, "next demo pre input missing");
        mr::OnReplayFinalView(slot, services.data());
        mr::OnReplayCommit(slot, services.data());
        CheckOutput();
        const auto perf = mr::GetReplayPerfCounters();
        Check(perf.movementInputs == 2 && perf.movementInitializations == 1,
              "movement counters do not distinguish input from boundary initialization");
        mr::SetReplayPerfEnabled(false);
    }

    void SilentReloadCommandHoldAndRelease()
    {
        Reset();
        constexpr uint64_t reload = 1ull << 13;
        const uint64_t planes[6][3] = {
            {reload, reload, 0}, {reload, 0, 0}, {reload, 0, 0},
            {reload, 0, 0}, {0, reload, 0}, {0, 0, reload}};
        std::array<ReplayTick, 6> ticks;
        ticks.fill(Ticks()[0]);
        std::array<BotController::ReplayCommandFrameData, 6> commands{};
        for (size_t i = 0; i < commands.size(); ++i) {
            commands[i].fields = mr::kCommandFieldButtons;
            commands[i].buttons = planes[i][0];
            commands[i].buttons1 = planes[i][1];
            commands[i].buttons2 = planes[i][2];
        }
        Check(mr::LoadReplayExtended(slot, ticks.data(), 6, nullptr, 0,
            commands.data(), 6, nullptr, 0), "load silent reload commands");
        Check(mr::StartReplay(slot, false), "start silent reload commands");
        for (size_t i = 0; i < commands.size(); ++i) {
            mr::ReplayCommandFrame frame{};
            Check(mr::ReplayCommandFrameForSimulation(slot, frame), "read silent reload command");
            Check(frame.buttons0 == planes[i][0] && frame.buttons1 == planes[i][1] &&
                frame.buttons2 == planes[i][2], "reload hold/release became an event pulse");
            Prepare();
            mr::OnReplayCommit(slot, services.data());
        }
        Check(!mr::IsReplaying(slot), "reload replay did not finish");
        Check(inputReleases > 0, "reload input ownership leaked after finish");
    }

    void StartSeekLoopAndHeldResume()
    {
        Reset();
        Check(mr::StartReplayUntil(slot, false, 0, 1), "start pre-roll");
        Check(equipmentStarts == 1, "pre-roll did not reconcile gear");
        Prepare();
        mr::OnReplayCommit(slot, services.data());
        Prepare();
        Check(initializations == 1 && mr::ReplayCursor(slot) == 0, "hold restarted movement");
        SimulatedOutput();
        Check(mr::StartReplayAt(slot, false, 1), "resume held replay");
        Check(equipmentStarts == 1 && equipmentResumes == 1, "held resume treated gear as a fresh start");
        Prepare();
        Check(initializations == 1, "held resume broke continuous movement");
        CheckOutput();
        Check(mr::StartReplayAt(slot, false, 2), "seek");
        Check(equipmentStarts == 2, "seek did not reconcile gear");
        Prepare();
        Check(initializations == 2, "seek did not initialize");
        Check(Get<float>(node, originOffset) == 120.0f, "seek initialized wrong snapshot");
        Check(mr::StartReplayAt(slot, true, 2), "start looping replay");
        Prepare();
        mr::OnReplayCommit(slot, services.data());
        Check(mr::ReplayCursor(slot) == 2, "loop exposed an out-of-range command");
        Prepare();
        Check(initializations == 4, "loop did not initialize next playback pass");
    }

    void SimulationWeaponUsesSelectionFrame()
    {
        Reset();
        auto ticks = Ticks();
        ticks[0].weaponDefIndex = 13;
        ticks[1].weaponDefIndex = 7;
        ticks[2].weaponDefIndex = -1;
        Check(mr::LoadReplay(slot, ticks.data(), static_cast<int>(ticks.size()), nullptr, 0),
              "load weapon transition");
        int def = 0;
        Check(mr::GetReplaySimulationWeapon(-1, def) == -1 && def == -1, "invalid slot returned a weapon");
        Check(mr::GetReplaySimulationWeapon(slot, def) == -1 && def == -1, "idle slot returned a weapon");
        Check(mr::StartReplay(slot, false), "start weapon transition");
        Check(mr::GetReplaySimulationWeapon(slot, def) == 0 && def == 13, "wrong first simulation weapon");
        Prepare();
        mr::OnReplayCommit(slot, services.data());
        mr::ReplaySlotState applied{};
        Check(mr::GetReplaySlotState(slot, applied) && applied.currentTickIndex == 0 && applied.weaponDefIndex == 13,
              "applied state advanced past the last committed frame");
        Check(mr::GetReplaySimulationWeapon(slot, def) == 1 && def == 7, "selection lagged behind the weapon switch");
        Prepare();
        mr::OnReplayCommit(slot, services.data());
        Check(mr::GetReplaySimulationWeapon(slot, def) == 2 && def == -1, "unknown weapon hid a valid frame");
        Prepare();
        mr::OnReplayCommit(slot, services.data());
        Check(mr::GetReplaySimulationWeapon(slot, def) == -1 && def == -1, "finished replay exposed a weapon frame");
    }

    void RepeatedWeaponSelection()
    {
        namespace source = BotController::ReplaySourceState;
        Reset();
        weaponsAvailable = true;
        Check(mr::SwitchBotWeaponByDef(slot, 7), "initial selection failed");
        const int attackOffset = 0x800 + source::NextPrimaryTick * 4;
        Put(weapon, attackOffset, 42);
        Check(mr::SwitchBotWeaponByDef(slot, 7), "active weapon was not recognized");
        Check(deploys == 1 && inventorySearches == 1 && Get<int>(weapon, attackOffset) == 42,
              "reselecting active weapon searched inventory or reset its clock");
        weaponActive = false;
        Check(mr::SwitchBotWeaponByDef(slot, 7) && deploys == 2, "inactive weapon was not selected");
        Check(!mr::SwitchBotWeaponByDef(slot, 9), "missing weapon reported success");
    }

    void FinishAndHumanTakeover()
    {
        Reset();
        Check(mr::StartReplayAt(slot, false, 2), "start final frame");
        Prepare();
        SimulatedOutput();
        Put(services, tg::kServices_Buttons, uint64_t{5});
        mr::OnReplayFinalView(slot, services.data());
        mr::OnReplayCommit(slot, services.data());
        Check(!mr::IsReplaying(slot), "natural finish did not stop");
        CheckOutput();
        Check(Get<uint64_t>(services, tg::kServices_Buttons) == 0, "injected buttons leaked at finish");
        Check(equipmentReleases > 0 && inputReleases > 0, "ownership not released");
        const auto ticks = Ticks();
        Check(!mr::OnReplayCommandPre(slot, services.data(), ticks[2].pre, ticks[2].pre.pitch, ticks[2].pre.yaw),
              "stopped replay still prepares commands");
        alignas(16) std::array<std::byte, 0x200> move{};
        mr::OnReplaySetupMove(slot, move.data());
        Check(Get<float>(move, tg::kMove_AbsOrigin) == 0.0f, "stopped replay still supplies movement");

        Check(mr::StartReplayAt(slot, false, 0), "restart");
        Prepare();
        humanOwnsPawn = true;
        const auto pawnBefore = pawn;
        const auto servicesBefore = services;
        const auto nodeBefore = node;
        Check(mr::StopReplay(slot), "stop after takeover");
        Check(pawn == pawnBefore && services == servicesBefore && node == nodeBefore,
              "stop rewrote a human-controlled pawn");
        humanOwnsPawn = false;
    }

    void StopPreservesNativeMovementState()
    {
        for (uint8_t moveType : {uint8_t{2}, uint8_t{9}})
        {
            Reset();
            Check(mr::StartReplay(slot, false), "start stop-state test");
            Prepare();
            SimulatedOutput();
            Put(pawn, tg::kEnt_MoveType, moveType);
            Put(pawn, tg::kEnt_ActualMoveType, moveType);
            Put(pawn, tg::kEnt_Flags, uint32_t{tg::kFL_OnGround | tg::kFL_Ducking});
            Put(services, tg::kServices_LadderNormal, std::array<float, 3>{1, 0, 0});
            const auto beforePawn = pawn;
            const auto beforeNode = node;
            auto expectedServices = services;
            Put(expectedServices, tg::kServices_Buttons, uint64_t{0});
            Put(expectedServices, tg::kServices_Buttons1, uint64_t{0});
            Put(expectedServices, tg::kServices_Buttons2, uint64_t{0});
            Put(expectedServices, tg::kServices_DesiresDuck, uint8_t{0});
            Check(mr::StopReplay(slot), "stop-state stop failed");
            Check(pawn == beforePawn && node == beforeNode && services == expectedServices,
                  "stop altered native velocity, ground, duck or retained ladder state");
        }
    }

    void StartAndStopRespectPawnOwnership()
    {
        Reset();
        replayHooksReady = false;
        Check(!mr::StartReplay(slot, false) && !mr::IsReplaying(slot),
              "missing command hooks acquired replay ownership");
        replayHooksReady = true;
        currentBotPawn = false;
        Check(!mr::StartReplay(slot, false) && !mr::StartReplayUntil(slot, false, 0, 2),
              "human or stale pawn acquired replay ownership");
        currentBotPawn = true;
        Check(mr::StartReplay(slot, false), "valid bot cannot start after rejected starts");
        Prepare();
        Put(services, tg::kServices_Buttons, uint64_t{5});
        currentBotPawn = false; // Same slot/pointer can now belong to another incarnation.
        const auto servicesBefore = services;
        const auto pawnBefore = pawn;
        const auto nodeBefore = node;
        const auto ticks = Ticks();
        Check(!mr::OnReplayCommandPre(slot, services.data(), ticks[0].pre, ticks[0].pre.pitch, ticks[0].pre.yaw),
              "replacement pawn received replay input");
        mr::OnReplayFinalView(slot, services.data());
        Check(mr::StopReplay(slot), "stale replay failed to stop");
        Check(services == servicesBefore && pawn == pawnBefore && node == nodeBefore,
              "stale replay cleanup wrote into replacement pawn storage");
        Check(!mr::IsReplaying(slot) && inputReleases > 0 && equipmentReleases > 0,
              "stale replay did not retire its owned state");
        currentBotPawn = true;
    }

    void SourceStateRequiresReplayClock()
    {
        Reset();
        Check(mr::LoadReplaySourceState(slot, nullptr, 0, 64, 1.0f / 64), "load empty source state");
        Check(mr::StartReplay(slot, false), "start clock fixture");
        mr::ReplayCommandFrame frame{};
        Check(mr::ReplayCommandFrameForSimulation(slot, frame), "read first command");
        clockAvailable = false;
        Check(!mr::OnReplayCommandPre(slot, services.data(), *frame.pre, frame.pitch, frame.yaw),
              "missing clock allowed command preparation");
        clockAvailable = true;
        mr::StopReplay(slot);
    }

    void SourceStateRestoresAtBoundariesOnly()
    {
        namespace source = BotController::ReplaySourceState;
        Reset();
        Check(source::InitializeOffsets(), "source offset fixture");
        const source::Change changes[] = {
            {0, source::PlayerTick, 4000, 1},
            {0, source::DuckRoot, source::Bits(7.967285f), 1},
            {0, source::Stamina, source::Bits(25.0f), 1},
            {1, source::Stamina, source::Bits(10.0f), 1},
            {2, source::Stamina, 0, 0},
        };
        Check(mr::LoadReplaySourceState(slot, changes, 5, 64, 1.0f / 64), "load source changes");
        Check(mr::StartReplay(slot, false), "start source replay");
        Prepare();
        constexpr int staminaOffset = 0x800 + source::Stamina * 4;
        Check(Get<float>(services, staminaOffset) == 25, "start stamina not restored");
        Put(services, staminaOffset, 17.0f);
        mr::OnReplayCommit(slot, services.data()); Prepare();
        Check(Get<float>(services, staminaOffset) == 17, "continuous tick overwrote engine stamina");
        Check(mr::StartReplayAt(slot, false, 2), "seek source replay"); Prepare();
        Check(Get<float>(services, staminaOffset) == 17, "missing state became zero/stale truth");
        Check(!mr::LoadReplaySourceState(slot, changes, 5, 64, 1.0f / 64), "mutated source while replaying");
        source::Timeline timeline;
        Check(timeline.Load(changes, 5, 3), "load timeline");
        Check(timeline.Get(source::Stamina, 1) == source::Bits(10), "seek state wrong");
        source::Change invalid = {3, source::Stamina, source::Bits(10), 1};
        Check(!timeline.Load(&invalid, 1, 3) && timeline.Get(source::Stamina, 1) == source::Bits(10), "invalid load damaged timeline");
        const source::LiveClock live{1000, 15.625f, 1.0f / 64};
        Check(source::Rebase(4008, source::ClockKind::Tick, 4000, 64, live) == 1008, "future attack deadline not rebased");
        Check(source::Rebase(3992, source::ClockKind::Tick, 4000, 64, live) == 992, "historical jump not rebased");
        Check(source::Float(*source::Rebase(source::Bits(62.625f), source::ClockKind::Seconds, 4000, 64, live)) == 15.75f, "seconds clock disagrees with tick clock");
        Check(source::Rebase(UINT32_MAX, source::ClockKind::Tick, 4000, 64, live) == UINT32_MAX &&
              source::Rebase(0, source::ClockKind::Tick, 4000, 64, live) == 0, "sentinel timestamp changed");
    }

    void CompactSourceClocksMatchDenseTimeline()
    {
        namespace source = BotController::ReplaySourceState;
        const source::Change compact[] = {
            {0, source::PlayerTick, UINT32_MAX - 1, 5},
            {0, source::DuckRoot, source::Bits(-0.0f), 1},
            {1, source::DuckRoot, source::Bits(1.0f), 1},
            {3, source::PlayerTick, 0, 0},
            {4, source::PlayerTick, 100, 3},
            {5, source::DuckRoot, 0, 0},
        };
        const source::Change dense[] = {
            {0, source::PlayerTick, UINT32_MAX - 1, 1},
            {0, source::DuckRoot, source::Bits(-0.0f), 1},
            {1, source::PlayerTick, UINT32_MAX, 1},
            {1, source::DuckRoot, source::Bits(1.0f), 1},
            {2, source::PlayerTick, 0, 1},
            {3, source::PlayerTick, 0, 0},
            {4, source::PlayerTick, 100, 1},
            {5, source::PlayerTick, 101, 1},
            {5, source::DuckRoot, 0, 0},
        };
        source::Timeline a, b;
        Check(a.Load(compact, 6, 8) && b.Load(dense, 9, 8), "load compact/dense clocks");
        for (uint32_t tick = 0; tick < 8; ++tick)
            Check(a.At(tick) == b.At(tick), "compact state differs at seek boundary");
        source::Change invalid = {0, source::DuckRoot, 0, 3};
        Check(!a.Load(&invalid, 1, 8), "non-clock run accepted");
        invalid = {0, source::PlayerTick, 0, 2};
        Check(!a.Load(&invalid, 1, 8), "absent run accepted");
        invalid = {7, source::PlayerTick, 0, 3};
        Check(!a.Load(&invalid, 1, 8), "run beyond replay accepted");
        const source::Change overlap[] = {{0, source::PlayerTick, 100, 7}, {3, source::PlayerTick, 300, 1}};
        Check(!a.Load(overlap, 2, 8), "overlapping runs accepted");
        Check(a.At(5) == b.At(5), "invalid compact load damaged timeline");
    }

    void OnlyChangedSourceFieldsArePublished()
    {
        namespace source = BotController::ReplaySourceState;
        Reset();
        Check(source::InitializeOffsets(), "source offsets");
        source::Snapshot state{};
        state[source::PlayerTick] = 4000;
        state[source::Ducked] = 0;
        state[source::LastActualJumpPressTick] = 3992;
        state[source::BaseVelocityY] = source::Bits(1.0f);
        state[source::BaseVelocityZ] = source::Bits(2.0f);
        state[source::PredictableAngleZ] = source::Bits(3.0f);
        constexpr int vectorOffset = 0x800 + source::BaseVelocityX * 4;
        constexpr int jumpOffset = 0x40 + 0x800 + source::LastActualJumpPressTick * 4;
        constexpr int aimOffset = 0x800 + source::PredictableAngleX * 4;
        const auto apply = [&] {
            return source::Apply(pawn.data(), services.data(), nullptr, nullptr, state, 64,
                                 {1000, 15.625f, 1.0f / 64}, false);
        };
        const int before = writes;
        Check(apply() && writes == before + 4 && notifications.size() == 3, "source delta counts");
        const auto &jump = notifications[0], &velocity = notifications[1], &angle = notifications[2];
        Check(jump.component && jump.owner == services.data() && jump.offset == jumpOffset &&
              Get<int>(services, jumpOffset) == 992, "embedded jump notification");
        Check(!velocity.component && velocity.owner == pawn.data() && velocity.offset == vectorOffset &&
              Get<float>(pawn, vectorOffset + 8) == 2.0f, "pawn vector notification");
        Check(angle.component && angle.owner == aim.data() && angle.offset == aimOffset &&
              Get<float>(aim, aimOffset + 8) == 3.0f, "aim vector notification");
        Check(apply() && writes == before + 4 && notifications.size() == 3,
              "equal source or rebased clock was rewritten");
    }

    void InitializationFailureDoesNotConsumeBoundary()
    {
        Reset();
        Check(mr::StartReplayAt(slot, false, 0), "start");
        allowInitialization = false;
        const auto before = pawn;
        const auto ticks = Ticks();
        Check(!mr::OnReplayCommandPre(slot, services.data(), ticks[0].pre, ticks[0].pre.pitch, ticks[0].pre.yaw),
              "failed engine setter accepted");
        Check(pawn == before && initializations == 0, "failed initialization changed pawn");
        allowInitialization = true;
        Prepare();
        Check(initializations == 1, "failed initialization consumed boundary");
    }

    void LadderStartRequiresContact()
    {
        namespace source = BotController::ReplaySourceState;
        Reset();
        auto ticks = Ticks(); ticks[0].pre.moveType = 9;
        Check(mr::LoadReplay(slot, ticks.data(), 3, nullptr, 0), "load ladder start");
        const auto before = pawn;
        Check(!mr::StartReplay(slot, false) && !mr::StartReplayUntil(slot, false, 0, 2), "accepted ladder without contact");
        Check(pawn == before && initializations == 0, "unsupported start modified pawn");
        ticks[0].pre.ladderNormalX = 1;
        const source::Change surface{0, source::LadderSurface, 7, 1};
        constexpr int surfaceOffset = 0x800 + source::LadderSurface * 4;
        Put(services, surfaceOffset, -1);
        Check(mr::LoadReplay(slot, ticks.data(), 3, nullptr, 0) &&
              mr::LoadReplaySourceState(slot, &surface, 1, 64, 1.0f / 64) &&
              mr::StartReplay(slot, false), "rejected recorded ladder plane");
        Prepare();
        Check(Get<float>(services, tg::kServices_LadderNormal) == 1, "lost ladder plane");
        Check(Get<int>(services, surfaceOffset) == -1, "restored engine-owned ladder surface index");
    }

    void MissingSwitchTargetDoesNotRestorePreviousItem()
    {
        namespace source = BotController::ReplaySourceState;
        for (const int missingDef : {42, -1})
        {
            Reset(); weaponsAvailable = true;
            auto ticks = Ticks();
            ticks[0].weaponDefIndex = 7;
            ticks[1].weaponDefIndex = missingDef;
            ticks[2].weaponDefIndex = 7;
            const source::Change changes[] = {
                {0, source::ActiveWeaponHandle, 1234, 1},
                {1, source::ActiveWeaponHandle, 5678, 1},
            };
            Check(mr::LoadReplay(slot, ticks.data(), 3, nullptr, 0) &&
                  mr::LoadReplaySourceState(slot, changes, 2, 64, 1.0f / 64) &&
                  mr::StartReplay(slot, false), "start missing switch target replay");
            Prepare();
            Check(deploys == 1, "initial item not selected");
            mr::OnReplayCommit(slot, services.data());
            weaponActive = false;
            Prepare();
            Check(deploys == 1, "missing target redeployed the previous item");
            mr::OnReplayCommit(slot, services.data());
            Prepare();
            Check(deploys == 2, "missing target consumed the next source restore");
            mr::StopReplay(slot);
        }
    }

    void WeaponSourceRestoresOnceAfterDeploy()
    {
        namespace source = BotController::ReplaySourceState;
        Reset(); weaponsAvailable = true;
        auto ticks = Ticks(); for (auto &t : ticks) t.weaponDefIndex = 7;
        Check(mr::LoadReplay(slot, ticks.data(), 3, nullptr, 0), "load weapon replay");
        const source::Change changes[] = {
            {0, source::PlayerTick, 4000, 1}, {0, source::Clip1, uint32_t(-1), 1},
            {0, source::Clip2, uint32_t(-1), 1}, {0, source::InReload, 1, 1},
            {0, source::NextPrimaryTick, 4008, 1},
            {0, source::NextAttack, source::Bits(62.625f), 1},
            {0, source::ActiveWeaponHandle, 1234, 1},
            {0, source::ReserveAmmoPrimary, 999, 1}, {0, source::ReserveAmmoSecondary, 999, 1},
        };
        constexpr int clipOffset = 0x800 + source::Clip1 * 4;
        constexpr int attackOffset = 0x800 + source::NextPrimaryTick * 4;
        Put(weapon, clipOffset, 30);
        Put(weapon, 0x800 + source::Clip2 * 4, 0);
        Put(weapon, 0x800 + source::InReload * 4, 0);
        Put(weapon, 0x800 + source::ReserveAmmoPrimary * 4, 90);
        Put(weapon, 0x800 + source::ReserveAmmoSecondary * 4, 0);
        Check(mr::LoadReplaySourceState(slot, changes, 9, 64, 1.0f / 64) && mr::StartReplay(slot, false), "start weapon replay");
        Prepare();
        Check(deploys == 1 && notifications.size() == 2, "boundary deploy/publication count");
        Check(Get<int>(weapon, clipOffset) == 30 && Get<int>(weapon, attackOffset) == 1008 &&
              Get<float>(weaponServices, 0x800 + source::NextAttack * 4) == 15.75f, "weapon clock restore changed native ammo");
        Check(Get<int>(weapon, 0x800 + source::Clip2 * 4) == 0 &&
              Get<int>(weapon, 0x800 + source::InReload * 4) == 0 &&
              Get<int>(weapon, 0x800 + source::ReserveAmmoPrimary * 4) == 90 &&
              Get<int>(weapon, 0x800 + source::ReserveAmmoSecondary * 4) == 0, "demo replaced server ammo/reload rules");
        Put(weapon, clipOffset, 6); Put(weapon, attackOffset, 1010);
        mr::OnReplayCommit(slot, services.data()); Prepare();
        Check(Get<int>(weapon, clipOffset) == 6 && Get<int>(weapon, attackOffset) == 1010 && notifications.size() == 2, "continuous replay reset weapon");
        // A normal switch away/back must preserve the native incarnation.
        weaponActive = false; Prepare();
        Check(deploys == 1 && Get<int>(weapon, clipOffset) == 6, "switch reset weapon state");
        // Reused entity index, new serial: this really is a new incarnation.
        Put(weaponIdentity, tg::kEntIdentity_EHandle, uint32_t{55 + 0x8000}); Prepare();
        Check(deploys == 2 && notifications.size() == 4 && Get<int>(weapon, clipOffset) == 6, "recreated weapon changed native ammo");
        source::Snapshot missingClock{};
        missingClock[source::Clip1] = 20;
        missingClock[source::NextPrimaryTick] = 10;
        Check(!source::Apply(pawn.data(), services.data(), weaponServices.data(), weapon.data(), missingClock, 64,
                            {1000, 15.625f, 1.0f / 64}, true) && Get<int>(weapon, clipOffset) == 6,
              "missing source clock partially applied weapon state");
        Check(!source::Rebase(4008, source::ClockKind::Tick, 4000, 128, {1000, 15.625f, 1.0f / 64}), "accepted incompatible clocks");
    }

    void CommandAxisPresence()
    {
        Reset();
        Check(mr::StartReplay(slot, false), "start legacy replay");
        mr::ReplayCommandFrame frame{};
        frame.forwardMove = frame.leftMove = frame.upMove = 999.0f;
        Check(mr::ReplayCommandFrameForSimulation(slot, frame), "read absent axes");
        Check(frame.forwardMove == 0.0f && frame.leftMove == 0.0f && frame.upMove == 0.0f,
              "absent axes must be neutral, not stale engine/AI input");

        const auto ticks = Ticks();
        std::array<BotController::ReplayCommandFrameData, 3> commands{};
        for (auto &command : commands) command.weaponSelect = -1;
        commands[0].fields = mr::kCommandFieldForwardMove | mr::kCommandFieldLeftMove;
        commands[0].forwardMove = 0.7f;
        commands[0].leftMove = -0.25f;
        Check(mr::StopReplay(slot), "stop before replacing replay buffer");
        Check(mr::LoadReplayExtended(slot, ticks.data(), 3, nullptr, 0,
                                    commands.data(), 3, nullptr, 0), "load recorded axes");
        Check(mr::StartReplay(slot, false), "start recorded axes");
        Check(mr::ReplayCommandFrameForSimulation(slot, frame), "read recorded axes");
        Check(frame.forwardMove == 0.7f && frame.leftMove == -0.25f && frame.upMove == 0.0f,
              "recorded analog input changed");
    }
}

// Replace only external engine/provider dependencies. MotionRecorder.cpp and
// ReplaySubtickLayout.cpp are linked unchanged from the production target.
namespace BotController
{
    bool TryReadMemory(const void *base, int offset, void *out, size_t size)
    {
        if (!base || !out || offset < 0) return false;
        std::memcpy(out, static_cast<const std::byte *>(base) + offset, size);
        return true;
    }
    bool TryWriteMemory(void *base, int offset, const void *value, size_t size)
    {
        if (!base || !value || offset < 0) return false;
        ++writes;
        std::memcpy(static_cast<std::byte *>(base) + offset, value, size);
        return true;
    }
    void DebugOut(const char *) {}
    namespace BotControllerHooks { void ReleaseReplayNavigation(int) {} }
    namespace Schema
    {
        int GetFieldOffset(const char *, const char *field)
        {
            if (!std::strcmp(field, "m_ModernJump")) return 0x40;
            if (!std::strcmp(field, "m_pAimPunchServices")) return 0x2000;
            for (uint32_t i = 0; i < ReplaySourceState::FieldCount; ++i)
                if (!std::strcmp(field, ReplaySourceState::fields[i].field)) return 0x800 + i * 4;
            return -1;
        }
    }
    namespace ReplayNetworkState
    {
        void EntityFieldChanged(void *owner, int offset) { notifications.push_back({owner, offset, false}); }
        void PawnComponentFieldChanged(void *owner, int offset) { notifications.push_back({owner, offset, true}); }
    }
    namespace InputInjector
    {
        bool PrepareReplayPawn(int s) { return s == slot && replayHooksReady && currentBotPawn && !humanOwnsPawn; }
        bool IsReplayPawnCurrent(int s, const void *p) { return s == slot && p == pawn.data() && currentBotPawn && !humanOwnsPawn; }
        void *ResolveReplayPawn(int s, void *sv) { return s == slot && sv == services.data() ? pawn.data() : nullptr; }
        void *LiveMovementServices(int s) { return s == slot ? services.data() : nullptr; }
        bool IsSlotControllingBot(int) { return humanOwnsPawn; }
        bool InitializeReplayMoveType(void *p, uint8_t value)
        {
            if (p != pawn.data()) return false;
            Put(pawn, tg::kEnt_MoveType, value); Put(pawn, tg::kEnt_ActualMoveType, value);
            return true;
        }
        bool ReadReplayClock(int, float, ReplaySourceState::LiveClock &clock) { clock = {1000, 15.625f, 1.0f / 64}; return clockAvailable; }
        bool InitializeReplayPose(void *p, const float *origin, const float *velocity)
        {
            if (!allowInitialization || p != pawn.data()) return false;
            std::memcpy(node.data() + originOffset, origin, sizeof(float) * 3);
            std::memcpy(pawn.data() + tg::kEnt_AbsVelocity, velocity, sizeof(float) * 3);
            ++initializations;
            return true;
        }
        bool ClearUsercmdMovementIntent(int) { ++inputReleases; return true; }
        void ClearAllUsercmdMovementIntents() {}
        void ClearReplayPawn(int) {}
    }
    namespace ReplayPawnEquipment
    {
        bool PrepareForReplayStart(int, bool resumesHeldReplay)
        {
            if (resumesHeldReplay) ++equipmentResumes;
            else ++equipmentStarts;
            return true;
        }
        bool Clear(int) { ++equipmentReleases; return true; }
        void ClearAll() {}
    }
    namespace WeaponLockerHooks
    {
        bool WeaponHooksReady() { return weaponsAvailable; }
        void *WsForSlot(int) { return weaponsAvailable ? weaponServices.data() : nullptr; }
        int ReadDefIndex(void *) { return weaponsAvailable ? 7 : -1; }
        int WeaponEntIndex(void *) { return weaponsAvailable ? 55 : -1; }
        int ActiveWeaponDef(void *, bool) { return weaponActive ? 7 : -1; }
        int ActiveWeaponEntIndex(void *) { return weaponActive ? 55 : -1; }
        void *FindWeaponByDef(void *, int def, int *s, unsigned int *p) {
            ++inventorySearches;
            if (!weaponsAvailable || def != 7) return nullptr;
            if (s) *s = 0;
            if (p) *p = 0;
            return weapon.data();
        }
        void *WeaponAtInventoryPosition(void *, int, unsigned int) { return weaponsAvailable ? weapon.data() : nullptr; }
        bool SelectWeaponRaw(void *, void *) {
            if (!weaponsAvailable) return false;
            ++deploys; weaponActive = true;
            Put(weaponServices, 0x800 + ReplaySourceState::NextAttack * 4, 9999.0f);
            Put(weapon, 0x800 + ReplaySourceState::NextPrimaryTick * 4, 999999);
            return true;
        }
    }
}

int main()
{
    ContinuousInputAndEngineOutput();
    StartSeekLoopAndHeldResume();
    SimulationWeaponUsesSelectionFrame();
    RepeatedWeaponSelection();
    FinishAndHumanTakeover();
    InitializationFailureDoesNotConsumeBoundary();
    CommandAxisPresence();
    SilentReloadCommandHoldAndRelease();
    StopPreservesNativeMovementState();
    StartAndStopRespectPawnOwnership();
    SourceStateRequiresReplayClock();
    SourceStateRestoresAtBoundariesOnly();
    OnlyChangedSourceFieldsArePublished();
    CompactSourceClocksMatchDenseTimeline();
    LadderStartRequiresContact();
    MissingSwitchTargetDoesNotRestorePreviousItem();
    WeaponSourceRestoresOnceAfterDeploy();
    mr::ClearAll();
    return 0;
}
