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
| 001 | [Workspace 搭建与 L1 基础 crate 迁入](task/001-workspace-and-l1-migration.md) | `done` | 无 | 纯 Rust Cargo Workspace、`aoidos-platform` 与 `aoidos-foundation` 迁入、`AGENTS.md` 与 `ai-docs/`（随 PR #1 合入） |
| 002 | [`xtask` 质量入口、Git hooks 与三平台 CI 接入](task/002-ci-and-xtask-tooling.md) | `done` | 001 | `xtask`、`.githooks/hooks.rs` 与三平台 GitHub Actions（PR #1 全部 5 项检查通过并合入） |
| 003 | [下游消费仓接入与单一权威源收口](task/003-consumer-integration.md) | `ready` | 002、004 | `aoidos-historia` 与 `aoidos-echo` 接入 `aoidos-kit`（`aoidos-platform`、`aoidos-foundation`、`aoidos-xtask`），并清理 `aoidos-historia` 内原有 L1 副本 |
| 004 | [`aoidos-platform` 扩充与可复用 `aoidos-xtask` 抽离](task/004-reusable-xtask-and-platform-primitives.md) | `in-progress` | 001、002 | `aoidos-platform` 新增 `cache_dir` / 原子写入 / 超时进程树清理与可选 OS FFI feature；抽离跨仓库可复用 `aoidos-xtask` 库并将 `crates/xtask` 收薄 |
