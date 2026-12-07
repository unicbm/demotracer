# Playback server

[First-time setup](../docs/INSTALL.md#playback) · [中文安装教程](../docs/INSTALL.zh-CN.md#playback)

With CS2 closed, choose the game folder in **Settings → CS2 setup**, then install
the matching Playback ZIP under **Updates → Manual installation**.
It contains [DemoTracer](plugins/DemoTracer/README.md),
[dtr-controller](runtime/dtr-controller/README.md),
[dtr-hider](runtime/dtr-hider/README.md) and
[BotRandomizer](runtime/BotRandomizer/README.md). Keep their DLLs and shared APIs together.
Metamod and CounterStrikeSharp are installed separately. Restart the server after native updates.

See [playback commands](../docs/COMMANDS.md) and the
[configuration example](plugins/DemoTracer/config/demotracer.config.example.json).

## Shared hook runtime

The supported target is Windows x64 with official [Metamod 2.0 build 1483+](https://www.metamodsource.net/downloads.php?branch=master)
(plugin API 18) and official [CounterStrikeSharp 1.0.380+](https://github.com/roflmuffin/CounterStrikeSharp/releases/tag/v1.0.380).
These upstream builds include the shared KHook backend; no locally patched host is required.
The managed API minimum is 1.0.380. Reproducible build pins are recorded in
[playback-contract.v1.json](../shared/contracts/playback-contract.v1.json).

All three providers use Metamod's shared KHook engine. KHook coordinates hooks;
the provider APIs coordinate presentation and cosmetic ownership. Run one
BotRandomizer provider and use its [API v4](runtime/BotRandomizer/API.md) for external plans.
Consumers cancel ownership on the server thread when unloading and reconnect
through provider lifecycle notifications.

Native builds require CMake, a C++20 compiler, protoc 3.21.x on `PATH`,
`HL2SDKCS2` and `MMSOURCE_DEV`. Initialize the pinned Metamod checkout's KHook
submodule recursively. `CSGO_PROTO` is optional when the HL2SDK supplies
`common/network_connection.proto`. Shared hook tests are covered by
[common's check script](runtime/common/README.md).

The runtime derives from
[XBribo/CS2-Bot-Controller](https://github.com/XBribo/CS2-Bot-Controller) and
[XBribo/CS2-Bot-Hider](https://github.com/XBribo/CS2-Bot-Hider).
Their `UPSTREAM.md` files record attribution and maintenance boundaries.
