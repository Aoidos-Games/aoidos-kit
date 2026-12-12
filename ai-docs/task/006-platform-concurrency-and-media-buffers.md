# 006 — 平台并发与媒体缓冲复用

- 状态：`implemented`
- 依赖：[004 平台工具](004-reusable-xtask-and-platform-primitives.md)、[005 媒体封装](005-aoidos-media-ffi-boundary.md)

## 目标与设计

- 使用同一 [平台文件锁](../architecture/platform.md) 协调开发工具安装和 [同目标下载](../architecture/xtask.md)。已校验的文件可复用，失败时保留原目标。
- 进程状态轮询使用同一截止时间。截止时仍运行的子进程会触发进程树清理。
- `AudioPcmChunk` 的借用转换与消费式转换共享校验和重采样实现。消费式转换直接转移符合 16 kHz 单声道要求的缓冲。

- CI 与本地增量验证共用 `cargo test-plan` 的依赖范围。Git 基线无法解析时返回错误，改名保留源路径的检查范围。

## 验证

| 环境或命令 | 预期 | 实际结果 |
| --- | --- | --- |
| Linux `cargo quality` | 默认和可选功能工作区检查通过 | 通过 |
| 单元回归 | 检查锁等待、锁释放、超时边界、PCM 复用与采样结果 | 通过 |
| Linux 多进程探针 | 同目标只下载一次，不同目标并行，等待超时和持锁进程终止后可恢复 | 通过 |
| Linux `cargo ub-check`、`cargo dependency-audit` | Miri 和依赖门禁通过 | 通过 |
| 临时 Git 仓库 | 无效基线失败，Rust 文件改名为 Markdown 仍检查对应包 | 通过 |
| SDK v0.1.3 Linux 原生媒体测试 | 检查 8/10 位 AV1 的 RGBA8 帧、Seek 与 EOF | 通过 |

## 剩余验收

Windows 和 macOS 的运行结果待远程 CI 补充。消费仓升级 Kit 后可采用所有权转换 API。
