# 002 — `xtask` 质量入口、Git hooks 与三平台 CI 接入

- 状态：`in-progress`
- 依赖：[001 — Workspace 搭建与 L1 基础 crate 迁入](001-workspace-and-l1-migration.md)

## 目标与范围

为 `aoidos-kit` 补齐 `crates/xtask`（提供 `cargo format`、`cargo lint [layering|clippy] --check`、`cargo quality`、`cargo ub-check`、`cargo dependency-audit`、`cargo hooks <install|check>`）、本机 Rust Git hooks（`.githooks/hooks.rs`）以及三平台 GitHub Actions（`ci.yml`、`nightly.yml`、`dependabot.yml` 与共享 composite actions）。

## 设计与实施

- 遵循[Cargo 工具链](../standards/toolchain.md)、[分级依赖规范](../standards/layering.md)、[提交规范](../standards/commits.md)与[持续集成](../standards/ci.md)。
- `crates/xtask/src/layering.rs` 强制校验：
  1. 所有 workspace 成员均已登记分层且依赖严格向下；
  2. `aoidos-platform` 永久零外部依赖；
  3. 禁止反向依赖 `historia-*` / `echo-*` 产品 crate；
  4. L1–L3 层禁止引入 `bevy` / `slint` / `wgpu` / `ffmpeg-next`。
- `.githooks/hooks.rs` 复用本机 Rust 钩子设计：`pre-commit` 阻止直接提交至 `main`，`pre-push` 执行 `cargo format --check`。

## 验收与验证

- [x] `crates/xtask`、`.cargo/config.toml`、`.githooks/hooks.rs` 与 `.github/` 全部落位。
- [ ] 在具备 Rust `1.100.1` 工具链的环境执行 `cargo quality`、`cargo ub-check`、`cargo dependency-audit` 与 `cargo hooks install`。
- [ ] 推送后在 GitHub Actions 确认三平台 `ci.yml` 与 `miri` 全绿。

| 环境或命令 | 预期 | 实际结果 |
| --- | --- | --- |
| `rustc --edition 2024 -D warnings -F unsafe_code .githooks/hooks.rs` | 编译零警告 | 通过（`rustc 1.100.0`） |
| `cargo quality` | 退出码 0 | 待执行（当前宿主已装 `rustc 1.100.0`，尚未安装 `cargo` / `rustup`） |
| `cargo ub-check` | Miri 通过 | 待执行（待安装 `cargo` / `rustup`） |
| `cargo dependency-audit` | 通过 `deny.toml` 审计 | 待执行（待安装 `cargo` / `rustup`） |

## 结果与剩余项

`xtask` 通用调度（含 `format`、`lint`、`quality`、`ub-check`、`coverage`、`dependency-audit`、`test-plan`、`verify-changed`、`hooks` 与原子安装锁）、`.githooks/hooks.rs` 与 `.github/` CI 配置已全部落位；待安装 `cargo` / `rustup` 或推送至 GitHub Actions 完成全仓实跑验证后标记为 `done`。
