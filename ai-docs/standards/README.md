# 工程规范

这里维护 `aoidos-kit` 的工程约定和工具选型。模块契约见[架构索引](../architecture/README.md)，实现与迁移进度见[任务索引](../task-index.md)。

| 工作 | 规范 |
| --- | --- |
| 选版本、加依赖、控制零/最小依赖图 | [依赖管理](dependencies.md) |
| crate 分级、允许依赖边与静态检查 | [分级依赖规范](layering.md) |
| 配置 workspace、工具链锁定与检查入口 | [Cargo 工具链](toolchain.md) |
| Rust 模块、模型边界、错误与安全 | [Rust](rust.md) |
| 注释、公共 API 文档、兼容标记与 Apache-2.0 源码署名 | [注释、契约与源码署名](comments.md) |
| 测试布局、断言质量、Miri 门控与覆盖率基准 | [测试规范](testing.md) |
| 变更分级、分领域检查与独立评审 | [验证与评审](validation-and-review.md) |
| Git、分支、提交、PR 与钩子 | [提交规范](commits.md) |
| 仓库文件、产物忽略与文档维护 | [仓库文件与文档维护](repository.md) |
| 三平台测试、Miri 与依赖审计 CI | [持续集成](ci.md) |
