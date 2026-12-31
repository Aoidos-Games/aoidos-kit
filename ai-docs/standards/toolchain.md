# Cargo 工具链

## Workspace

- 根目录使用 Rust 2024、`rust-version = "1.100"`、显式 `resolver = "3"`、共享 `[workspace.lints]`，并通过 [rust-toolchain.toml](../../rust-toolchain.toml) 固定 Rust `1.101.0`、`rustfmt` 与 `clippy`。
- 根 [.cargo/config.toml](../../.cargo/config.toml) 以 `--locked` 别名分发至 `crates/xtask`（复用 `yuki-xtask`），依赖审计配置位于根目录 [deny.toml](../../deny.toml)。

## Cargo 入口

命令均从仓库根运行：

| 入口 | 语义 |
| --- | --- |
| `cargo format [--check]` | 就地或只读运行 `cargo fmt --all`。 |
| `cargo lint [layering\|clippy [--package <pkg>]] --check` | 执行锁定分层检查与工作区路径依赖边界校验（`layering`）及全目标 Clippy（`-D warnings`）；指定 `--package <pkg>` 时以 `--locked` 单独检查目标包及其可移植 `--all-features`。 |
| `cargo test --workspace` | 运行全工作区单元测试与文档测试。 |
| `cargo quality` | 依次执行只读格式、分层检查、Clippy、锁定全工作区与 `aoidos-platform` 全 feature 测试，以及 Git hook 构建校验。 |
| `cargo provision [--cache-info] [--quality] [--coverage] [--miri]` | 按需准备锁定的 `cargo-deny`、覆盖率工具或隔离 Miri 工具链，或输出缓存键与目录。 |
| `cargo test-rust <--workspace \| package ...>` | 以 `--locked` 对全工作区或指定包依次执行 `cargo check --benches`、`cargo test` 与可移植 `--all-features` 测试。 |
| `cargo ub-check [--quick] [--isolated] [--packages=<包名,...>]` | 固定 nightly 的 Miri 默认检查全部库和二进制。`--packages=aoidos-platform,xtask` 只检查平台库、调度器与 Git hook。空包名、重复项、未知包或重复选项在启动工具链前报错。`--quick` 为 Miri 子进程设置 `YUKI_MIRI_SMALL=1`，本仓当前测试仍使用原尺寸夹具。`--isolated` 使用独立工具链目录。 |
| `cargo coverage` | 准备[原生 SDK](../architecture/media.md) 后，按需安装锁定的 `cargo-llvm-cov`，以全 feature 生成按 crate 与全仓的 [行覆盖率基线报告](testing.md)。 |
| `cargo dependency-audit` | 按 `deny.toml` 检查 RustSec 公告、许可证、`required-git-spec = "rev"`、Windows 绑定单版本与依赖来源。 |
| `cargo test-plan [--ci [--force-full \| --base <ref>] \| --base <ref>]` | 按改动文件与 Cargo 反向依赖闭包计算并打印最小验证范围；`--ci` 输出 `$GITHUB_OUTPUT` 格式的 L1/L2 JSON 数组与 `miri` 标志。 |
| `cargo verify-changed [--base <ref>]` | 空差异直接跳过。对代码变更检查格式、分层与路径边界。受影响包运行全 feature Clippy 和 `test-rust` 的可移植测试，按需验证 Git hook 构建。 |
| `cargo hooks install` | 编译 `.githooks/hooks.rs` 并原子安装 `pre-commit`、`pre-push` 至 `.githooks/`，设置本地 `core.hooksPath`。 |
| `cargo hooks check` | 仅编译 `kit-git-hook` 复核构建边界，不改写本地 Git 配置。 |
