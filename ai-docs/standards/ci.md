# 持续集成

CI 复用公开上游 `Yuki-Nagori/yuki-kit/.github/actions/<name>@91ad94673447dcf4463fb9b5e417443d4750df52`（与[依赖锁定](layering.md)保持同一提交）：

- `project-toolchain`：恢复共享 Cargo 下载缓存，并按 `components` 安装 `rust-toolchain.toml` 锁定的最小 Rust 工具链及所需组件（`all` 安装清单声明的全部组件）。
- `rust-deps-cache`：按 `profile` 恢复或保存 `target/debug` 第三方依赖层，保存前自动清理 workspace 一方产物，支持 `save-downloads` 与并发安全。
- `cargo-tool-cache`：按工具名与版本/锁文件独立恢复或保存 `.toolchain/tools/<tool>` 下已完成安装的外部工具。

仓库内仅保留 `yuki-kit` 不提供的组织级动作：

- [linux-apt-install](../../.github/actions/linux-apt-install/action.yml)：带指数退避重试的 Ubuntu `apt-get` 下载与离线安装封装（供 `aoidos-historia` 等桌面下游使用）。

| 工作流 / 触发 | 当前检查 |
| --- | --- |
| [ci.yml](../../.github/workflows/ci.yml)（PR、主分支推送） | 跳过纯 Markdown 与根目录 `LICENSE`。`scope` 以 `fetch-depth: 2` 检出，不等待依赖缓存，直接执行 `cargo test-plan --ci --base "${BASE_SHA}"`（主分支推送 `--force-full`）。PR 阶段在 `ubuntu-24.04` 上运行 `check`（格式、分层与路径依赖边界、按需 hooks、Linux 依赖审计）、按包并行 `clippy`、`test-l1` → `test-l2`（`cargo test-rust`）及 `miri`（`--isolated --quick` 缓存 nightly）；`native-media` 仅在影响 `aoidos-media` 时于 `macos-26` 运行。 |
| [weekly.yml](../../.github/workflows/weekly.yml)（调度、手动触发） | 每月 2 日与 16 日北京时间 01:33 调用同一 CI 工作流并启用 `full-quality: true`，扩展至 `ubuntu-24.04`、`windows-2025`、`macos-26` 三平台全量矩阵，Miri 运行完整模式，macOS arm64 运行 `native-media`。 |
| [dependabot.yml](../../.github/dependabot.yml)（每周） | 自动检查 Cargo 与 GitHub Actions 版本更新。 |

- Workflow 使用 `contents: read`。仅在 `refs/heads/main` 允许写入共享缓存，PR 只恢复缓存。
- `check` 作业在下载缓存未命中时执行 `cargo fetch --locked --target "${host}"`，并通过 `cargo provision --quality` 准备 `cargo-deny`。
- `miri` 作业通过 `cargo provision --miri --cache-info` + `actions/cache/restore` & `save` 复用隔离 nightly 工具链。

## 原生媒体验证

全工作区检查和影响 `aoidos-media` 的 PR 在 macOS arm64 运行 `native-media`。作业从 SDK v1.0.0 固定提交检出样片，按[锁定摘要](../../.github/scripts/media-macos-arm64.sha256)校验六个发布归档后合并前缀，按[运行时契约](../architecture/media.md)设置样片目录和链接路径。

```sh
RUSTFLAGS="-C link-arg=-Wl,-rpath,$AOIDOS_SDK_DIR/lib" cargo test --locked -p aoidos-media --all-features -- --include-ignored
```
