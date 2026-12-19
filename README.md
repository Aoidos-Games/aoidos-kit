# aoidos-kit

`aoidos-kit` 是 Aoidos-Games 组织的纯 Rust Cargo Workspace（Apache-2.0），承接 `aoidos-historia`、`aoidos-echo` 及组织内其他 Rust 项目的领域基础库与媒体适配；通用平台原语和工程调度内核已迁移至公开上游 [`yuki-kit`](https://github.com/Yuki-Nagori/yuki-kit) 并通过固定提交 SHA 复用。

## 当前工作区成员

| Crate | 职责 | 外部依赖 |
| --- | --- | --- |
| `aoidos-platform` | 标准目录解析、可移植相对路径、换行规范化与目录边界/原子写入/文件锁；`host`、`process`、`file_publication`、`crash`、`sdk` 等通用原语直接重导出自 `yuki-platform` | `yuki-platform`（固定 `rev`）；可选 `file-publication` / `crash-reporting` / `sdk-discovery` 透传 |
| `aoidos-foundation` | 右手米制世界空间数学（`Vec3`、`Quat`、`Aabb`、`view_rotation`、`slide_xz`） | `glam = "=0.33.12"` |
| `aoidos-media` | 安全媒体领域类型、组件化 SDK 锁定、单次遍历 16kHz Mono PCM 重采样、ASS 光栅化与 FFmpeg 解码抽象 | 默认仅 `yuki-platform`；可选 `native-ffmpeg` / `native-libass` 对接 `aoidos-sdk` v1.0.0 组件 |
| `xtask` | 本仓库薄调度二进制与 `kit-git-hook`（核心复用 `yuki-xtask`） | `yuki-xtask`（固定 `rev`） |

| 入口 | 内容 |
| --- | --- |
| [架构设计](ai-docs/architecture/README.md) | 工作区分层、跨平台基础契约、空间数学、媒体 SDK 边界与 `yuki-kit` 复用关系 |
| [工程规范](ai-docs/standards/README.md) | 依赖管理、分层检查、Rust 规范、测试、评审与 CI |
| [任务索引](ai-docs/task-index.md) | 迁移记录、工具链建设与消费仓接入路线 |
| [仓库协作指南](AGENTS.md) | 在仓库中工作时的文档入口和变更约定 |
| [Apache License 2.0](LICENSE) | 仓库许可证（`Apache-2.0`） |
