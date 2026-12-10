# Cargo 工具链

## Workspace

- 根目录使用 Rust 2024、显式 `resolver = "3"`、共享 `[workspace.lints]`，并通过 [rust-toolchain.toml](../../rust-toolchain.toml) 固定 Rust `1.100.1`、`rustfmt` 与 `clippy`。
- 根 [.cargo/config.toml](../../.cargo/config.toml) 以别名分发至 `crates/xtask`，依赖审计配置位于根目录 [deny.toml](../../deny.toml)。

## Cargo 入口

命令均从仓库根运行：

| 入口 | 语义 |
| --- | --- |
| `cargo format [--check]` | 就地或只读运行 `cargo fmt --all`。 |
| `cargo lint [layering\|clippy] --check` | 执行 workspace 分层与零依赖红线校验（`layering`）及全目标 Clippy（`-D warnings`）。 |
| `cargo test --workspace` | 运行全工作区单元测试与文档测试。 |
| `cargo quality` | 依次执行只读格式、分层检查、Clippy、全量测试与 Git hook 构建校验。 |
| `cargo ub-check` | 使用固定 nightly（`nightly-2026-11-19`）的 Miri 检查 `aoidos-platform`、`aoidos-foundation` 与 `xtask` 的纯 Rust 单元测试。 |
| `cargo coverage` | 按需原子安装锁定的 `cargo-llvm-cov 0.9.1`，生成按 crate 与全仓的 85% 行覆盖率基线报告（`target/rust-coverage/`）。 |
| `cargo dependency-audit` | 按需原子安装锁定的 `cargo-deny 0.22.3` 并按 `deny.toml` 检查 RustSec 公告、许可证与依赖来源。 |
| `cargo test-plan [--base <ref>]` | 按改动文件与 Cargo 反向依赖闭包计算并打印最小验证范围。 |
| `cargo verify-changed [--base <ref>]` | 仅对当前工作树变更执行增量格式、分层检查、受影响包 Clippy/测试及受影响时的 Git hook 构建验证。 |
| `cargo hooks install` | 编译 `.githooks/hooks.rs` 并原子安装 `pre-commit`、`pre-push` 至 `.githooks/`，设置本地 `core.hooksPath`。 |
| `cargo hooks check` | 仅编译 `kit-git-hook` 复核构建边界，不改写本地 Git 配置。 |
