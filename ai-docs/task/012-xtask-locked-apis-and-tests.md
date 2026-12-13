# 012 — 补齐进程树与暂存回归及 `aoidos-xtask` 锁定检查接口

- 状态：`done`
- 依赖：010、011

## 目标与范围

为下游消费仓（如 `aoidos-historia`）彻底收薄 `crates/xtask` 补齐跨平台回归与 `aoidos-xtask` 公共接口增强：

1. 将孙进程树超时持锁释放测试迁入 `aoidos-platform`，覆盖父→子→孙进程持文件锁并在超时整树清理后释放锁的跨平台行为。
2. 在 `aoidos-xtask` 补齐 `Staging::create` 并发隔离、保留旧安装与失败自动清理回归测试，并新增 `Staging::publish` 原子发布辅助方法。
3. 增强 `aoidos-xtask::layering`：
   - `LayeringPolicy` 新增 `engine_adapters: &'static [&'static str]` 白名单，使高于 `max_engine_free_rank` 的非适配器 crate（如 L5 `xtask`）同样禁止直接依赖受限引擎前缀。
   - 新增 `check_locked(project, policy)`，在不破坏现有 `check(project, policy)` 签名的前提下支持 `--locked` 元数据检查。
4. 增强 `aoidos-xtask::diagnostics` 与 `aoidos-xtask::paths`：
   - 新增 `dependency_audit_locked(project, config_path)` 与 `miri_locked(project, spec)`，保持现有 `dependency_audit` / `miri` 向后兼容。
   - 公开 `Project::active_rust_toolchain` 与 `diagnostics::ensure_rustup_components`（支持仓库级互斥锁、已安装组件本地快路径与 900s 超时）。
5. 将 `crates/aoidos-xtask/tests/diagnostics.rs` 及其 Unix shell 替身 `tests/fixtures/diagnostic-cargo.sh` 改写为跨平台纯 Rust `harness = false` 自调用替身，使诊断调度测试在 Windows / macOS / Linux 三平台均可执行。

## 设计与实施

- 契约同步：[工程调度库契约](../architecture/xtask.md)。
- 跨仓迁入溯源：
  - 进程树超时持锁释放测试参考 `aoidos-historia` 的 `crates/xtask/src/command/tests.rs`（源 commit `c65606e5c75231b930d9fe5dc13cfa2a02a473a7ed377eebef9a0264b1eee280`），去业务化后迁入 `crates/aoidos-platform/src/process/tests.rs`。
  - 暂存并发隔离与失败清理测试参考 `aoidos-historia` 的 `crates/xtask/src/tools/tests.rs`（同源 commit），补充至 `crates/aoidos-xtask/tests/behavior.rs`。
  - `Project::active_rust_toolchain` 与 `ensure_rustup_components` 的已安装快路径参考 `aoidos-historia` 的 `crates/xtask/src/paths.rs` 与 `crates/xtask/src/diagnostics.rs`。
- 公开 API 变更与兼容：
  - `LayeringPolicy` 新增 `pub engine_adapters: &'static [&'static str]`（结构体字面量破坏性变更，下游只需补充 `engine_adapters: &["<adapter>"]` 或 `&[]`）。
  - `layering::check`、`diagnostics::dependency_audit`、`diagnostics::miri` 签名与默认行为保持不变，新增 `*_locked`、`Staging::publish`、`Project::active_rust_toolchain` 与 `diagnostics::ensure_rustup_components` 入口。

## 验收与验证

- [x] `aoidos-platform` 的孙进程树超时持锁释放测试通过且不进入 Miri。
- [x] `aoidos-xtask` 的 `Staging::create` / `Staging::publish` 并发隔离与失败清理测试通过。
- [x] `layering` 在 `rank > max_engine_free_rank` 时仅放行 `engine_adapters` 中的包，拒绝未登记包；`check_locked` 在 `--no-deps` 与 `--all-features` 解析阶段均传递 `--locked`。
- [x] `diagnostics::dependency_audit_locked` 与 `diagnostics::miri_locked` 向外部工具传递 `--locked`，`ensure_rustup_components` 在组件已安装时跳过网络同步，且诊断集成测试以纯 Rust 跨平台运行（移除 `.sh` 替身）。
- [x] `cargo quality`、`cargo ub-check`、`cargo dependency-audit` 与 `cargo coverage` 通过。
- [x] 完成分领域检查与最终独立评审并同步三平台 CI 合并结果。

| 环境或命令 | 预期 | 实际结果 |
| --- | --- | --- |
| `cargo quality` | 格式、分层、Clippy、全量与全 feature 测试及 hook 检查通过 | 通过（`aoidos-platform` 31 项、`aoidos-xtask` 32+9+9+1 项等全部通过） |
| `cargo ub-check` | Miri 全部通过 | 通过（76 项 Miri 单测通过，组件快路径免网络同步） |
| `cargo dependency-audit` | `cargo-deny` 审计通过 | 通过（`advisories ok, bans ok, licenses ok, sources ok`） |
| `cargo coverage` | 保持 >= 85% 行覆盖率基线 | 通过（3148/3380，93.1%，`aoidos-xtask` 96.1%） |

## 结果与剩余项

- **分领域检查**（2 个只读 `research` 子代理，宿主同款模型，推理强度未知）：
  - **公开 API、契约与分层依赖**：提出 2 项低风险边界项（`Staging::publish` 补充 Windows 目录符号链接清理与同文件系统前置说明；记录 `ensure_rustup_components` 组件前缀匹配边界）。已修复 `remove_entry_if_exists` 的 Windows 目录符号链接分支并补齐 rustdoc。
  - **跨平台测试、Miri 兼容与文档溯源**：提出 1 项中等问题（`tests/diagnostics.rs` 自定义 `harness = false` 参数解析需识别带值参数与 `--skip`/`--ignored`）及 1 项低等问题（Task 012 范围补齐全部新增公开 API 与纯 Rust 测试改写）。已全部修复并复验 `cargo quality` 及 `--test-threads 1 --skip missing_binary --list`。
- **最终独立评审**（未参与实现与前序检查的独立只读 `research` 子代理，宿主同款模型，推理强度未知）：检查完整 diff（14 文件），无阻塞问题与新增缺陷。
- **未验证限制**：本地在 macOS（aarch64）完成全部测试、Miri、审计与覆盖率验证，Windows 与 Linux 运行结果以三平台 CI 实测为准。
