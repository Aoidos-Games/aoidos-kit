# aoidos-kit

`aoidos-kit` 是 Aoidos-Games 组织的纯 Rust Cargo Workspace（Apache-2.0），承接跨项目可复用的基础库与引擎基础设施，服务于 `aoidos-historia`、`aoidos-echo` 及组织内其他 Rust 项目。

## 当前工作区成员

| Crate | 职责 | 外部依赖 |
| --- | --- | --- |
| `aoidos-platform` | 宿主信息、可移植相对路径与 Windows 设备名校验、目录包含边界、原子写入与 Unix 权限、后台/超时进程执行、换行规范化、系统配置/数据/缓存目录及可选 OS 原语 | 默认无（纯标准库）；可选 `file-publication` / `crash-reporting` / `sdk-discovery` |
| `aoidos-foundation` | 右手米制世界空间数学（`Vec3`、`Quat`、`Aabb`、`view_rotation`、`slide_xz`） | `glam = "=0.33.12"` |
| `aoidos-media` | 安全媒体领域类型、组件化 SDK 锁定、PCM 重采样、ASS 光栅化与 FFmpeg 解码抽象 | 默认仅 `aoidos-platform`；可选 `native-ffmpeg` / `native-libass` 对接 `aoidos-sdk` v1.0.0 组件 |
| `aoidos-xtask` | 跨仓库可复用的工程调度内核（数据驱动分层检查、Miri、覆盖率基线、依赖审计、增量范围规划与本机 Rust Git hooks） | `aoidos-platform`、`serde_json = "=1.0.157"` |

| 入口 | 内容 |
| --- | --- |
| [架构设计](ai-docs/architecture/README.md) | 工作区分层、跨平台基础契约、空间数学、媒体 SDK 边界与演进路线 |
| [工程规范](ai-docs/standards/README.md) | 依赖管理、分层检查、Rust 规范、测试、评审与 CI |
| [任务索引](ai-docs/task-index.md) | 迁移记录、工具链建设与消费仓接入路线 |
| [仓库协作指南](AGENTS.md) | 在仓库中工作时的文档入口和变更约定 |
| [Apache License 2.0](LICENSE) | 仓库许可证（`Apache-2.0`） |
