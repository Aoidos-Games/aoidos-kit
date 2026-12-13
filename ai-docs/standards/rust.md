# Rust 工程规范

版本、依赖和工具入口见[依赖管理](dependencies.md)与[Cargo 工具链](toolchain.md)，crate 职责见[分层与演进路线](../architecture/layering.md)。

## crate 与模块

- 仓库使用 Rust 2024。库 crate 使用具名入口（如 `src/platform.rs`、`src/foundation.rs`）并在 `[lib] path` 显式指定。
- 模块使用 `module.rs` 声明和同级 `module/` 子目录，优先保持私有可见性，公开类型仅服务实际跨仓消费者，避免无边界的通用 `utils`。
- 模块和函数用 `snake_case`，类型和 trait 用 `PascalCase`。

## 领域模型、错误与安全

- 使用强类型 newtype 与结构化错误枚举表达跨平台不变量（如 `PortablePath`、`ContainmentError`），公开错误文案不得包含特定上层产品术语（例如不出现 `"package"`、`"historia"`、`"echo"` 等业务词）。
- **公开错误边界不泄漏第三方类型**：跨 crate 公开错误枚举不得直接暴露第三方库错误类型。
- Workspace 根级统一配置 `unsafe_code = "forbid"`、`warnings = "deny"`、`clippy::expect_used = "deny"`、`clippy::unwrap_used = "deny"`，成员默认通过 `[lints] workspace = true` 继承。已有两个成员在清单中显式保留其余检查并设 `unsafe_code = "deny"`，仅允许以下可选原生模块局部放行：`aoidos-platform` 的 `crash`、`file_publication`，以及 `aoidos-media` 的 `ffi::ffmpeg`、`ffi::libass`。
- 优先纯内存可注入接口（如 `config_dir_for` / `data_dir_for`），使单测可脱离宿主环境并兼容 Miri。

## 生命周期与兼容清理

- 公开 API 破坏性变更须同步评估所有下游消费仓（`aoidos-historia`、`aoidos-echo` 等）并在提交消息标注 `!` 与迁移指南。
- 临时兼容在最窄入口标注 `COMPAT(task NNN; remove-task MMM): 适用范围和原因`。
