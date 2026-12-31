# 持续集成

[工作流](../../.github/workflows/ci.yml)复用 `Yuki-Nagori/yuki-kit/.github/actions`。共享 Action 使用与[工作区依赖](../../Cargo.toml)相同的完整提交。[工作流测试](../../crates/xtask/tests/workflows.rs)核对版本与缓存步骤的交接。

| Action | 职责 |
| --- | --- |
| `project-toolchain`、`rust-deps-cache` | 安装锁定的工具链和指定组件，按作业恢复下载与第三方编译产物。保存前剔除工作区产物。 |
| `rust-sccache` | 两层测试共用一组步骤。恢复依赖后按平台、工具链和包选择 `workspace` 池中的 debug 快照，局部对象容量上限为 128 MiB。测试成功后用恢复阶段的键和命中状态汇报统计、停止服务并按上游策略保存。 |
| `cargo-tool-cache`、`path-cache` | 分别管理工具版本与任意目录。Miri 使用隔离 nightly 缓存键，媒体 SDK 使用摘要清单的哈希。仅在准备或原生回归成功后允许保存。 |
| `linux-apt-install` | [本仓同名入口](../../.github/actions/linux-apt-install/action.yml)保留下游使用的 `packages` 参数。输入为空白分隔的包名，可带 `:arch` 和 `=version`。上游在下载前拒绝空列表、`name/release` 和命令选项，负责下载重试与离线安装。 |

| 工作流 / 触发 | 当前检查 |
| --- | --- |
| [ci.yml](../../.github/workflows/ci.yml)（PR、主分支推送） | 跳过纯 Markdown 与根目录 `LICENSE`。`scope` 以 `fetch-depth: 2` 检出，执行 `cargo test-plan --ci --base "${BASE_SHA}"`（主分支推送 `--force-full`）。PR 阶段在 `ubuntu-24.04` 上运行 `check`（格式、分层与路径依赖边界、按需 hooks、Linux 依赖审计）、按包并行 `clippy`、`test-l1` → `test-l2`（`cargo test-rust`）及 `miri`（`--isolated --quick` 缓存 nightly）；`native-media` 仅在影响 `aoidos-media` 时于 `macos-26` 运行。 |
| [weekly.yml](../../.github/workflows/weekly.yml)（调度、手动触发） | 每月 2 日与 16 日北京时间 01:33 调用同一 CI 工作流并启用 `full-quality: true`，扩展至 `ubuntu-24.04`、`windows-2025`、`macos-26` 三平台全量矩阵，Miri 运行完整模式，macOS arm64 运行 `native-media`。 |
| [dependabot.yml](../../.github/dependabot.yml)（每周） | 检查 Cargo 与 GitHub Actions 更新。将同一上游的 yuki-kit Action 归组，更新时仍需同步 Cargo 的固定提交。 |

- Workflow 使用 `contents: read`。仅在 `refs/heads/main` 允许写入共享缓存，PR 只恢复缓存。
- `check` 作业在下载缓存未命中时执行 `cargo fetch --locked --target "${host}"`，并通过 `cargo provision --quality` 准备 `cargo-deny`。

## 原生媒体验证

全工作区检查和影响 `aoidos-media` 的 PR 在 macOS arm64 运行 `native-media`。单独修改 SDK 摘要清单也触发全量验证。作业从 SDK v1.0.0 固定提交检出样片，按[锁定摘要](../../.github/scripts/media-macos-arm64.sha256)校验六个发布归档后合并前缀，按[运行时契约](../architecture/media.md)设置样片目录和链接路径。

```sh
RUSTFLAGS="-C link-arg=-Wl,-rpath,$AOIDOS_SDK_DIR/lib" cargo test --locked -p aoidos-media --all-features -- --include-ignored
```
