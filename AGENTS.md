# 仓库协作指南

`aoidos-kit` 是 Aoidos-Games 组织的纯 Rust Cargo Workspace（Apache-2.0），承接组织级领域基础库与媒体适配（`aoidos-platform`、`aoidos-foundation`、`aoidos-media`）。通用平台原语与工程调度内核（`yuki-platform`、`yuki-xtask`）已迁移至公开上游 `Yuki-Nagori/yuki-kit` 并按完整提交 SHA 锁定复用。本仓库严禁反向依赖具体产品、业务领域或桌面/游戏渲染引擎适配。当前实现状态见[任务索引](ai-docs/task-index.md)。

| 工作 | 入口 |
| --- | --- |
| 工作区定位、模块契约与演进路线 | [架构总览](ai-docs/architecture/README.md) |
| 依赖版本、工作区和静态检查 | [工程规范](ai-docs/standards/README.md) |
| 新 crate、跨层接口和依赖边 | [分级依赖规范](ai-docs/standards/layering.md) |
| 实施、验证与独立评审 | [验证与评审](ai-docs/standards/validation-and-review.md) |
| 编写 Rust 或公共接口 | [Rust](ai-docs/standards/rust.md)、[注释](ai-docs/standards/comments.md) |
| 提交、PR 与合并 | [提交规范](ai-docs/standards/commits.md) |
| 新任务与验收记录 | [任务索引](ai-docs/task-index.md)、[任务模板](ai-docs/task/_template.md) |

- 补充或扩展文档前，先查索引和相关篇目，找到该主题的权威文档。架构维护公共库契约与边界，规范维护版本和工具约定，任务记录进度和验证。技术事实优先引用与锁定版本匹配的官方资料。
- 发现重复内容时，先核对并合并到权威文档，删掉重复段落，其他位置保留必要的摘要并链接到原处。遇到相互冲突的描述，先依据实现、已记录的决策或上游文档核实，再同步受影响的引用。
- 文档长到难以定位或维护时，按主题或契约拆成专题页。原入口保留简短总览和索引，同时更新所有受影响的相对链接。
- 新任务使用 `ai-docs/task/NNN-kebab-case.md` 并登记在索引，采用下一个未使用的编号。任务记录受影响的契约、成功与失败路径、已运行的检查和结果。
- 主代理先确定接口契约、验收标准和文件归属，再按互不重叠的文件范围委派批量迁移或独立修复。按[独立评审流程](ai-docs/standards/validation-and-review.md#独立评审流程)选择相关领域并执行只读检查和独立终审。豁免须在任务中记录适用条件和验证结果。
- 第一方 Rust 的解释性注释与文档注释用中文，命令、类型、API 和路径保留原标识符。具体写法见[注释规范](ai-docs/standards/comments.md)。
- **严守组织级基础库边界**：本仓库遵循 Aoidos-Games 统一分层设计，保持纯 Rust、最小依赖与零 `unsafe`（仅 `aoidos-media/src/ffi/` 在原生 feature 下例外）；禁止反向依赖 `historia-*`、`echo-*` 或任何 GPL 协议组件，L1–L3 基础与核心层禁止引入 Bevy、Slint、FFmpeg 等引擎/UI 依赖。
- 新增或升级依赖时按[依赖管理](ai-docs/standards/dependencies.md)核对标准库、已有依赖、宽松许可兼容与消费仓版本对齐；Git 依赖必须锁定完整 `rev` 并在 `deny.toml` 登记白名单。格式化、静态检查、测试与审计统一复用[工具链](ai-docs/standards/toolchain.md)的 Cargo 入口。
