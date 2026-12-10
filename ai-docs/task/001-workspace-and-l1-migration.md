# 001 — Workspace 搭建与 L1 基础 crate 迁入

- 状态：`in-progress`
- 依赖：无

## 目标与范围

搭建 `aoidos-kit` 纯 Rust Cargo Workspace（Rust 2024、`resolver = "3"`、`Apache-2.0`），按 Aoidos-Games 可复用 crate 分层设计，从 `Aoidos-Games/aoidos-historia` 迁入两个已完成零上层耦合的 L1 基础 crate，并参考 `yuki-platform` 为 `aoidos-platform` 补齐纯标准库跨平台宿主、权限、设备名与进程原语：

- `crates/aoidos-platform`（纯标准库，零外部依赖）
- `crates/aoidos-foundation`（仅依赖 `glam = "=0.33.12"`）

同时建立统一的 `AGENTS.md`、`ai-docs/`、`rust-toolchain.toml` 与 `deny.toml`。

## 设计与实施

- 迁移来源：`Aoidos-Games/aoidos-historia` commit `b6f49c12d9f30cfa5d517de94bac51534a9056dc1538824afee1324992107d14`（SHA-256 对象格式），原路径 `crates/aoidos-platform/` 与 `crates/aoidos-foundation/`；跨平台宿主/进程/文件权限与 Windows 设备名原语参考自有 Apache-2.0 仓库 `panta` 的 `crates/yuki-platform/` 精选纯标准库部分并保持 `unsafe_code = "forbid"`。
- 两 crate 清单改为继承根 `[workspace.package]`（`edition`、`license`、`repository`）与 `[workspace.lints]`（`unsafe_code = "forbid"`、`warnings = "deny"`、`clippy::expect_used = "deny"`、`clippy::unwrap_used = "deny"`）。
- `aoidos-historia` 内的原有副本暂不删除，待本仓库完成工具链与 CI 验收（任务 002）后在任务 003 统一切换依赖并清理副本。

## 验收与验证

- [x] Workspace 根配置、`rust-toolchain.toml`、`deny.toml` 与统一 `AGENTS.md`/`ai-docs/` 落位。
- [x] `aoidos-platform` 与 `aoidos-foundation` 源码与单测完整迁入。
- [ ] 在具备 Rust `1.100.1` 工具链的环境执行 `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings` 与 `cargo test --workspace` 并生成 `Cargo.lock`。

| 环境或命令 | 预期 | 实际结果 |
| --- | --- | --- |
| `rustc --edition 2024 --test -D warnings -F unsafe_code crates/aoidos-platform/src/platform.rs` | 编译零警告且全部单测通过 | 通过（`rustc 1.100.0`，17 passed / 0 failed） |
| `cargo fmt --all -- --check` | 退出码 0 | 待执行（当前宿主已装 `rustc 1.100.0`，尚未安装 `cargo` / `rustup`） |
| `cargo clippy --workspace --all-targets -- -D warnings` | 退出码 0 | 待执行（待安装 `cargo` / `rustup`） |
| `cargo test --workspace` | 全部单测通过 | 待执行（待安装 `cargo` / `rustup`） |

## 结果与剩余项

`aoidos-platform` 已通过 `rustc 1.100.0` 编译与 17 项单元测试；`aoidos-foundation` 与 `xtask` 含外部依赖（`glam` / `serde_json`），待安装 `cargo` / `rustup` 后执行全仓 `cargo quality` 并生成 `Cargo.lock`。
