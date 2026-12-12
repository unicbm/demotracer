# DemoTracer v1.7.2

[Source and build scripts / 源码与构建脚本](https://github.com/unicbm/demotracer/tree/v1.7.2) · [Build instructions / 构建说明](https://github.com/unicbm/demotracer/blob/v1.7.2/docs/DEVELOPMENT.md)

- Demos take less time to process with Experimental fast parsing enabled. This option remains off by default.
- Import up to 1,024 demos at once, mixing demo files with ZIP and RAR archives. You can cancel during preparation. The total unpacked size limit is 32 GiB.
- The replay library and archive views preserve your place and keyboard focus when you return to a list.
- The app now sends one telemetry request at a time during batch imports. Turning off a channel clears its pending data. The data collected and default settings are unchanged.

Update the desktop app and Playback together to 1.7.2. Existing .dtr files do not need to be reconverted.

---

- 启用「实验性加速解析」后，解析 Demo 所需的时间更短。该选项仍默认关闭。
- 单次最多可导入 1,024 份 Demo，支持混合选择 Demo、ZIP 和 RAR 文件。准备导入时可以取消，解压总量上限为 32 GiB。
- 改进了回放库和存档页面，返回列表时保留浏览位置和键盘焦点。
- 批量导入时，统计数据会在后台逐条发送。关闭某项统计会清空该项待发数据，统计内容和默认设置不变。

请将桌面端和 Playback 一起更新至 1.7.2。已有的 .dtr 文件无需重新转换。
