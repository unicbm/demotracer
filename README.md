<p align="center">
  <img src="desktop/gui/brand/demotracer-logo-color.svg" alt="DemoTracer logo" width="112" height="112">
</p>

<h1 align="center">DemoTracer</h1>

<p align="center">
  Analyze Counter-Strike 2 demos, export selected rounds, and replay them through bots on a local server.
</p>

<p align="center">
  <strong>English</strong> · <a href="README.zh-CN.md">简体中文</a>
</p>

<p align="center">
  <a href="https://github.com/unicbm/demotracer/releases/latest"><strong>Download for Windows</strong></a>
  · <a href="docs/INSTALL.md"><strong>Installation guide</strong></a>
  · <a href="docs/README.md">Documentation</a>
  · <a href="docs/DEVELOPMENT.md">Development</a>
</p>

<p align="center">
  <img src="https://github.com/unicbm/demotracer/actions/workflows/ci.yml/badge.svg" alt="CI status">
  <img src="https://img.shields.io/badge/platform-Windows%20x64-0078D4" alt="Windows x64">
  <img src="https://img.shields.io/badge/license-AGPL--3.0--only-blue" alt="AGPL-3.0-only">
</p>

## Get Started

Windows 10/11 x64 · Microsoft Edge WebView2 · [Latest release](https://github.com/unicbm/demotracer/releases/latest) · [Install with a coding agent](docs/INSTALL.md#agent)

| Goal | Download from **Assets** |
| --- | --- |
| [Analyze demos, inspect skins or export rounds](docs/INSTALL.md#analysis) | Just the `demotracer-gui-` **.exe**. No game plugins or server required. |
| [Replay rounds with bots in CS2](docs/INSTALL.md#playback) | Also get the matching `demotracer-css-` **.zip**. Follow the guide to install Metamod and CounterStrikeSharp. |

Playback controls bots only. [Restore your game setup](docs/INSTALL.md#restore) before matchmaking.

<p align="center">
  <img src="docs/media/gui-match-analysis.png" alt="DemoTracer converted match overview with roster, score and playback controls" width="100%">
  <br>
  <sub>Inspect a converted match, choose where playback starts, and copy the ready-to-run server command.</sub>
</p>

## Desktop Workflow

<p align="center">
  <img src="docs/media/gui-replay-library.png" alt="DemoTracer searchable local replay library" width="100%">
  <br>
  <sub>Keep converted matches in a searchable local replay library.</sub>
</p>

Import up to 1,024 demos at once, including ZIP and RAR contents (32 GiB total unpacked). DemoTracer groups split recordings automatically.
Search matches, add notes, repair metadata and reconnect moved files in the library.

<p align="center">
  <img src="docs/media/gui-cosmetic-evidence.png" alt="DemoTracer player analysis with demo-backed cosmetic evidence" width="100%">
  <br>
  <sub>Review demo-backed player identities, loadouts, stickers, charms, knives, gloves, and weapon finishes.</sub>
</p>

Appearance data comes from the demo. Selected items can be sent to Inventory
Simulator; during playback, BotRandomizer applies them to bots.

## What Can Be Replayed

Depending on the recording and settings, bots can reproduce movement, view angles,
inputs, purchases, drops and throws. Playback can also include names, chat, voice,
avatars, agents, crosshairs, viewmodels and cosmetics.

Available subtick inputs are exported automatically. Freeze-time pre-roll is
capped at 120 seconds. Missing data can limit playback or prevent conversion.
CS2 handles rendering, statistics and scores.

## Playback Results

<table>
  <tr>
    <td align="center" width="50%">
      <img src="docs/media/first-person-replay-nuke.gif" alt="First-person CS2 bot replay on Nuke" width="100%"><br>
      <sub>First-person route replay</sub>
    </td>
    <td align="center" width="50%">
      <img src="docs/media/first-person-replay-route.gif" alt="First-person CS2 bot replay through an indoor route" width="100%"><br>
      <sub>Indoor route replay</sub>
    </td>
  </tr>
  <tr>
    <td align="center" width="50%">
      <img src="docs/media/mirage-opening-replay.gif" alt="Mirage multi-bot opening replay" width="100%"><br>
      <sub>Mirage multi-bot opening</sub>
    </td>
  </tr>
</table>

## Data and Updates

Demos, generated replays, archives and logs stay on your machine. Update checks,
Steam profile requests and telemetry are described in
[Online behavior](docs/ONLINE_SERVICES.md). Anonymous aggregate statistics are
enabled by default; active-user estimates require opt-in.

Only artifacts attached by `unicbm` to this repository's GitHub Releases are
official builds. See [Trademarks](TRADEMARKS.md).

## Development

```powershell
git clone --recurse-submodules https://github.com/unicbm/demotracer.git demotracer
```

See [Development](docs/DEVELOPMENT.md) for builds and packaging,
[Commands](docs/COMMANDS.md) for playback, and [Contributing](CONTRIBUTING.md)
for changes. All references are in the [documentation index](docs/README.md).

## Source Availability

Starting with 1.7.0, the desktop GUI, converter and Playback ship together
under [AGPL-3.0-only](LICENSE). For the exact source of a release, check out
its version tag with submodules. Analysis and conversion run locally.

## Credits and License

DemoTracer builds on
[CS2-Bot-Controller](https://github.com/XBribo/CS2-Bot-Controller),
[CS2-Bot-Hider](https://github.com/XBribo/CS2-Bot-Hider),
[CS2-Bot-Improver](https://github.com/ed0ard/CS2-Bot-Improver),
[demoparser](https://github.com/LaihoE/demoparser),
[minidemo-encoder](https://github.com/csgowiki/minidemo-encoder),
Metamod:Source, and CounterStrikeSharp. `minidemo-encoder` provided an early
foundation for reconstructing continuous movement from discrete demo
trajectories.

Third-party components and assets retain their own licenses. Earlier grants
remain unchanged. See [Trademarks](TRADEMARKS.md) for the official build policy.
