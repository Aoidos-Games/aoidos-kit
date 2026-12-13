# 工程调度库 `aoidos-xtask`

`aoidos-xtask` 是面向组织内全部 Rust 仓库的可复用工程工具库（L2，依赖 `aoidos-platform`、`serde_json` 和可选的 `sha2`）。各仓库的 `crates/xtask` 只需编写极薄的策略配置与 CLI 入口，即可共享同一套经过测试与 Miri 检验的基础设施。

## 模块契约

| 模块 | 公开能力 | 适用场景 |
| --- | --- | --- |
| `paths` | `Project`（自动发现工作区根与 `.toolchain/` 缓存，可选严格要求本地工具链环境变量，提供 `active_rust_toolchain`）、`normalize_path` | 统一子进程工作目录、工具链查询与缓存隔离 |
| `command` | `Failure`、`run`、`output`、`timed`（复用 `aoidos-platform` 超时整树清理） | 透传退出码、捕获诊断与超时防挂死 |
| `metadata` | `WorkspaceMetadata`（`load_no_deps` / `load_no_deps_locked` / `load_no_deps_with`）、`WorkspacePackage`（含 `targets`）、`DeclaredDependency`、`parse_workspace_metadata` | 统一 `cargo metadata` 解析与 target 反查 |
| `layering` | `LayerSpec`、`LayeringPolicy`（含 `engine_adapters` 白名单）、`check`、`check_locked`、`validate_metadata` | 数据驱动的 workspace 分层、默认零依赖红线与禁止外部依赖前缀校验 |
| `tools` | `NIGHTLY`、`CARGO_DENY`、`LLVM_COV`、`CargoTool`、`InstallLock`、`Staging`（含 `publish`）；可选 `download` feature 提供 `sha256_bytes`、`sha256_file`、`verify_sha256`、`download_and_verify` | 跨进程互斥锁、原子暂存安装锁定外部工具与受控 SHA-256 下载 |
| `diagnostics` | `MiriSpec`、`miri`、`miri_locked`、`sanitize`（AddressSanitizer）、`dependency_audit`、`dependency_audit_locked`、`ensure_rustup_components`、`coverage`、`format_coverage_summary` | Miri、ASan、`cargo-deny` 审计、组件预检安装与 85% 行覆盖率基线报告 |
| `test_scope` | `ChangePlan`、`plan_for_paths`、`collect_changed_paths`、`print_plan`、`verify_changed` | 变更路径分类与 Cargo 反向依赖闭包增量验证 |
| `hooks` | `install`、`check_build`（支持 `locked` 模式） | 编译并原子安装 `.githooks/hooks.rs` 本机 Rust Git hooks |

增量规划通过 Cargo target 路径识别包目录外的源码。修改 `.githooks/hooks.rs` 会选中所属的 `xtask` 测试并复核 hook 构建。路径折叠保留无法抵消的相对父目录。

安装与下载复用 [`FileLock`](platform.md)。安装成功后先检查暂存目录中的目标文件，再替换工具缓存。下载按目标路径互斥，取得锁后重新校验现有文件。不同目标可并行下载，等待锁占用下载的超时预算。目标目录保留 `.aoidos-download-locks/` 供进程共享。
