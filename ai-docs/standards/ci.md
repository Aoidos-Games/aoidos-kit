# 持续集成

CI 复用[Cargo 工具链](toolchain.md)，公共步骤封装在 [project-toolchain](../../.github/actions/project-toolchain/action.yml) 与 [rust-deps-cache](../../.github/actions/rust-deps-cache/action.yml)。

| 工作流 / 触发 | 当前检查 |
| --- | --- |
| [ci.yml](../../.github/workflows/ci.yml)（PR、主分支推送） | 顶层 `paths-ignore` 跳过纯 Markdown 与根目录 `LICENSE`。并行运行 `format-and-lint`（`cargo format --check`、`cargo lint --check`、`cargo hooks check`、`cargo dependency-audit`）、三平台 `test` 矩阵（`ubuntu-24.04`、`windows-2025`、`macos-26` 执行 `cargo test --workspace`）与 `miri`（`cargo ub-check`）。 |
| [nightly.yml](../../.github/workflows/nightly.yml)（每两周与手动触发） | 每月 1 日与 15 日北京时间 01:33 调度三平台 `cargo quality` 矩阵与 Ubuntu `miri` + `dependency-audit`。 |
| [dependabot.yml](../../.github/dependabot.yml)（每周） | 自动检查 Cargo 与 GitHub Actions 版本更新。 |

- 三平台矩阵关闭 `fail-fast`，确保 Windows（盘符/反斜杠/设备名）、macOS 与 Linux（符号链接/权限/XDG）边界差异在单次运行中全部暴露。
- Workflow 默认 `contents: read` 只读权限；PR 仅恢复共享缓存，仅 `main` 受信运行写入缓存。安全问题报告见 [SECURITY.md](../../SECURITY.md)。
