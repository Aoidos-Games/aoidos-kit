# Cargo 工具链

## Workspace

- 根目录使用 Rust 2024、显式 `resolver = "3"`、共享 `[workspace.lints]`，并通过 [rust-toolchain.toml](../../rust-toolchain.toml) 固定 Rust `1.100.1`、`rustfmt` 与 `clippy`。
- 根 [.cargo/config.toml](../../.cargo/config.toml) 以别名分发至 `crates/xtask`，依赖审计配置位于根目录 [deny.toml](../../deny.toml)。

## Cargo 入口

命令均从仓库根运行：

| 入口 | 语义 |
| --- | --- |
| `cargo format [--check]` | 就地或只读运行 `cargo fmt --all`。 |
| `cargo lint [layering\|clippy [--package <pkg>]] --check` | 执行 workspace 分层与平台库非可选依赖校验（`layering`）及全目标 Clippy（`-D warnings`）；指定 `--package <pkg>` 时以 `--locked` 单独检查目标包及其可移植 `--all-features`。 |
| `cargo test --workspace` | 运行全工作区单元测试与文档测试。 |
| `cargo quality` | 依次执行只读格式、分层检查、Clippy、默认工作区测试、按 Cargo 元数据逐包执行可选 feature 测试与 Git hook 构建校验。原生媒体由[独立 CI 作业](ci.md)验证。 |
| `cargo run -p xtask -- test-features [package ...]` | 不指定包时检查全部成员，按[可选 feature 策略](ci.md)筛选执行。指定未知包会报错退出。 |
| `cargo run -p xtask -- test-rust <--workspace \| package ...>` | 以 `--locked` 对全工作区或指定包依次执行 `cargo check --benches`、`cargo test` 与可移植 `--all-features` 测试。 |
| `cargo ub-check` | 使用固定 nightly（`nightly-2026-11-19`）的 Miri 按 Cargo 元数据检查全部默认 feature 的库和二进制单元测试，含 `aoidos-media`、`aoidos-xtask`、`xtask` 与 `kit-git-hook`。 |
| `cargo coverage` | 按需原子安装锁定的 `cargo-llvm-cov 0.9.1`，生成按 crate 与全仓的 [行覆盖率基线报告](testing.md)（`target/rust-coverage/`）。 |
| `cargo dependency-audit` | 按需原子安装锁定的 `cargo-deny 0.22.3` 并按 `deny.toml` 检查 RustSec 公告、许可证与依赖来源。 |
| `cargo test-plan [--ci [--force-full] \| --base <ref>]` | 按改动文件与 Cargo 反向依赖闭包计算并打印最小验证范围；`--ci` 从 stdin 读取路径并输出 `$GITHUB_OUTPUT` 格式的 L1/L2 JSON 数组。 |
| `cargo verify-changed [--base <ref>]` | 仅对当前工作树变更执行增量格式、分层检查、受影响包 Clippy/测试及受影响时的 Git hook 构建验证。 |
| `cargo hooks install` | 编译 `.githooks/hooks.rs` 并原子安装 `pre-commit`、`pre-push` 至 `.githooks/`，设置本地 `core.hooksPath`。 |
| `cargo hooks check` | 仅编译 `kit-git-hook` 复核构建边界，不改写本地 Git 配置。 |
