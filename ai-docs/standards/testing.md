# 测试规范

## 目录与隔离

- 单元测试优先放在独立的 `module/tests.rs` 或 `tests.rs`；小型单文件自包含模块可使用内联 `#[cfg(test)]`。
- 涉及临时目录的测试必须使用 RAII `Drop` 守卫与唯一计数命名（复用 `yuki_platform::staging::Staging`，见[文件系统测试](../../crates/aoidos-platform/src/fs.rs)），避免 panic 残留脏目录。
- **Miri 隔离门控**：本仓库所有纯 Rust crate 均应兼容 Miri。凡触发宿主 syscall（如 `Path::canonicalize`、符号链接创建、真实临时目录读写）的测试必须标注 `#[cfg(all(test, not(miri)))]` 或 `#[cfg(not(miri))]`，并同步门控仅由其使用的 `use` 导入。

## 断言质量与行为覆盖

- 同时覆盖正常、边界、拒绝与跨平台路径分支（含 Windows 反斜杠、盘符冒号、非 UTF-8、符号链接逃逸、`CRLF`/`CR`/`LF` 与缺失/相对环境变量）。
- **禁止弱断言与 Assertion Roulette**：拒绝仅用裸 `.is_err()` 验证错误分支或无上下文复合 `assert!`，优先精确比对错误变体或错误片段。
- `cargo coverage` 以 **85% 行覆盖率**为参考，需要按[媒体运行时契约](../architecture/media.md)准备 SDK 链接与运行时路径。它统计全 feature 下 LLVM 报告中的库、二进制入口及所属包中的模块，含目录外的 Git hook 和内联单测。包外目标只计入口文件。排除独立测试与构建脚本，兼作测试入口的生产目标仍计入一次。无可执行行时不计算百分比。缺失行数、覆盖行数超过总行数或计数溢出时命令失败，已有摘要仍代表上一次成功的测量。覆盖率默认跳过标有 `#[ignore]` 的原生样片测试，需另行执行[原生媒体验证](ci.md#原生媒体验证)。
