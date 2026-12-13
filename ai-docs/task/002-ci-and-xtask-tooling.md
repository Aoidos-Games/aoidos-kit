# 002 — `xtask` 质量入口、Git hooks 与三平台 CI 接入

- 状态：`done`
- 依赖：[001 — Workspace 搭建与 L1 基础 crate 迁入](001-workspace-and-l1-migration.md)

## 目标与范围

为 `aoidos-kit` 补齐 `crates/xtask`（提供 `cargo format`、`cargo lint [layering|clippy] --check`、`cargo quality`、`cargo ub-check`、`cargo dependency-audit`、`cargo hooks <install|check>`）、本机 Rust Git hooks（`.githooks/hooks.rs`）以及三平台 GitHub Actions（`ci.yml`、`nightly.yml`、`dependabot.yml` 与共享 composite actions）。

## 设计与实施

- 遵循[Cargo 工具链](../standards/toolchain.md)、[分级依赖规范](../standards/layering.md)、[提交规范](../standards/commits.md)与[持续集成](../standards/ci.md)。
- `crates/xtask/src/layering.rs` 强制校验：
  1. 所有 workspace 成员均已登记分层且依赖严格向下；
  2. `aoidos-platform` 当时零外部依赖（任务 004 起允许可选 OS 依赖）；
  3. 禁止反向依赖 `historia-*` / `echo-*` 产品 crate；
  4. L1–L3 层禁止引入 `bevy` / `slint` / `wgpu` / `ffmpeg-next`。
- `.githooks/hooks.rs` 复用本机 Rust 钩子设计：`pre-commit` 阻止直接提交至 `main`，`pre-push` 执行 `cargo format --check`。

## 验收与验证

- [x] `crates/xtask`、`.cargo/config.toml`、`.githooks/hooks.rs` 与 `.github/` 全部落位。
- [x] 执行 `cargo quality`、`cargo ub-check` 与 `cargo dependency-audit`。
- [ ] 本机 `cargo hooks install` 未留存回执。
- [x] 推送后在 GitHub Actions 确认三平台 `ci.yml` 与 `miri` 全绿。

| 环境或命令 | 预期 | 实际结果 |
| --- | --- | --- |
| `rustc --edition 2024 -D warnings -F unsafe_code .githooks/hooks.rs` | 编译零警告 | 通过（`rustc 1.100.0`） |
| `cargo quality` | 退出码 0 | 后续通过，见[任务 007](007-aoidos-media-sdk-v1-upgrade.md) |
| `cargo ub-check` | Miri 通过 | 后续通过，见任务 007 |
| `cargo dependency-audit` | 通过 `deny.toml` 审计 | 后续通过，见任务 007 |

## 结果与剩余项

[任务索引](../task-index.md)记录 PR #1 的 5 项检查全部通过并合入。本页未记录本机安装 Git hooks 的回执。
