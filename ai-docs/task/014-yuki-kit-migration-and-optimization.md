# 任务 014：迁移基础能力至 `yuki-kit` 并优化 CI 与剩余 crate

- 状态：`implemented`
- 依赖：013
- 范围：`aoidos-kit`（不影响已锁定 `rev = 3f533369...` 的 `aoidos-historia`）

## 目标

1. 将工作区基础工程与平台职能切换到 `yuki-kit`（`rev = 91ad94673447dcf4463fb9b5e417443d4750df52`），移除仓库内重复的 `aoidos-xtask` 和 `aoidos-platform` 已迁移模块。
2. 复用 `yuki-kit` 在测试、检查与 CI 上的性能优化（`fetch-depth: 2`、`--isolated --quick` Miri、PR 单宿主 / 定期全量三宿主、`cargo provision` 工具缓存、`--locked` alias）。
3. 优化仓库剩余 crate（`aoidos-media`、`aoidos-platform` 保留模块、`aoidos-foundation`）的分配与热路径。

## 受影响契约

- `aoidos-platform` 公共 API 保持向后兼容，重复的 `host`、`process`、`file_publication`、`crash`、`sdk`、`file_identity`、`set_unix_mode`、`create_dir_with_unix_mode`、`is_dos_device_name`、`is_windows_device_name` 改为直接从 `yuki-platform` 重导出。
- `aoidos-media` 直接依赖 `yuki-platform`，`HwAccelPolicy` 改用零堆分配的 `&'static [HwAccelBackend]`，`AudioPcmChunk::convert_asr_pcm` 融合声道混音与线性插值重采样为单次分配单次遍历。
- `crates/xtask` 迁移至 `yuki-xtask`，支持 `provision`、`ub-check [--quick] [--isolated]`、`test-plan --ci [--base <ref> | --force-full]`、`test-rust`。
- `ci.yml` 复用 `Yuki-Nagori/yuki-kit/.github/actions/{project-toolchain,rust-deps-cache,cargo-tool-cache}@91ad94673447dcf4463fb9b5e417443d4750df52` 并移除本仓重复副本（仅保留 `linux-apt-install` 供桌面下游使用）。
- `deny.toml` 允许 `https://github.com/Yuki-Nagori/yuki-kit` 作为 git 源。

## 成功与失败路径

- 成功：工作区格式、分层检查、Clippy、默认与各 feature 测试通过。
- 失败边界：无网络环境下使用本地 Cargo git 缓存（`--offline`）校验；`cargo-deny` 在线 advisory DB 需 CI 环境验证。

## 验证记录

已在本机（`rustc 1.100.1`，离线复用本地 Cargo Git 缓存 `91ad94673447dcf4463fb9b5e417443d4750df52`）通过：
- `cargo fmt --all -- --check`：通过
- `cargo check --offline --workspace --all-targets`：通过（零警告，全部成员继承 `version.workspace` 与 `rust-version.workspace`）
- `cargo clippy --offline --workspace --all-targets -- -D warnings`：通过
- `cargo run --offline --locked -p xtask -- lint layering --check`：通过（含工作区外路径依赖检查）
- `cargo test --offline --workspace`：`aoidos-foundation` 5/5、`aoidos-media` 29/29、`aoidos-platform` 19/19、`xtask` CLI 9/9（`OnceLock` 缓存元数据后耗时由 3.17s 降至 1.51s）通过
- `cargo test --offline -p aoidos-platform --all-features`：19/19 通过

待 CI 联网验证：`cargo-deny` 在线 RustSec 漏洞库、新工作流（`scope`/`check`/`clippy`/`test-l1`/`test-l2`/`miri`/`native-media`）远端运行。
