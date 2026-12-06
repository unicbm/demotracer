<p align="center">
  <img src="desktop/gui/brand/demotracer-logo-color.svg" alt="DemoTracer logo" width="112" height="112">
</p>

<h1 align="center">DemoTracer</h1>

<p align="center">
  Analyze Counter-Strike 2 demos, export selected rounds, and replay them through bots on a local server.
</p>

<p align="center">
  <a href="https://github.com/unicbm/demotracer/releases/latest"><strong>Download for Windows</strong></a>
  · <a href="docs/README.md">Documentation</a>
  · <a href="docs/DEVELOPMENT.md">Development</a>
</p>

<p align="center">
  <img src="https://github.com/unicbm/demotracer/actions/workflows/ci.yml/badge.svg" alt="CI status">
  <img src="https://img.shields.io/badge/platform-Windows%20x64-0078D4" alt="Windows x64">
  <img src="https://img.shields.io/badge/license-AGPL--3.0--only-blue" alt="AGPL-3.0-only">
</p>

<p align="center">
  <img src="docs/media/gui-match-analysis.png" alt="DemoTracer converted match overview with roster, score and playback controls" width="100%">
  <br>
  <sub>Inspect a converted match, choose where playback starts, and copy the ready-to-run server command.</sub>
</p>

## Get Started

Choose a download from the [latest release](https://github.com/unicbm/demotracer/releases/latest):

| File | Use |
| --- | --- |
| `demotracer-gui-vVERSION.exe` | Windows desktop app; recommended for most users. It can install the matched Playback bundle. |
| `demotracer-css-vVERSION.zip` | Playback bundle for manual server installation; keep its version matched to the app. |

1. Install the desktop app on Windows 10/11 x64 with Microsoft Edge WebView2.
2. Analyze a demo, or import up to eight at once. Split recordings are merged
   automatically. Select rounds and export them to the local replay library.
3. For playback, prepare a local Windows x64 CS2 server following the
   [server requirements](server/README.md#shared-hook-runtime).
4. In **Settings → CS2**, select the CS2 folder and install the matched playback
   bundle (`demotracer-css-vVERSION.zip`). Metamod and CounterStrikeSharp are
   installed separately. Update the GUI first and keep the bundle's DLLs together.
5. Open a converted match and copy its playback command to the server console.

Analysis and conversion work locally without a server or developer tools.
Playback controls bots only.

## Desktop Workflow

<p align="center">
  <img src="docs/media/gui-replay-library.png" alt="DemoTracer searchable local replay library" width="100%">
  <br>
  <sub>Keep converted matches in a searchable local replay library.</sub>
</p>

Import archives, repair metadata, reconnect moved demos and keep notes in the
library. Open a match for its roster, timeline and playback commands.

<p align="center">
  <img src="docs/media/gui-cosmetic-evidence.png" alt="DemoTracer player analysis with demo-backed cosmetic evidence" width="100%">
  <br>
  <sub>Review demo-backed player identities, loadouts, stickers, charms, knives, gloves, and weapon finishes.</sub>
</p>

Appearance data comes from the demo. Selected items can be sent to Inventory
Simulator; during playback, BotRandomizer applies them to bots.

## What Can Be Replayed

The replay pipeline consumes these demo data where available and enabled:

- movement, view angles, buttons, and available subtick input;
- weapons, purchases, drops, and grenade throws;
- freeze-time pre-roll, names, chat, and optional voice;
- demo-backed avatars, agents, crosshairs, viewmodels, knives, gloves, weapon
  finishes, stickers, charms, and music kits.

Appearance writes are best-effort server requests, not confirmations of client
rendering. Match statistics and team scores remain engine-owned.

Movement uses native movement and input hooks. The app warns when a demo lacks
essential input. Hook availability alone does not confirm successful playback.
Available subtick input is exported
automatically; freeze-time pre-roll follows the demo, capped at 120 seconds.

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
