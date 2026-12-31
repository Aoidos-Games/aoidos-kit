# 工程调度入口 `xtask`

原仓库内的 `aoidos-xtask` 库已迁移至公开上游 `yuki-kit` 的 `yuki-xtask`（通过根目录 `Cargo.toml` 锁定完整 `rev`）。当前 `crates/xtask` 仅作为本仓库的薄 CLI 包装与 `kit-git-hook` 构建入口。

## 本仓策略

- [工作区策略](../../crates/xtask/src/policy.rs)登记分层、可移植 feature 和 Miri 目标。分层检查确认每个路径依赖都指向同名工作区成员，再调用 `layering::validate_metadata_with_resolved`。
- `verify-changed` 先收集变更，空差异直接返回。有变更时，通过 `PreparedChanges` 在增量规划和分层校验之间共享一次锁定的全 feature 元数据。Clippy 覆盖所有 feature，测试沿用 `quality` 的可移植范围。需要 SDK 的原生链接由[原生媒体验证](../standards/ci.md#原生媒体验证)单独覆盖。
- **工具按需准备**：通过 `yuki_xtask::provision::{Provision, Tool}` 提供 `cargo provision [--cache-info] [--quality] [--coverage] [--miri]`。
- **Miri 诊断**：CI 选包取两层测试矩阵的并集。`with_miri_targets` 根据库包名和二进制所属包过滤已登记目标。`xtask` 同时拥有调度器和 Git hook，四个成员都参与 Miri，选项与失败处理见[工具链](../standards/toolchain.md)。
- **增量 L1/L2 CI 规划**：使用 `yuki_xtask::test_scope::CiPolicy` 将共享 Action 和 SDK 摘要清单的改动纳入全量验证，输出 `packages_l1`、`packages_l2`、`packages`、`rust`、`full_scope`、`docs_only`、`hooks` 与 `miri`。
- **Git hooks**：复用 `yuki_xtask::hooks::{install, check_build}`（`locked = true`）。
