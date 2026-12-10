# aoidos-kit

`aoidos-kit` 是 Aoidos-Games 组织的纯 Rust Cargo Workspace（Apache-2.0），承接跨项目可复用的基础库与引擎基础设施，服务于 `aoidos-historia`、`aoidos-echo` 及组织内其他 Rust 项目。

## 当前工作区成员

| Crate | 职责 | 外部依赖 |
| --- | --- | --- |
| `aoidos-platform` | 宿主信息、可移植相对路径与 Windows 设备名校验、目录包含边界与 Unix 权限、后台进程执行、换行规范化与系统标准目录 | 无（纯标准库） |
| `aoidos-foundation` | 右手米制世界空间数学（`Vec3`、`Quat`、`Aabb`、`view_rotation`、`slide_xz`） | `glam = "=0.33.12"` |

| 入口 | 内容 |
| --- | --- |
| [架构设计](ai-docs/architecture/README.md) | 工作区分层、跨平台基础契约、空间数学契约与演进路线 |
| [工程规范](ai-docs/standards/README.md) | 依赖管理、分层检查、Rust 规范、测试、评审与 CI |
| [任务索引](ai-docs/task-index.md) | 迁移记录、工具链建设与消费仓接入路线 |
| [仓库协作指南](AGENTS.md) | 在仓库中工作时的文档入口和变更约定 |
| [Apache License 2.0](LICENSE) | 仓库许可证（`Apache-2.0`） |
