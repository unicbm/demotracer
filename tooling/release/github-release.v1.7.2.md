# DemoTracer v1.7.2

[Source and build scripts / 源码与构建脚本](https://github.com/unicbm/demotracer/tree/v1.7.2) · [Build instructions / 构建说明](https://github.com/unicbm/demotracer/blob/v1.7.2/docs/DEVELOPMENT.md)

## Parsing performance

- Experimental fast parsing now avoids redundant work and uses less memory to process demos more quickly.
- This option remains off by default. You can enable it in Settings.

## Batch imports

- Import up to **1,024 demos** at a time.
- Select demo files, ZIP archives and RAR archives together. The total unpacked size limit is 32 GiB.
- Track progress and cancel while the app prepares a large batch.

## Interface improvements

- Updated the layouts of the replay library, archive details and batch task views.
- Improved pagination. Returning to a list now restores your position and keyboard focus.
- Improved readability in light and dark modes and at larger text sizes.

## Other improvements

- Telemetry uses fewer background resources during batch tasks. Privacy settings are unchanged.

## Updating

Update the desktop app and Playback together to **1.7.2**. Existing `.dtr` files do not need to be reconverted.

---

## 解析性能优化

- 优化了「实验性加速解析」算法，减少重复计算和内存开销，缩短 Demo 解析时间。
- 该选项仍默认关闭，可在设置中手动开启。

## 批量导入增强

- 单次导入上限提升至 **1,024 份 Demo**。
- 支持混合导入 Demo、ZIP 和 RAR 文件，解压总量上限为 32 GiB。
- 大批量导入时可以查看准备进度，也可以在准备阶段取消操作。

## 界面与交互优化

- 优化了回放库、存档详情和批量任务页面的布局。
- 改进了列表分页，返回列表时保留浏览位置和键盘焦点。
- 改善了深色模式、浅色模式和大字号下的显示效果。

## 其他优化

- 优化了遥测发送机制，减少批量任务期间的后台资源占用。隐私设置保持不变。

## 更新说明

请将桌面端和 Playback 同步更新至 **1.7.2**。已有的 `.dtr` 文件无需重新转换。
