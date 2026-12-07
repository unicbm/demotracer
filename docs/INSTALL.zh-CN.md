# DemoTracer 安装与首次回放

[English](INSTALL.md) · **简体中文** · [返回中文主页](../README.zh-CN.md)

[只做分析](#analysis) · [本机 BOT 回放](#playback) · [恢复官匹环境](#restore) · [交给 Coding Agent](#agent)

<a id="agent"></a>

## 用 Coding Agent 安装（可选）

展开一种用途，复制整段给能操作这台 Windows 电脑的 Agent。无需安装额外的 Skill。

<details>
<summary><strong>只装桌面应用</strong> · 分析 Demo、查看饰品、导出 DTR</summary>

```text
请在这台 Windows 电脑上安装或更新 DemoTracer，只用于分析和导出。
先检查已装版本和 WebView2。只从下方官方发布页下载 demotracer-gui- 开头的 EXE。
https://github.com/unicbm/demotracer/releases/latest
已有最新版就跳过安装。保留设置和回放库，不改 Steam、CS2 或插件。
启动应用并核对版本，告诉我如何导入第一份 .dem。无法验证的步骤请标明。
```

</details>

<details>
<summary><strong>完整安装</strong> · 在本机 CS2 练习赛中回放</summary>

```text
请在这台 Windows 电脑上安装或更新 DemoTracer，用于本机 CS2 练习赛。
请按下方教程的手动步骤安装，只用官方来源。若无法读取，请让我粘贴教程。
https://raw.githubusercontent.com/unicbm/demotracer/main/docs/INSTALL.zh-CN.md

先查 Steam 库、CS2 路径、已有插件和版本。多份安装时让我选，游戏运行中等我退出。
备份将改动的文件和启动选项，保留配置、回放库及其他插件，遇到自定义 DLL 先问我。
补齐缺失的依赖，安装同一稳定版的 GUI 和 Playback，避免重复添加 Metamod 加载行。
仅在本机练习赛验证 meta list、css_plugins list、dtr_runtime 和 dtr_doctor。
如需我点击或打开地图，给出具体步骤。分别报告版本、实测结果、未验证项和备份位置，
最后说明如何恢复官匹环境。不要上传我的录像或日志。
```

</details>

<a id="analysis"></a>

## 一、安装与分析

### 1. 选对下载文件

Windows 10/11 64 位。打开[最新版下载页](https://github.com/unicbm/demotracer/releases/latest)，展开 **Assets**。以下用 1.7.1 举例，两个文件请选同一版本。

| 文件名 | 用途 |
| --- | --- |
| **`demotracer-gui-v1.7.1.exe`** | 双击安装，打开 DemoTracer。 |
| **`demotracer-css-v1.7.1.zip`** | BOT 回放才需要。**不要解压**，第 6 步使用。 |
| `Source code` | 源码，跳过即可。 |

如果提示缺少 WebView2，请安装微软的 [WebView2 Runtime](https://developer.microsoft.com/zh-cn/microsoft-edge/webview2/)（Evergreen Bootstrapper），再打开应用。

### 2. 把 Demo 变成回放

1. 点 **导入 Demo**，选一份近期的完整 `.dem`，记住地图名。
2. 解析完成后勾选一两个回合。想看皮肤和贴纸，保留 **导出饰品数据**。
3. 点 **导出 N 个回合为 DTR**，在 **回放库** 打开比赛，查看选手和回合。

只有多选文件时才会出现下图。勾选后点 **开始导入**。

![多文件导入示例，底部蓝色按钮为开始导入](media/gui-import-zh.png)

**只做分析，到这里就完成了。** 解析失败时先看 **日志**，无需安装插件。

<a id="playback"></a>

## 二、本机 BOT 回放

先按第一部分导出 `.dtr`。自己开的练习赛就是本地服务器，无需租服或开放端口。

### 3. 找到游戏目录，做好备份

1. 退出 CS2 和本机 CS2 服务器，保持 Steam 打开。
2. 在 Steam **库** 右键 **Counter-Strike 2 → 管理 → 浏览本地文件**。打开的文件夹就是**游戏根目录**。
3. 进入 **game → csgo**，把 `gameinfo.gi` 和已有的 `addons` 文件夹备份到游戏目录外。
4. 打开 Steam **属性 → 通用 → 启动选项**。记下原内容，末尾空一格追加 `-insecure`，原来为空就只填 `-insecure`。仅用于本机练习。

```text
Counter-Strike Global Offensive    ← 在 DemoTracer 中选这一层
└─ game
   └─ csgo                         ← 两个前置插件都装到这里
      ├─ gameinfo.gi
      └─ addons                    ← 第一次安装前可能还没有
```

### 4. 装两个前置插件

先安装微软的 [Visual C++ x64 运行库](https://aka.ms/vc14/vc_redist.x64.exe)。如果已经装有同版或更高版本，可以继续。

| 下载页 | Windows 首次安装选哪个？ |
| --- | --- |
| [Metamod:Source 2.0 Dev Builds](https://www.metamodsource.net/downloads.php?branch=master) | 找 **2.0**，构建号至少 **1483**，点 **Windows**。文件名类似 `mmsource-2.0.0-git1494-windows.zip`。跳过 1.x。 |
| [CounterStrikeSharp Releases](https://github.com/roflmuffin/CounterStrikeSharp/releases/latest) | 版本至少 **1.0.380**。展开 **Assets**，选名字同时包含 **with-runtime** 和 **windows** 的 ZIP，例如 `counterstrikesharp-with-runtime-windows-1.0.381.zip`。 |

依次解压 Metamod 和 CounterStrikeSharp，把两个包里的 **addons** 都复制到 `game\csgo`，提示同名时合并。无需另装 KHook。若看到 `addons\addons`，说明多套了一层。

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

### 5. 让 CS2 加载 Metamod

用记事本打开 `game\csgo\gameinfo.gi`。按 **Ctrl+F** 找到 `SearchPaths` 下的 `Game_LowViolence`，在下一行粘贴以下内容。已有则跳过。

```text
Game                csgo/addons/metamod
```

保存前核对一下这三行的顺序。

```text
Game_LowViolence    csgo_lv
Game                csgo/addons/metamod
Game                csgo
```

保留其他行和注释，按 **Ctrl+S** 保存。确认文件名仍是 `gameinfo.gi`，没有多出 `.txt`。原版文件结构有变化时，可对照 [CounterStrikeSharp 官方安装说明](https://docs.cssharp.dev/docs/guides/getting-started.html)。

### 6. 让 DemoTracer 安装回放组件

1. 关闭 CS2。在 DemoTracer **设置 → CS2 安装 → 浏览…** 选择第 3 步的游戏根目录。
2. 展开 **更新 → 手动安装 → 选择 ZIP 安装包**，选第 1 步保留的 `demotracer-css-` 压缩包。
3. 确认 **桌面应用** 和 **CS2 回放组件** 版本一致。图中路径仅为示例。

![设置页中 CS2 安装和更新两个区域，底部为选择 ZIP 安装包](media/gui-setup-zh.png)

### 7. 开一局练习赛，检查插件

1. 从 Steam 启动 CS2，将 **设置 → 游戏 → 启用开发者控制台** 设为 **是**。
2. 在 **开始游戏 → 练习 → 竞技** 选录像对应的地图，保留 BOT，开局并加入一方。
3. 按 **Esc 下方的反引号键** 打开控制台，逐行输入命令，每行按一次回车。

| 命令 | 应该看到什么？ |
| --- | --- |
| `meta list` | 插件列表中有 `CounterStrikeSharp`、`dtr-controller` 和 `dtr-hider`。 |
| `css_plugins list` | 已加载的插件中有 DemoTracer。 |
| `dtr_runtime` | 输出包含 `compatible=True` 和 `ready=True`。 |
| `dtr_doctor` | `map` 与录像一致，`safe_replay_targets` 大于 0，说明有可用于回放的 BOT。 |

### 8. 播放第一个回合

1. 热身结束后，切回 DemoTracer，在 **回放库** 打开比赛。
2. 选一个回合。导出多个回合时，可选 **单轮** 或 **连续**。
3. 点 **复制回放命令**，把整条命令粘贴到 CS2 控制台，按回车。

![回放面板示例，顶部可切换连续和单轮，蓝色按钮复制回放命令](media/gui-command-zh.png)

回合自动重启，冻结时间结束后 BOT 开始跑位。你的角色仍由自己控制。默认情况下，BOT 遇敌后可能由游戏 AI 接管。输入 `dtr_stop all` 可提前结束。

<a id="restore"></a>

## 三、恢复正常官匹环境

1. 完全退出 CS2。打开当前的 `game\csgo\gameinfo.gi`，删除第 5 步增加的 `Game csgo/addons/metamod` 那一行并保存。游戏更新后请勿用旧备份覆盖新版文件。
2. 回到 Steam **属性 → 通用 → 启动选项**，移除 `-insecure`，恢复之前的选项。
3. 从 Steam 重新启动 CS2。可以先开一局练习赛验证，按本教程安装时，`meta list` 此时应变成未知命令。如果仍能列出插件，先检查其他加载方式，暂时不要排队。
4. 文件改乱或仍有启动异常时，在 Steam **属性 → 已安装文件 → 验证游戏文件的完整性** 中[修复游戏文件](https://help.steampowered.com/zh-cn/faqs/view/0C48-FCBD-DA71-93EB/)。验证不会替你清掉所有额外插件文件。

下次想回放，重新加上启动选项和 Metamod 那一行，再启动游戏。无需重新转换已有的 DTR。

## 常见问题

| 现象 | 先检查这里 |
| --- | --- |
| 找不到「手动安装」 | 先在「CS2 安装」选好路径，再到「更新」展开。 |
| 游戏更新后 `meta list` 变成未知命令 | 检查启动选项、`addons` 层级和第 5 步那行是否还在。 |
| `meta list` 有输出，但没有 CounterStrikeSharp | 检查 `counterstrikesharp.vdf`、`dotnet` 文件夹和 x64 运行库。 |
| `dtr_runtime` 不可用或 `ready=False` | 核对两个前置插件的版本，退出游戏，安装与桌面应用同版的完整 Playback 包后重启。 |
| 能复制命令，BOT 却没动 | 确认是自己开的练习赛，地图一致、热身已结束、队伍里有 BOT。查看 `dtr_doctor` 和回放命令旁的最近一次执行结果。 |

更多资料见[命令参考](COMMANDS.md)和[插件版本要求](../server/README.md#shared-hook-runtime)。
