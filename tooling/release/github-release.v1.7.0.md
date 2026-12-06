# DemoTracer v1.7.0

[Source and build scripts / 源码与构建脚本](https://github.com/unicbm/demotracer/tree/v1.7.0) · [Build instructions / 构建说明](https://github.com/unicbm/demotracer/blob/v1.7.0/docs/DEVELOPMENT.md)

- Starting with 1.7.0, the desktop GUI, converter and Playback share the AGPL-3.0-only license for first-party code. Source and build scripts are available from the matching release tag.
- For complete single-file demos with no recorded player inputs, including some Perfect World matches, the converter now approximates shots, reloads and throws from events and entity states. Reconvert the original demo to use this feature.
- Contact handoff now requires a current sighting so that stale visibility records cannot end replay control early.

Update the desktop app and Playback together. Existing .dtr files remain playable.

---

- 从 1.7.0 起，桌面 GUI、转换器和 Playback 的自有代码统一采用 AGPL-3.0-only。可从对应版本标签获取源码和构建脚本。
- 部分完美世界录像缺少全部玩家指令。对于这类完整的单文件 Demo，转换器会根据比赛事件和实体状态尝试还原开枪、换弹和投掷动作。请重新转换原始 Demo，实际动作可能与原录像有偏差。
- 修正接触交接判定，避免仅凭过期的可见记录提前交还 Bot 控制权。

请同时更新桌面端和 Playback。现有 .dtr 文件仍可回放。
