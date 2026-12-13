# 持续集成

CI 复用[Cargo 工具链](toolchain.md)与组织级可复用 GitHub Actions（支持下游仓库通过 `Aoidos-Games/aoidos-kit/.github/actions/<name>@<commit-sha>` 锁定引用）：

- [project-toolchain](../../.github/actions/project-toolchain/action.yml)：恢复共享 Cargo 下载缓存，并按 `components` 安装 `rust-toolchain.toml` 锁定的最小 Rust 工具链及所需组件（`all` 安装清单声明的全部组件）。
- [rust-deps-cache](../../.github/actions/rust-deps-cache/action.yml)：按 `profile` 恢复或保存 `target/debug` 第三方依赖层，保存前自动清理 workspace 一方产物，支持 `save-downloads` 与并发安全。
- [cargo-tool-cache](../../.github/actions/cargo-tool-cache/action.yml)：按工具名与版本/锁文件独立恢复或保存 `.toolchain/tools/<tool>` 下已完成安装的外部工具（兼容 `.complete` 标记与 `bin/<tool>` 检测）。
- [linux-apt-install](../../.github/actions/linux-apt-install/action.yml)：带指数退避重试的 Ubuntu `apt-get` 下载与离线安装封装。

| 工作流 / 触发 | 当前检查 |
| --- | --- |
| [ci.yml](../../.github/workflows/ci.yml)（PR、主分支推送） | 跳过纯 Markdown 与根目录 `LICENSE`。`scope` 作业通过 `xtask test-plan --ci` 计算 L1/L2 范围；Ubuntu 执行 `format-and-lint`（`cargo format --check`、`cargo lint layering --check`、受影响时的 `cargo hooks check` 与 `cargo dependency-audit`）、按 crate 并行的 `clippy` 和 `miri`；三平台按 `test-l1` → `test-l2` 的 `matrix.package` 并行执行 `xtask test-rust`。主分支推送使用 `--force-full` 运行全工作区并由单实例刷新共享缓存。 |
| [nightly.yml](../../.github/workflows/nightly.yml)（调度、手动触发） | 每月 2 日与 16 日北京时间 01:33 调用同一 CI 工作流。三平台执行 `full-quality`（`cargo quality`），Ubuntu 复用 Miri 与依赖审计，macOS arm64 复用 `native-media`。 |
| [dependabot.yml](../../.github/dependabot.yml)（每周） | 自动检查 Cargo 与 GitHub Actions 版本更新。 |

- 矩阵覆盖 `ubuntu-24.04`、`windows-2025` 和 `macos-26`，关闭 `fail-fast` 以观察各系统与各 crate 的独立结果，并对 `packages_l1` / `packages_l2` 配置空矩阵守卫（`!= '[]'`）。
- 各系统分别缓存下载和第三方编译产物。编译缓存按验证任务隔离，保存前清除工作区自身产物，并由单实例（`matrix.package == 'xtask'`）上传避免并发重复写入；缓存精确命中时跳过清理与上传；`cargo-deny` 可执行文件由 `cargo-tool-cache` 独立缓存，RustSec 审计照常运行。
- Workflow 使用 `contents: read`。推送、调度和手动运行在 `main` 允许写入共享缓存，PR 只恢复缓存。安全问题报告见 [SECURITY.md](../../SECURITY.md)。

## PR 检查范围

- `scope` 作业以 `fetch-depth: 0` 检出，使用 `git diff --no-renames --name-only origin/<base>...HEAD` 收集变更路径并送入 `cargo run --quiet --locked -p xtask -- test-plan --ci`，输出 `packages_l1`（直接受影响包）、`packages_l2`（反向依赖闭包下游包，不含 L1）、`packages`（合并视图）、`full_scope`、`docs_only`、`hooks` 与 `miri`，并将摘要写入 `$GITHUB_STEP_SUMMARY`。
- 根清单、锁文件、工作流、工具链配置等公共文件，以及无法归属的路径或空差异保守回退全工作区（`packages_l1=[]`、`packages_l2` 包含全部成员）。例如，`aoidos-platform` 改动会先在 `test-l1` 测试 `aoidos-platform`，通过后在 `test-l2` 并行测试 `aoidos-media`、`aoidos-xtask` 与 `xtask`；`aoidos-foundation` 改动仅在 `test-l1` 测试自身，跳过 `test-l2`。
- 格式、分层与依赖审计继续检查工作区。Clippy 与常规测试按受影响包并行执行，仅在 `full_scope` 或 `hooks` 为真时检查 Git hook 构建。
- CI 和 `cargo quality` 共用基于 Cargo 元数据的可选 feature 筛选策略（经由 `aoidos-xtask` 的 `run_clippy_locked` / `run_rust_tests_locked` 与 `xtask test-features`）。按包逐个执行 `--all-features`，保留依赖默认配置；需要原生 SDK 的 `aoidos-media` 由 `native-media` 作业单独验证。

## 原生媒体验证

全工作区检查和影响 `aoidos-media` 的 PR 在 macOS arm64 运行 `native-media`。作业从 SDK v1.0.0 固定提交检出样片，按[锁定摘要](../../.github/scripts/media-macos-arm64.sha256)校验六个发布归档后合并前缀，按[运行时契约](../architecture/media.md)设置样片目录和链接路径。摘要不符、缺库或行为断言失败都会使作业失败。升级 SDK 时同步更新工作流中的版本、样片提交和摘要。

本地设置 `AOIDOS_SDK_DIR` 与 `AOIDOS_AV1_FIXTURE_DIR` 后可在 macOS 复验：

```sh
RUSTFLAGS="-C link-arg=-Wl,-rpath,$AOIDOS_SDK_DIR/lib" cargo test --locked -p aoidos-media --all-features -- --include-ignored
```
