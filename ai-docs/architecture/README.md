# 架构索引

`aoidos-kit` 是 Aoidos-Games 组织的纯 Rust 基础库工作区。通用平台原语与工程调度内核复用公开上游 `yuki-kit`。架构契约按模块与边界维护，实现状态统一见[任务索引](../task-index.md)。

| 专题 | 内容 |
| --- | --- |
| [分层与演进路线](layering.md) | 组织级基础库定位、当前成员职责与未来候选 crate 准入条件 |
| [跨平台基础 `aoidos-platform`](platform.md) | 保留的目录、路径、换行与边界契约，以及对 `yuki-platform` 的重导出边界 |
| [空间基础 `aoidos-foundation`](foundation.md) | 右手米制 3D 坐标系、单位与基础碰撞几何契约 |
| [媒体适配 `aoidos-media`](media.md) | SDK v1.0.0 组件运行时、`sdk-lock.toml`、播放时间轴与原生回归 |
| [工程调度入口 `xtask`](xtask.md) | 复用 `yuki-xtask` 的薄 CLI、分层检查、按需工具准备与 Git hooks |
