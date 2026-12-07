# Install DemoTracer and play your first round

**English** · [简体中文](INSTALL.zh-CN.md) · [Back to the README](../README.md)

[Analysis only](#analysis) · [Local bot playback](#playback) · [Return to matchmaking](#restore) · [Coding agent](#agent)

<a id="agent"></a>

## Install with a coding agent (optional)

Expand one option and paste the whole prompt into an agent that can work on this Windows PC. No extra skill required.

<details>
<summary><strong>Desktop app only</strong> · Analyze demos, inspect skins and export DTR files</summary>

```text
Install or update DemoTracer on this Windows PC for analysis and export only.
Check the installed version and WebView2 first. Get the demotracer-gui- EXE only from
https://github.com/unicbm/demotracer/releases/latest
Skip installation if current. Preserve preferences and the replay library.
Leave Steam, CS2 and plugins untouched. Launch the app, verify its version,
explain how to import my first .dem and flag anything you could not verify.
```

</details>

<details>
<summary><strong>Full setup</strong> · Replay rounds in local CS2 practice matches</summary>

```text
Install or update DemoTracer on this Windows PC for local CS2 practice.
Use the manual steps and official sources in the guide below. If you cannot
read it, ask me to paste it.
https://raw.githubusercontent.com/unicbm/demotracer/main/docs/INSTALL.md

Check Steam libraries, CS2 paths, plugins and versions first. Ask me to choose
if you find multiple installs. Wait for me to close running CS2 instances.
Back up affected files and launch options. Preserve settings, replays and
other plugins. Ask before replacing custom DLLs.
Install missing prerequisites and match GUI and Playback to the same stable
release. Avoid duplicate Metamod entries.
In local practice only, check meta list, css_plugins list, dtr_runtime and dtr_doctor.
Give exact steps if I need to click or load a map. Report versions, verified
results, untested steps, backup paths and how to restore matchmaking.
Keep my demos and logs local.
```

</details>

<a id="analysis"></a>

## Part 1 · Install the app and import a demo

### 1. Pick the right files

On Windows 10/11 x64, expand **Assets** on the [latest release](https://github.com/unicbm/demotracer/releases/latest). Use matching versions for both files. The examples use 1.7.1.

| File | What to do |
| --- | --- |
| **`demotracer-gui-v1.7.1.exe`** | Run the installer and open DemoTracer. |
| **`demotracer-css-v1.7.1.zip`** | For bot playback only. **Keep the ZIP intact** for step 6. |
| `Source code` | Skip unless building from source. |

If the app reports a missing WebView2 runtime, install Microsoft's [WebView2 Runtime](https://developer.microsoft.com/en-us/microsoft-edge/webview2/) using the Evergreen Bootstrapper and reopen the app.

### 2. Turn a demo into a replay

1. Click **Import demo** and select one recent, complete `.dem`. Note the map.
2. After analysis, select one or two rounds. Leave **Export cosmetic data** on for skins and stickers.
3. Click **Export N rounds as DTR**. Open the match in **Library** to inspect players and rounds.

Only multi-file imports show this panel. Check the files you want and click **Start import**.

![Multiple demos selected with Start import at the bottom](media/gui-import-en.png)

**Analysis only? Stop here.** If parsing fails, check **Logs**. Game plugins cannot fix missing recording data.

<a id="playback"></a>

## Part 2 · Local bot playback

Export a `.dtr` in Part 1 first. A practice match on your PC is your local server. No server rental or port forwarding needed.

### 3. Find your game folder and back up your settings

1. Close CS2 and local CS2 servers. Leave Steam open.
2. In your Steam **Library**, right-click **Counter-Strike 2 → Manage → Browse local files**. This opens the **game root**.
3. Under **game → csgo**, back up `gameinfo.gi` and any existing `addons` folder outside the game directory.
4. In Steam **Properties → General → Launch Options**, save the original text. Append a space and `-insecure`, or just `-insecure` if empty. Use this only for local practice.

```text
Counter-Strike Global Offensive    ← select this folder in DemoTracer
└─ game
   └─ csgo                         ← install both prerequisites here
      ├─ gameinfo.gi
      └─ addons                    ← may not exist yet
```

### 4. Install the two prerequisites

Install Microsoft's [Visual C++ x64 Redistributable](https://aka.ms/vc14/vc_redist.x64.exe) if you don't already have this version or newer.

| Download page | What to select for a first Windows installation |
| --- | --- |
| [Metamod:Source 2.0 Dev Builds](https://www.metamodsource.net/downloads.php?branch=master) | Choose **Windows** under **2.0**, build **1483 or newer**. Example filename is `mmsource-2.0.0-git1494-windows.zip`. Skip the 1.x branch. |
| [CounterStrikeSharp Releases](https://github.com/roflmuffin/CounterStrikeSharp/releases/latest) | Choose **1.0.380 or newer**. Under **Assets**, select the ZIP with both **with-runtime** and **windows** in its name, such as `counterstrikesharp-with-runtime-windows-1.0.381.zip`. |

Extract Metamod first, then CounterStrikeSharp. Copy each **addons** folder into `game\csgo`, merging when prompted. KHook is included. If you see `addons\addons`, the second folder is one level too deep.

```text
game\csgo\addons
├─ metamod
│  ├─ bin
│  └─ counterstrikesharp.vdf
└─ counterstrikesharp
   ├─ api
   ├─ bin
   ├─ dotnet
   └─ plugins
```

### 5. Tell CS2 to load Metamod

Open `game\csgo\gameinfo.gi` in Notepad. Use **Ctrl+F** to find `Game_LowViolence` under `SearchPaths`. Insert this line directly below it unless already present.

```text
Game                csgo/addons/metamod
```

Check the order before saving.

```text
Game_LowViolence    csgo_lv
Game                csgo/addons/metamod
Game                csgo
```

Keep the other lines and comments. Press **Ctrl+S** and check the file is still called `gameinfo.gi` without a `.txt` suffix. If the layout has changed, see the [CounterStrikeSharp setup guide](https://docs.cssharp.dev/docs/guides/getting-started.html).

### 6. Install Playback from DemoTracer

1. With CS2 closed, go to **Settings → CS2 setup → Browse…** and choose the game root from step 3.
2. Under **Updates → Manual installation → Choose a ZIP bundle**, select the `demotracer-css-` ZIP from step 1.
3. Check that **Desktop app** and **CS2 playback components** show matching versions. Use your own Steam path.

![CS2 setup and Updates with Choose a ZIP bundle at the bottom](media/gui-setup-en.png)

### 7. Start a practice match and check the plugins

1. Launch CS2 from Steam. Set **Settings → Game → Enable Developer Console** to **Yes**.
2. Under **Play → Practice → Competitive**, load the demo's map with bots enabled and join a team.
3. Press the **backtick key below Esc**. Enter each command separately in the console.

| Command | What to look for |
| --- | --- |
| `meta list` | Look for `CounterStrikeSharp`, `dtr-controller` and `dtr-hider` in the plugin list. |
| `css_plugins list` | DemoTracer appears among the loaded plugins. |
| `dtr_runtime` | Look for both `compatible=True` and `ready=True`. |
| `dtr_doctor` | The map matches the recording and `safe_replay_targets` is above zero, meaning there are bots available for playback. |

### 8. Replay your first round

1. After warmup, open the match in DemoTracer's **Library**.
2. Select a round. For multi-round exports, choose **Single** or **Continuous**.
3. Click **Copy playback command**, paste the entire command into the CS2 console and press Enter.

![Playback panel with Continuous and Single modes and the blue Copy playback command button](media/gui-command-en.png)

The round restarts. After freeze time, bots follow recorded routes while you control your character. By default, spotting an opponent can return control to the bot AI. Run `dtr_stop all` to stop early.

<a id="restore"></a>

## Part 3 · Return to matchmaking

1. Quit CS2 completely. Open the current `game\csgo\gameinfo.gi`, remove the `Game csgo/addons/metamod` line added in step 5 and save. Avoid overwriting an updated game file with an older backup.
2. In Steam **Properties → General → Launch Options**, remove `-insecure` and restore your previous options.
3. Relaunch CS2 from Steam. You can check in a practice match first. With this setup, `meta list` should now be an unknown command. If it still lists plugins, check for another loader before queuing.
4. If the file was damaged or the game still fails to start, use Steam **Properties → Installed Files → Verify integrity of game files** to [repair the installation](https://help.steampowered.com/en/faqs/view/0C48-FCBD-DA71-93EB/). Verification can leave extra plugin files in place.

To replay again, restore the local launch option and Metamod line before starting the game. Your existing DTR files are reusable.

## Troubleshooting

| Symptom | First checks |
| --- | --- |
| No **Manual installation** section | Choose a folder under **CS2 setup** first, then expand the section under **Updates**. |
| `meta list` becomes unknown after a game update | Check Launch Options, the folder layout and the line from step 5. |
| Metamod works but CounterStrikeSharp is missing | Check `counterstrikesharp.vdf`, the `dotnet` folder and the x64 redistributable. |
| `dtr_runtime` is missing or shows `ready=False` | Check prerequisite versions. Close CS2, reinstall the complete Playback ZIP matching the app and restart CS2. |
| The bots do not follow the replay | Check that you host the practice match, the map matches, warmup is over and bots are present. Read `dtr_doctor` and the latest result beside the playback command. |

See the [command reference](COMMANDS.md) and [server requirements](../server/README.md#shared-hook-runtime) for more detail.
