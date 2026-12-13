# 分级依赖规范

依赖从使用者指向提供者。每条 workspace 依赖边必须指向**严格更低**的等级，并出现在本页允许清单里。同级、反向和自依赖一律拒绝。总体演进路线见[分层与演进路线](../architecture/layering.md)。

## Workspace 分级

| 等级 | 成员 | 允许直接依赖的 workspace 成员 | 外部能力边界 |
| --- | --- | --- | --- |
| L1 平台基础 | `aoidos-platform` | 无 | 默认纯标准库、零非可选外部依赖；可选 feature（`file-publication`、`crash-reporting`、`sdk-discovery`）按目标引入最小 OS 绑定。 |
| L1 空间基础 | `aoidos-foundation` | 无 | 仅依赖锁定版本的 [`glam`](dependencies.md)，提供世界空间数学（后续按需扩展无引擎基础约定）。 |
| L2 媒体适配 | `aoidos-media` | `aoidos-platform` | 默认零非可选外部依赖（安全领域类型、组件化 `sdk-lock.toml` 解析、16kHz Mono PCM 重采样、硬解降级策略）；可选 `native-ffmpeg` / `native-libass` feature 通过极薄 `extern "C"` 绑定对接 `aoidos-sdk` v1.0.0 起同 Release 的组件动态库（零 `cxx`，零 `libclang`）。 |
| L2 工程调度库 | `aoidos-xtask` | `aoidos-platform` | `serde_json` 元数据/报告解析与可选 `sha2` 下载校验，面向全部 Aoidos 仓库提供可复用的分层检查、Miri、覆盖率、依赖审计、增量验证与 Git hooks 内核。 |
| L2 模拟核心（候选） | `aoidos-sim` | `aoidos-platform`、`aoidos-foundation` | 纯 Rust 确定性时钟、调度、RNG 与命令协议，可选 `serde`，禁止引入引擎或 UI 依赖。 |
| L3 脚本宿主（候选） | `aoidos-script` | `aoidos-platform`、`aoidos-foundation`、`aoidos-sim` | Luau 沙箱与宿主 API，禁止引入引擎或桌面 UI 依赖。 |
| L4 引擎适配（候选，按需） | `aoidos-bevy-*` | L1–L3 对应基础/模拟/脚本 crate | 唯一允许依赖 `bevy` / `bevy_*` 的层级；各适配 crate 仅启用自身所需的最小 Bevy feature，不提前拆空 crate。 |
| L5 工程入口 | `xtask` | `aoidos-xtask` | `aoidos-kit` 自身薄调度二进制与 `kit-git-hook`，运行时 crate 禁止反向依赖 `xtask`。 |

## 绝对禁止的依赖方向

- 所有 `aoidos-*` crate 均**禁止**依赖任何产品或业务层 crate（如 `historia-*`、`echo-*`）。
- L1–L3（`aoidos-platform`、`aoidos-foundation`、`aoidos-sim`、`aoidos-script`）在普通、构建、开发、目标特定和可选依赖中均**禁止**出现 `bevy`、`bevy_*`、`slint`、`wgpu` 或 `ffmpeg-next`。
- 禁止引入与 `Apache-2.0` 不兼容或具传染性的许可证（如 GPL / AGPL）。
- `aoidos-platform` 禁止非可选依赖，默认构建仅使用标准库，确保可无负担地被组织内所有项目与 `xtask` 复用。
