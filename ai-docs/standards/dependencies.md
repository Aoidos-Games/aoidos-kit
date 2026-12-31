# 依赖管理

## 版本基线

工具链、最低 Rust 版本与配置见[工具链](toolchain.md)。本仓的 `yuki-platform` 与 `yuki-xtask` 共用[根清单](../../Cargo.toml)中的完整 Git 提交和精确包版本，保持默认 feature。两者采用 Apache-2.0，最低 Rust 版本与本仓一致。更新时同步 [CI](ci.md) 中的共享 Action 和 [Cargo.lock](../../Cargo.lock)，并与直接消费同一上游的产品仓核对解析来源。

| 成员 | 直接依赖与约束 |
| --- | --- |
| `aoidos-platform` | 默认只依赖 `yuki-platform`。[平台契约](../architecture/platform.md)列出可选的 OS 能力及 feature 透传。 |
| `aoidos-foundation` | [精确锁定 glam](../../crates/aoidos-foundation/Cargo.toml)（MIT 或 Apache-2.0），与下游 Bevy 的 `bevy_math` 对齐。Dependabot 不自动提升其主、次版本。 |
| `aoidos-media` | 默认只依赖 `yuki-platform`。可选原生 feature 使用 SDK 动态库，不增加 Cargo 依赖。 |
| `xtask` | 工程入口复用 `yuki-xtask`，测试通过 `yuki-platform` 管理暂存目录。 |

## 依赖准入原则

- 优先用 Rust 标准库实现；新增第三方依赖必须登记实际消费者、许可证（须在 `deny.toml` 允许列表内）、MSRV、feature 集与验收用例。
- 所有依赖均通过 `deny.toml` 执行 RustSec 公告、宽松许可证、重复版本与未知来源检查。
- 禁止引入任何需要 C/C++ 系统库或原生 SDK 链接的重型依赖（原生二进制运行时由 `aoidos-sdk` 承接）。
- `aoidos-media` 的 SDK 组件必须来自同一版本 Release，并按[媒体运行时契约](../architecture/media.md)校验 `manifest.json` 摘要、组装前缀和 ABI 主版本。
