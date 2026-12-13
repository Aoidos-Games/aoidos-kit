# 004 — `aoidos-platform` 扩充与可复用 `aoidos-xtask` 抽离

- 状态：`done`
- 依赖：[001](001-workspace-and-l1-migration.md)、[002](002-ci-and-xtask-tooling.md)

## 目标与范围

1. 完善 `aoidos-platform`：在保持默认构建零外部依赖与零 `unsafe` 的前提下，补齐 `cache_dir` / `cache_dir_for`、`PortablePath::{file_name, parent, has_windows_device_name}`、`remove_file_if_exists` / `remove_dir_all_if_exists` / `write_atomic_replace`、`run_with_timeout`，并以可选 feature 接入 `file-publication`、`crash-reporting`、`sdk-discovery`。
2. 抽离可复用工程调度库 `crates/aoidos-xtask`（L2）：将数据驱动的分层检查（`LayeringPolicy`）、`cargo metadata` 解析、`InstallLock` / `Staging`、Miri、85% 行覆盖率、`cargo-deny` 审计、增量测试范围规划与本机 Git hooks 封装为公共 Rust 库，供 `aoidos-historia`、`aoidos-echo` 与本仓库薄 `crates/xtask` 共享。
3. 提交锁定 `Cargo.lock`，并在 `cargo quality` 与 CI 三平台矩阵增加 `aoidos-platform --all-features` 测试。

## 验收与验证

- [x] 本机 `cargo quality` 通过（格式、分层检查、`clippy --workspace --all-features --all-targets -- -D warnings`、默认工作区单测 30 项、`aoidos-platform --all-features` 单测 23 项、`kit-git-hook` 编译）。
- [ ] PR CI 全部 5 项检查（`format-and-lint`、`miri`、三平台 `test` 含 `--all-features`）通过。

| 环境或命令 | 预期 | 实际结果 |
| --- | --- | --- |
| `cargo quality`（Linux x86_64，Rust `1.100.0`） | 退出码 0 | 通过（`aoidos-foundation` 1、`aoidos-platform` 19 + `--all-features` 23、`aoidos-xtask` 10） |
| PR CI 5 项检查 | 全部通过 | 已随 PR #3/#5 合入，未在本页留存逐项回执 |

## 结果与剩余项

本地 `cargo quality` 与全 feature 单测已全部通过，[任务索引](../task-index.md)记录 PR #3/#5 已合入。
