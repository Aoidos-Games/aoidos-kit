# 006 — 平台并发与媒体缓冲复用

- 状态：`done`
- 依赖：[004 平台工具](004-reusable-xtask-and-platform-primitives.md)、[005 媒体封装](005-aoidos-media-ffi-boundary.md)

## 目标与设计

- 使用同一 [平台文件锁](../architecture/platform.md) 协调开发工具安装和 [同目标下载](../architecture/xtask.md)。已校验的文件可复用，失败时保留原目标。
- 进程状态轮询使用同一截止时间。截止时仍运行的子进程会触发进程树清理。
- `AudioPcmChunk` 的借用转换与消费式转换共享校验和重采样实现。消费式转换直接转移符合 16 kHz 单声道要求的缓冲。
- CI 与本地增量验证共用 `cargo test-plan` 的依赖范围。Git 基线无法解析时返回错误，改名保留源路径的检查范围。

## 验收与验证

- [x] 并发下载同一目标复用已校验结果，不同目标可并行。持锁进程终止后可继续。
- [x] 进程在截止轮询时保留已观察到的退出状态，仍运行时清理进程树。
- [x] 目标格式 PCM 转移所有权，借用和消费式转换通过降混及重采样验证。
- [x] 本地与 CI 共用增量依赖计划，覆盖无效基线、改名、路径别名与全量回退。
- [x] Linux、Windows、macOS 全量质量检查、Miri 和依赖审计通过。

| 环境或命令 | 预期 | 实际结果 |
| --- | --- | --- |
| [三平台完整验收](https://github.com/Aoidos-Games/aoidos-kit/actions/runs/48960388443) | Linux、Windows、macOS 执行 `cargo quality`，Ubuntu 执行 Miri 与依赖审计 | 通过。Windows 日志确认锁竞争、截止状态与进程超时清理用例实际运行。 |
| 单元回归 | 检查锁等待、锁释放、超时边界、PCM 复用与采样结果 | 通过 |
| Linux 多进程探针 | 同目标只下载一次，不同目标并行，等待超时和持锁进程终止后可恢复 | 通过 |
| Linux `cargo ub-check`、`cargo dependency-audit` | Miri 和依赖门禁通过 | 通过 |
| 临时 Git 仓库 | 无效基线失败，Rust 文件改名为 Markdown 仍检查对应包 | 通过 |
| SDK v0.1.3 Linux 原生媒体测试 | 检查 8/10 位 AV1 的 RGBA8 帧、Seek 与 EOF | 通过 |

## 结果

ASR 调用方可用 `into_asr_pcm_16k_mono` 转移缓冲所有权。原生 AV1 的 Kit 集成冒烟在 Linux 使用 SDK v0.1.3 验证。
