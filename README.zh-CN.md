<p align="center">
  <img src="desktop/gui/brand/demotracer-logo-color.svg" alt="DemoTracer 标志" width="112" height="112">
</p>

<h1 align="center">DemoTracer</h1>

<p align="center">
  分析 CS2 录像，查看选手和饰品，让 BOT 在本机练习赛中复现指定回合。
</p>

<p align="center">
  <a href="README.md">English</a> · <strong>简体中文</strong>
</p>

<p align="center">
  <a href="https://github.com/unicbm/demotracer/releases/latest"><strong>下载 Windows 版</strong></a>
  · <a href="docs/INSTALL.zh-CN.md"><strong>图文安装教程</strong></a>
  · <a href="docs/COMMANDS.md">控制台命令</a>
  · <a href="docs/DEVELOPMENT.md">开发文档</a>
</p>

<p align="center">
  <img src="https://github.com/unicbm/demotracer/actions/workflows/ci.yml/badge.svg" alt="CI 状态">
  <img src="https://img.shields.io/badge/platform-Windows%20x64-0078D4" alt="Windows x64">
  <img src="https://img.shields.io/badge/license-AGPL--3.0--only-blue" alt="AGPL-3.0-only">
</p>

## 第一次用，下载哪个？

Windows 10/11 64 位 · Microsoft Edge WebView2 · [下载最新版](https://github.com/unicbm/demotracer/releases/latest) · [让 Coding Agent 帮你安装](docs/INSTALL.zh-CN.md#agent)

| 你想做什么？ | 在 **Assets** 里下载 |
| --- | --- |
| [分析 Demo、看饰品、导出回合](docs/INSTALL.zh-CN.md#analysis) | 只下 `demotracer-gui-` 开头的 **.exe**。无需插件或服务器。 |
| [让 BOT 在 CS2 里复现比赛](docs/INSTALL.zh-CN.md#playback) | 另下同版 `demotracer-css-` 开头的 **.zip**，按教程安装 Metamod 和 CounterStrikeSharp。 |

回放只控制 BOT。打官匹前请先[恢复游戏环境](docs/INSTALL.zh-CN.md#restore)。

![比赛总览，可查看双方阵容、比分、回合和回放命令](docs/media/gui-match-analysis.png)

## 从一份录像开始

- **选回合**　一次最多导入 1,024 份 Demo，含 ZIP 和 RAR 内的文件（解压总量上限 32 GiB），自动识别分段录像。勾选回合，导出为 `.dtr`。
- **整理回放**　搜索比赛、记笔记、导入归档，或重新关联移动过的 Demo。
- **看饰品**　查看选手的探员、手套、皮肤、贴纸和挂件。部分物品可发送到 Inventory Simulator。

![本机回放库](docs/media/gui-replay-library.png)

![选手详情及录像中记录的饰品](docs/media/gui-cosmetic-evidence.png)

## 进游戏后能看到什么？

<table>
  <tr>
    <td align="center" width="50%"><img src="docs/media/first-person-replay-nuke.gif" alt="Nuke 第一视角回放" width="100%"><br><sub>第一视角看跑位</sub></td>
    <td align="center" width="50%"><img src="docs/media/mirage-opening-replay.gif" alt="Mirage 多名 BOT 的开局回放" width="100%"><br><sub>多名 BOT 同步复现开局</sub></td>
  </tr>
</table>

根据录像和设置，BOT 可复现跑位、视角、按键、购买和投掷等操作，也可同步昵称、头像、准星和饰品。默认遇敌后，游戏 AI 可以接管 BOT。画面、比分和统计由 CS2 处理。

可用的 Subtick 输入会自动导出，冻结时间最多预播 120 秒。缺失关键数据时，部分动作只能近似还原，严重时会无法转换。

## 更新与隐私

桌面应用和回放组件请保持同一版本。只做分析的用户只需更新桌面应用。官方构建以 `unicbm` 在[本仓库发布页](https://github.com/unicbm/demotracer/releases)提供的文件为准。

Demo、回放归档和日志保存在本机。默认开启匿名汇总统计，活跃用户估算需另行同意。更新检查、Steam 资料请求和统计范围见[联网说明](docs/ONLINE_SERVICES.md)。

## 源码与致谢

从 1.7.0 起，桌面应用、转换器和回放组件一同按 [AGPL-3.0-only](LICENSE) 发布。查看某一版本的源码时，请检出对应版本标签并初始化子模块。参见[构建指南](docs/DEVELOPMENT.md)、[贡献指南](CONTRIBUTING.md)和[文档目录](docs/README.md)。

项目基于 [CS2-Bot-Controller](https://github.com/XBribo/CS2-Bot-Controller)、[CS2-Bot-Hider](https://github.com/XBribo/CS2-Bot-Hider)、[CS2-Bot-Improver](https://github.com/ed0ard/CS2-Bot-Improver)、[demoparser](https://github.com/LaihoE/demoparser)、[minidemo-encoder](https://github.com/csgowiki/minidemo-encoder)、Metamod:Source 和 CounterStrikeSharp 构建。早期从离散轨迹重建连续移动的工作参考了 minidemo-encoder。

第三方组件和素材保留各自的许可，先前授予的许可不变。另见[商标与官方构建说明](TRADEMARKS.md)。
