# 架构索引

`aoidos-kit` 是 Aoidos-Games 组织的纯 Rust 基础库工作区。架构契约按模块与边界维护，不绑定具体任务编号。实现状态统一见[任务索引](../task-index.md)。

| 专题 | 内容 |
| --- | --- |
| [分层与演进路线](layering.md) | 组织级基础库定位、当前成员职责与未来候选 crate 准入条件 |
| [跨平台基础 `aoidos-platform`](platform.md) | 宿主、可移植路径、目录边界、原子写入、进程与可选 OS 原语契约 |
| [空间基础 `aoidos-foundation`](foundation.md) | 右手米制 3D 坐标系、单位与基础碰撞几何契约 |
| [媒体适配 `aoidos-media`](media.md) | SDK v1.0.0 组件运行时、`sdk-lock.toml`、播放时间轴与原生回归 |
| [工程调度库 `aoidos-xtask`](xtask.md) | 跨仓库可复用的分层检查、Miri、覆盖率、增量验证与 Git hooks 内核 |
