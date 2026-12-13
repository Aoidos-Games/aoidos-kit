# 注释、契约与源码署名

第一方 Rust 的解释性注释、文档注释与示例说明统一使用中文。命令名、字段、API、类型和路径保留原有标识符。

## 文件与公开 API

- Rust 遵循 rustdoc 写法：crate 根与模块使用 `//!`，公开 API 使用 `///`，普通实现注释用 `//`。
- 公开 API 写明必要的 `# Errors` 与 `# Panics`；原生模块的例外边界见 [Rust 规范](rust.md)，每处不安全操作须写明安全前提。
- 路径规范、平台回退规则、坐标系手性与单位写在拥有该契约的模块或类型附近，下游消费者链接原处，避免逐层复述。

## 待办和兼容标记

计划中的工作用 `TODO(task NNN): 原因，完成条件`，编号须已登记在[任务索引](../task-index.md)。临时兼容用 `COMPAT(task NNN; remove-task MMM): 适用范围和原因`。

## 源码署名与迁移溯源

- 本仓库采用 [Apache License 2.0](../../LICENSE)，Cargo workspace 使用 SPDX 标识符 `Apache-2.0`。
- 从组织内自有 Apache-2.0 仓库（如 `aoidos-historia`）迁入第一方 crate 时，在对应任务文档记录原仓库路径与源 commit SHA，沿用本项目注释与提交规范。
- 严禁从 GPLv3 仓库（如 `aoidos-echo`）反向复制代码至本仓库。
