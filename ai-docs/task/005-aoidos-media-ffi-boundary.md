# 005 — `aoidos-media` 纯 C FFI 隔离与安全媒体封装

- 状态：`done`
- 依赖：`aoidos-sdk` 任务 001（原始组合媒体包）；v1.0.0 组件化发布升级见[007](007-aoidos-media-sdk-v1-upgrade.md)

## 目标与范围

在 `aoidos-kit` 中新增 `aoidos-media`（按需拆分为 `aoidos-media-sys` + `aoidos-media`），作为组织内唯一的 FFmpeg（LGPL）与 `libass`（ISC）纯 C FFI 与 `unsafe` 收口层，通过 `sdk-lock.toml` 绑定 `aoidos-sdk` 固定版本，使 `aoidos-echo` 及未来组织项目保持零裸 FFI 的纯安全 Rust。

## 设计与实施

- 遵循[分层与演进路线](../architecture/layering.md#原生-ffi-边界约定aoidos-sdk--aoidos-kit--产品仓)。
- **不使用 `cxx`**：FFmpeg 与 `libass` 均为纯 C API，不引入 C++ 桥接层与下游 C++ 编译器负担。
- **`libass` 封装**：基于薄 `extern "C"` 声明封装 Safe Rust `AssRenderer`，输入时间戳与字幕流，输出带坐标的 RGBA 位图切片供上层上传。
- **FFmpeg 封装**：通过 `aoidos-sdk` C99 桥聚焦解码子集（`avformat`、`avcodec`、`avutil`、`swresample`、`swscale`），公开 `HwAccelPolicy` 表达 D3D11VA / VAAPI / VideoToolbox 与 CPU 软解回退偏好；当前桥输出 CPU RGBA8。
- **AI 侧零 FFI**：`whisper.cpp` / `llama.cpp` / Silero VAD 不进入本 crate，由 `aoidos-sdk` 纯 C++ Sidecar（`aoidos-asr-worker`、`aoidos-llm-worker`）通过 IPC 通信；成熟后可按需在 `aoidos-kit` 评估收口通用 IPC 客户端。

## 验收与验证

- [x] 下游消费方编译不依赖本机 `libclang` 或 C++ 编译器。
- [x] `aoidos-media` 公开 API 不泄漏任何裸指针、FFmpeg 或 `libass` C 类型。
- [x] 单元测试覆盖安全类型、PCM、`AssRenderer`、`sdk-lock.toml` 与硬解降级策略，并通过全量质量门禁。

| 环境或命令 | 预期 | 实际结果 |
| --- | --- | --- |
| `cargo quality` | 格式、分层检查、`clippy --all-features --all-targets -D warnings`、工作区全部单测与 hook 构建通过 | 通过（`aoidos-media` 10/10 单测通过，总计全部通过） |
| `cargo check -p aoidos-media --all-features` | `native-ffmpeg` 与 `native-libass` 薄 `extern "C"` FFI 模块零警告编译通过 | 通过 |
| `aoidos-sdk` v1.0.0 组件动态库实机联调 | 动态链接真实 LGPL FFmpeg 与 ISC `libass` 跑通解复用、时间线、独立片尾与 ASS 光栅化 | macOS arm64 通过；组件归档和原生回归范围见[007](007-aoidos-media-sdk-v1-upgrade.md) |

## 结果与剩余项

[PR #6](https://github.com/Aoidos-Games/aoidos-kit/pull/6) 和 [PR #7](https://github.com/Aoidos-Games/aoidos-kit/pull/7) 已合入安全抽象、C FFI 隔离层和真实解码循环。工作区分层检查与 Miri 已覆盖该库。[主分支原生作业](https://github.com/Aoidos-Games/aoidos-kit/actions/runs/49124202009/job/151112124606) 在 macOS arm64 上验证了 FFmpeg 解码与 ASS 光栅化，组件迁移见[任务 007](007-aoidos-media-sdk-v1-upgrade.md)。
