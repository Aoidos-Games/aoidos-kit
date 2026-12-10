# 任务索引

按编号实施，开始任务前完成其依赖。新增任务按[模板](task/_template.md)登记。

## 状态约定

沿用组织统一任务状态词汇：

| 状态 | 含义 |
| --- | --- |
| `draft` | 缺少范围或验收条件，不能开始 |
| `planned` | 已编排，但依赖或其他明确的开始条件尚未满足 |
| `ready` | 可开始，尚无实现 |
| `in-progress` | 正在实施 |
| `implemented` | 仓库内验证已完成，外部验收待补 |
| `blocked` | 有具体阻塞和解除条件 |
| `done` | 验收完成且有证据 |
| `deferred` | 暂不排入 |
| `cancelled` | 已取消，保留编号与原因 |

## 任务队列

| 编号 | 任务 | 状态 | 依赖 | 交付 |
| --- | --- | --- | --- | --- |
| 001 | [Workspace 搭建与 L1 基础 crate 迁入](task/001-workspace-and-l1-migration.md) | `in-progress` | 无 | 纯 Rust Cargo Workspace、`aoidos-platform` 与 `aoidos-foundation` 迁入、`AGENTS.md` 与 `ai-docs/`（待在安装 Rust 工具链的环境执行编译与测试验证） |
| 002 | [`xtask` 质量入口、Git hooks 与三平台 CI 接入](task/002-ci-and-xtask-tooling.md) | `in-progress` | 001 | `xtask`（`cargo quality`、`cargo lint layering --check`、`cargo ub-check`、`cargo dependency-audit`、`cargo hooks install`）、`.githooks/hooks.rs` 与三平台 GitHub Actions（待在具备 Rust 工具链环境实跑） |
| 003 | [下游消费仓接入与单一权威源收口](task/003-consumer-integration.md) | `planned` | 002 | `aoidos-historia` 与 `aoidos-echo` 接入 `aoidos-kit`，并清理 `aoidos-historia` 内原有 L1 副本 |
