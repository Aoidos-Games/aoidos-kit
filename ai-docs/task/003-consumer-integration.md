# 003 — 下游消费仓接入与单一权威源收口

- 状态：`in-progress`
- 依赖：[002 — `xtask` 质量入口与三平台 CI 接入](002-ci-and-xtask-tooling.md)

## 目标与范围

确定 `aoidos-kit` 的跨仓集成方式（Git 锁定提交 / tag 或内部 registry），推动 `aoidos-historia` 切换依赖至 `aoidos-kit` 并移除本地 `crates/aoidos-platform` 与 `crates/aoidos-foundation` 副本；同时支持 `aoidos-echo` 在阶段一直接消费 `aoidos-platform`。

## 设计与实施

- 遵循[分层与演进路线](../architecture/layering.md)。
- 下游切换时核对 `cargo tree --locked` 中 `glam` 仅解析[锁定的单一版本](../standards/dependencies.md)。

## 验收与验证

- [ ] `aoidos-historia` 切换至 `aoidos-kit` 后全仓 `cargo quality` 通过且无多版本 `glam`。
- [ ] `aoidos-echo` 阶段一骨架成功依赖 `aoidos-platform`。

| 环境或命令 | 预期 | 实际结果 |
| --- | --- | --- |
| 下游仓库 `cargo quality` | 退出码 0 | 未执行 |

## 结果与剩余项

按[任务索引](../task-index.md)，Historia PR #57 已接入并清理副本。Echo 接入及下游完整验收仍待确认。
