# 013 分层测试规划（L1/L2）与组织级可复用 GitHub Actions

- 状态：`done`
- 依赖：004、012

## 目标

在 `aoidos-kit` 抽离并统一分层测试规划（L1/L2）、支持 `--locked` 的按包质量执行入口，以及可供组织内各仓库（`aoidos-kit`、`aoidos-historia` 等）通过 `Aoidos-Games/aoidos-kit/.github/actions/<name>@<commit-sha>` 锁定引用的可复用 GitHub Actions，并在 `aoidos-kit` 自身 CI 落地验证。

## 契约与范围

1. `aoidos-xtask` 公开 API（向后兼容）：
   - `test_scope::ChangePlan` 新增 `packages_l1: BTreeSet<String>`（直接受影响包）与 `packages_l2: BTreeSet<String>`（反向依赖闭包中的下游包，不含 L1），保留 `packages: BTreeSet<String>`（L1 ∪ L2 合并视图）。全量回退时 `packages_l1` 为空、`packages_l2` 与 `packages` 为全工作区包集合。
   - `test_scope` 提供可被 CI `changed-paths` 与下游产品仓复用的公共辅助：`ChangePlan::write_github_outputs`、`ChangePlan::to_json`、`json_array`、`reverse_dependency_map`、`split_l1_l2`、`plan_for_paths_with_fallback`、`write_ci_plan`。
   - 顶层新增 `run_clippy_locked(project, packages, all_features_packages)` 与 `run_rust_tests_locked(project, packages, all_features_packages)`，支持 `--locked` 按单包/多包/全工作区执行，并仅对命中范围且列于 `all_features_packages` 的包逐包追加 `--all-features`。
2. 组织级可复用 GitHub Actions（`.github/actions/*`）：
   - `project-toolchain`：恢复共享 Cargo 下载缓存 + 按 `components`（支持逗号列表或 `all`）安装 `rust-toolchain.toml` 锁定的最小 Rust 工具链及组件。
   - `rust-deps-cache`：按 `profile` 恢复/保存 `target/debug/{.fingerprint,build,deps}` 第三方依赖层，保存前自动清理 workspace 一方产物，支持 `save-downloads`、`cache-hit`、`downloads-hit` 开关与并发安全。
   - `cargo-tool-cache`：按工具名与版本/锁文件独立恢复/保存 `.toolchain/tools/<tool>` 锁定外部工具，兼容 `.complete` 标记与 `bin/<tool>`（含 `.exe`）检测。
   - `linux-apt-install`：带指数退避重试与超时的 Ubuntu `apt-get` 下载与离线安装封装（参考 `aoidos-historia/.github/actions/linux-apt-install/action.yml`）。
3. `aoidos-kit` 自身落地与清理：
   - `crates/xtask` 补充 `test-plan --ci`、`lint clippy --package <pkg> --check`、`test-rust <package|--workspace>` 入口，直接驱动 CI 作业。
   - 更新 `.github/workflows/ci.yml`：改用 `xtask test-plan --ci` 计算范围，采用 L1 → L2 按 crate 独立的 `matrix.package` 并行作业（`fail-fast: false`，空矩阵守卫，缓存单实例保存）及上述统一 Actions。
   - 删除已被 `aoidos-xtask` 与 `crates/xtask` 替代的 `.github/scripts/ci_scope.py`、`.github/scripts/test_ci_scope.py` 与 `.github/scripts/check-workspace.sh`，同步 `ai-docs/standards/ci.md` 与 `ai-docs/standards/toolchain.md`。

## 验收与验证记录

- [x] `aoidos-xtask` 单测（L1/L2 拆分、空集、传递闭包、环依赖、JSON/GitHub 输出、Miri 门控、`run_clippy_locked` / `run_rust_tests_locked`）与 `crates/xtask` CLI 集成测试
- [x] `cargo quality`（格式、分层、全目标 Clippy、全工作区单测、可移植 `--all-features` 测试、`kit-git-hook` 构建校验全部通过）
- [x] `cargo ub-check`（Miri，全部纯 Rust 库与二进制单元测试通过）
- [x] `cargo dependency-audit`（`advisories ok, bans ok, licenses ok, sources ok`）
- [x] 分领域只读检查（Rust API & Test Reviewer + CI & Actions Reviewer，宿主同款模型，推理强度未知）：修复 7 项发现（`ci.yml` 移除覆盖隐式 `success()` 的 `!cancelled()` 并在 `test-l2` 显式校验 `needs.scope.result == 'success'`、`format-and-lint` 补齐 `ci-check` 缓存保存、`cargo-tool-cache` 校验成对 `lock-file`/`version-constant` 并将 `Cargo.toml` rev 回退限定为 `cargo-deny`/`cargo-llvm-cov`、`run_test_rust` 参数早退、`write_ci_plan` 改用 `load_no_deps_locked`、`crates/xtask/tests/cli.rs` 补齐边界用例、`ci.md` 补齐 `nightly.yml` 的 `native-media` 说明），复验 `cargo quality` 与 `cargo ub-check` 全部通过
- [x] 最终独立评审（Final Independent Diff Reviewer，未参与实现的独立只读代理，宿主同款模型，推理强度未知）：审阅全部 16 个文件的最终完整差异，结论通过（无发现）
- [x] 跨仓溯源：`linux-apt-install`、`project-toolchain`、`rust-deps-cache`、`cargo-tool-cache` 与 L1/L2 拆分逻辑参考 `aoidos-historia` 现有实现取并集收口
- [x] 三平台 CI、Miri 与依赖审计全部通过后合入 `main`
