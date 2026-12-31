# 任务索引

按编号实施，开始任务前完成其依赖。新增任务按[模板](task/_template.md)登记。

## 状态约定

沿用组织统一任务状态词汇：

| 状态 | 含义 |
| --- | --- |
| `draft` | 缺少范围或验收条件，不能开始 |
| `planned` | 已编排，但依赖或其他明确的开始条件尚未满足 |
| `ready` | 可开始，尚无实现 |
| `in-progress` | 正在实施 |
| `implemented` | 仓库内验证已完成，外部验收待补 |
| `blocked` | 有具体阻塞和解除条件 |
| `done` | 验收完成且有证据 |
| `deferred` | 暂不排入 |
| `cancelled` | 已取消，保留编号与原因 |

## 任务队列

| 编号 | 任务 | 状态 | 依赖 | 交付 |
| --- | --- | --- | --- | --- |
| 001 | [Workspace 搭建与 L1 基础 crate 迁入](task/001-workspace-and-l1-migration.md) | `done` | 无 | 纯 Rust Cargo Workspace、`aoidos-platform` 与 `aoidos-foundation` 迁入、`AGENTS.md` 与 `ai-docs/`（随 PR #1 合入） |
| 002 | [`xtask` 质量入口、Git hooks 与三平台 CI 接入](task/002-ci-and-xtask-tooling.md) | `done` | 001 | `xtask`、`.githooks/hooks.rs` 与三平台 GitHub Actions（PR #1 全部 5 项检查通过并合入） |
| 003 | [下游消费仓接入与单一权威源收口](task/003-consumer-integration.md) | `in-progress` | 002、004 | `aoidos-historia` 已完成接入与副本清理（PR #57）；待 `aoidos-echo` 落地后接入 |
| 004 | [`aoidos-platform` 扩充与可复用 `aoidos-xtask` 抽离](task/004-reusable-xtask-and-platform-primitives.md) | `done` | 001、002 | `aoidos-platform` 新增 `cache_dir` / 原子写入 / 超时进程树清理与可选 OS FFI feature；抽离跨仓库可复用 `aoidos-xtask` 库并将 `crates/xtask` 收薄（随 PR #3/#5 合入） |
| 005 | [`aoidos-media` 纯 C FFI 隔离与安全媒体封装](task/005-aoidos-media-ffi-boundary.md) | `done` | 004 | 新增 L2 `aoidos-media`（安全领域类型、`sdk-lock.toml` 解析、16kHz Mono PCM 重采样、`AssRenderer`、`MediaDecoder` 与可选 `native-ffmpeg`/`native-libass` 极薄 `extern "C"` 隔离层，零 `cxx`），通过 `cargo quality` |
| 006 | [平台并发与媒体缓冲复用](task/006-platform-concurrency-and-media-buffers.md) | `done` | 004、005 | 安装与下载共用系统文件锁，统一进程超时边界，PCM 支持所有权转移 |
| 007 | [`aoidos-media` 对接 SDK v1.0.0 组件发布](task/007-aoidos-media-sdk-v1-upgrade.md) | `done` | 005 | 组件化 `sdk-lock.toml`、运行时前缀与归档名校验，补齐时间线、独立片尾与 `libass` 原生回归，同步媒体架构文档与 Windows DLL 映射 |
| 008 | [锁文件校验与工作区验证](task/008-workspace-health.md) | `done` | 006、007 | SDK 锁文件拒绝歧义输入，验证目标由 Cargo 派生，新增原生媒体 CI、崩溃日志和原子替换回归 |
| 009 | [工程命令行为与工作区覆盖率](task/009-xtask-behavior-coverage.md) | `done` | 008 | 验证工具调度、失败恢复、Git hook 与变更范围，默认工作区行覆盖率超过 85% |
| 010 | [下载校验与工程命令回归](task/010-download-and-cli-regressions.md) | `done` | 009 | 离线验证摘要失败保护、缓存复用和 Cargo 参数语义 |
| 011 | [统一委派职责与独立评审条件](task/011-review-routing.md) | `done` | 无 | 区分验证与评审，明确子代理权限和豁免依据 |
| 012 | [补齐进程树与暂存回归及 `aoidos-xtask` 锁定检查接口](task/012-xtask-locked-apis-and-tests.md) | `done` | 010、011 | 迁入孙进程树超时持锁释放测试、补齐 `Staging` 并发隔离与 `publish`、纯 Rust 跨平台诊断测试替身，并为 `layering` / `diagnostics` / `paths` 补齐 `engine_adapters`、`*_locked` 与工具链辅助接口 |
| 013 | [分层测试规划（L1/L2）与组织级可复用 GitHub Actions](task/013-layered-ci-and-reusable-actions.md) | `done` | 004、012 | `aoidos-xtask` 拆分 L1/L2 变更规划与 `--locked` 按包执行接口，统一组织级 `.github/actions/*`，并在 `aoidos-kit` 落地 L1 → L2 并行 CI 与脚本清理 |
| 014 | [迁移基础能力至 `yuki-kit` 并优化 CI 与剩余 crate](task/014-yuki-kit-migration-and-optimization.md) | `implemented` | 013 | `xtask` 迁移至 `yuki-xtask`、删除 `aoidos-xtask`、`aoidos-platform`/`aoidos-media` 复用 `yuki-platform`、优化 CI 与剩余 crate 性能 |
| 015 | [同步 yuki-kit、统一可移植验证与优化路径和音频处理](task/015-yuki-sync-and-portable-validation.md) | `implemented` | 014 | 统一 Git 提交与缓存入口，校验增量测试边界，优化可移植路径、换行和 PCM |
| 016 | [按受影响包执行 Miri](task/016-miri-package-selection.md) | `implemented` | 015 | 复用两层测试包并集，分别选取库和所属二进制，保留全量入口 |
