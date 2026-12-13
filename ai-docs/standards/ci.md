# 持续集成

CI 复用[Cargo 工具链](toolchain.md)。[project-toolchain](../../.github/actions/project-toolchain/action.yml) 通过 rustup 读取 `rust-toolchain.toml` 的版本、profile 和组件。[rust-deps-cache](../../.github/actions/rust-deps-cache/action.yml) 统一 Cargo 下载、第三方构建产物和 `cargo-deny` 工具的缓存键。

| 工作流 / 触发 | 当前检查 |
| --- | --- |
| [ci.yml](../../.github/workflows/ci.yml)（PR、主分支推送） | 跳过纯 Markdown 与根目录 `LICENSE`。Ubuntu 执行 `cargo format --check`、`cargo lint --check`、`cargo hooks check`、`cargo dependency-audit` 和独立的 `cargo ub-check`。PR 在三平台矩阵按变更范围测试并验证相关可选 feature。主分支运行同一个矩阵的全工作区路径。 |
| [nightly.yml](../../.github/workflows/nightly.yml)（调度、手动触发） | 每月 2 日与 16 日北京时间 01:33 调用同一 CI 工作流。三平台执行 `cargo quality`，Ubuntu 复用 Miri 与依赖审计。 |
| [dependabot.yml](../../.github/dependabot.yml)（每周） | 自动检查 Cargo 与 GitHub Actions 版本更新。 |

- 矩阵覆盖 `ubuntu-24.04`、`windows-2025` 和 `macos-26`，关闭 `fail-fast` 以观察各系统的结果。
- 各系统分别缓存下载和第三方编译产物。编译缓存按验证任务隔离，保存前清除工作区自身产物。缓存精确命中时跳过清理与上传；`cargo-deny` 可执行文件独立缓存，RustSec 审计仍照常运行。
- Workflow 使用 `contents: read`。推送、调度和手动运行在 `main` 允许写入共享缓存，PR 只恢复缓存。安全问题报告见 [SECURITY.md](../../SECURITY.md)。

## PR 检查范围

- CI 从当前合并提交的第一父提交比较到合并结果，并把重命名按删除和新增处理。按 `foundation`、`media`、`platform`、`xtask` 聚合触及的模块，再复用 `cargo test-plan --base HEAD^1` 计算 Cargo 反向依赖闭包，并确认结果包含全部直接改动的包。混合模块的包并集合并到同一个三平台矩阵，实际范围写入 CI 摘要。
- 根清单、crate 清单、锁文件、工作流等公共文件、无法识别的路径，以及无法可靠核对的 Git 基线或测试计划触发全工作区检查。例如，`aoidos-platform` 改动会验证 `aoidos-media`、`aoidos-xtask` 与 `xtask`，`aoidos-foundation` 改动只测试自身。
- 格式、分层与依赖审计继续检查工作区。Clippy 和常规测试可按包收缩，仅在波及 `xtask` 时检查 Git hook 构建。改动涉及库 crate 或定义诊断入口的 `xtask` 二进制时，运行现有 `cargo ub-check`。
- CI 和 `cargo quality` 共用 `xtask test-features`。按 Cargo 元数据对选中且声明非默认 feature 的包逐个执行 `--all-features`，保留依赖默认配置。唯一例外是需要 SDK 的 `aoidos-media`。

## 原生媒体验证

全工作区检查和影响 `aoidos-media` 的 PR 在 macOS arm64 运行 `native-media`。作业从 SDK v1.0.0 固定提交检出样片，按[锁定摘要](../../.github/scripts/media-macos-arm64.sha256)校验六个发布归档后合并前缀，按[运行时契约](../architecture/media.md)设置样片目录和链接路径。摘要不符、缺库或行为断言失败都会使作业失败。升级 SDK 时同步更新工作流中的版本、样片提交和摘要。

本地设置 `AOIDOS_SDK_DIR` 与 `AOIDOS_AV1_FIXTURE_DIR` 后可在 macOS 复验：

```sh
RUSTFLAGS="-C link-arg=-Wl,-rpath,$AOIDOS_SDK_DIR/lib" cargo test --locked -p aoidos-media --all-features -- --include-ignored
```
