# 工程调度入口 `xtask`

原仓库内的 `aoidos-xtask` 库已迁移至公开上游 `yuki-kit` 的 `yuki-xtask`（通过根目录 `Cargo.toml` 锁定完整 `rev`）。当前 `crates/xtask` 仅作为本仓库的薄 CLI 包装与 `kit-git-hook` 构建入口。

## 本仓策略

- **分层校验**：调用 `yuki_xtask::metadata::load_resolved_locked` + `layering::validate_metadata_with_resolved`，并额外校验所有路径依赖均指向工作区内部成员（防止误引入仓外本地路径）。
- **工具按需准备**：通过 `yuki_xtask::provision::{Provision, Tool}` 提供 `cargo provision [--cache-info] [--quality] [--coverage] [--miri]`。
- **Miri 诊断**：支持 `cargo ub-check [--quick] [--isolated]`，CI PR 使用隔离且快速的 `--isolated --quick` 模式，全量/定期运行完整模式。
- **增量 L1/L2 CI 规划**：使用 `yuki_xtask::test_scope::CiPolicy` 排除 `.github/scripts/` 独立路径，输出 `packages_l1`、`packages_l2`、`packages`、`rust`、`full_scope`、`docs_only`、`hooks` 与 `miri`。
- **Git hooks**：复用 `yuki_xtask::hooks::{install, check_build}`（`locked = true`）。
