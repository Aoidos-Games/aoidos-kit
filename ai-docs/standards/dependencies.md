# 依赖管理

## 版本基线

日常工具链遵循 Aoidos-Games 统一设计：`rust-toolchain.toml` 固定 Rust `1.100.1`、`rustfmt` 与 `clippy`；workspace 使用 Rust 2024 与 `resolver = "3"`。

| Crate | 直接依赖 | 约束与用途 |
| --- | --- | --- |
| `aoidos-platform` | 默认无 | 禁止非可选依赖。可选 OS 绑定与工具发现使用 `rustix`、`libc`、`windows-sys` 和 `cc`，见[平台契约](../architecture/platform.md)。 |
| `aoidos-foundation` | [`glam` 精确版本](../../crates/aoidos-foundation/Cargo.toml) | MIT 或 Apache-2.0，与 `aoidos-historia` 锁定的 Bevy `0.20.1`（`bevy_math`）解析的 `glam` 版本严格对齐，并在 `.github/dependabot.yml` 锁定防误升。 |
| `aoidos-media` | `aoidos-platform` | 默认零第三方 Rust 依赖；可选 `native-ffmpeg` / `native-libass` 仅链接 `aoidos-sdk` v1.0.0 起同 Release 的组件化动态库，不引入 Cargo 原生依赖。 |
| `aoidos-xtask` | `aoidos-platform`、`serde_json`、可选 `sha2` | JSON 解析使用默认 feature（MSRV 1.71），`download` 使用无默认 feature 的 SHA-256 实现（MSRV 1.88）。两者均为 MIT 或 Apache-2.0，见[清单](../../crates/aoidos-xtask/Cargo.toml)。 |
| `xtask` | `aoidos-xtask` | 工作区命令入口。 |

## 依赖准入原则

- 优先用 Rust 标准库实现；新增第三方依赖必须登记实际消费者、许可证（须在 `deny.toml` 允许列表内）、MSRV、feature 集与验收用例。
- 所有依赖均通过 `deny.toml` 执行 RustSec 公告、宽松许可证、重复版本与未知来源检查。
- 禁止引入任何需要 C/C++ 系统库或原生 SDK 链接的重型依赖（原生二进制运行时由 `aoidos-sdk` 承接）。
- `aoidos-media` 的 SDK 组件必须来自同一版本 Release，并按[媒体运行时契约](../architecture/media.md)校验 `manifest.json` 摘要、组装前缀和 ABI 主版本。
