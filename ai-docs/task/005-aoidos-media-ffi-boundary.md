# 005 — `aoidos-media` 纯 C FFI 隔离与安全媒体封装

- 状态：`implemented`
- 依赖：`aoidos-sdk` 任务 001（`aoidos-sdk-media-<target>` 三平台动态库与头文件产出）

## 目标与范围

在 `aoidos-kit` 中新增 `aoidos-media`（按需拆分为 `aoidos-media-sys` + `aoidos-media`），作为组织内唯一的 FFmpeg（LGPL）与 `libass`（ISC）纯 C FFI 与 `unsafe` 收口层，通过 `sdk-lock.toml` 绑定 `aoidos-sdk` 固定版本，使 `aoidos-echo` 及未来组织项目保持零裸 FFI 的纯安全 Rust。

## 设计与实施

- 遵循[分层与演进路线](../architecture/layering.md#原生-ffi-边界约定aoidos-sdk--aoidos-kit--产品仓)。
- **不使用 `cxx`**：FFmpeg 与 `libass` 均为纯 C API，不引入 C++ 桥接层与下游 C++ 编译器负担。
- **`libass` 封装**：基于 `aoidos-sdk` 预生成 `bindgen` 绑定或薄 `extern "C"` 声明封装 Safe Rust `AssRenderer`，输入时间戳与字幕流，输出带坐标的 RGBA 位图切片供 `wgpu` 上传。
- **FFmpeg 封装**：聚焦解码子集（`avformat`、`avcodec`、`avutil`、`swresample`）与跨平台硬解探测（D3D11VA / VAAPI / VideoToolbox + CPU 软解回退），优先采用 CI 预生成 `bindgen` 绑定（免本机 `libclang`）；早期原型阶段亦可将 `ffmpeg-next` 隐藏在 `aoidos-media` 安全接口之后并可无痛替换。
- **AI 侧零 FFI**：`whisper.cpp` / `llama.cpp` / Silero VAD 不进入本 crate，由 `aoidos-sdk` 纯 C++ Sidecar（`aoidos-asr-worker`、`aoidos-llm-worker`）通过 IPC 通信；成熟后可按需在 `aoidos-kit` 评估收口通用 IPC 客户端。

## 验收与验证

- [ ] 下游消费方（`aoidos-echo`）编译不依赖本机 `libclang` 或 C++ 编译器。
- [ ] `aoidos-media` 公开 API 不泄漏任何裸指针、FFmpeg 或 `libass` C 类型。
- [ ] 单元测试覆盖 `AssRenderer` 与 FFmpeg 解码/硬解降级基础路径，并通过 `cargo xtask` 全量质量门禁。

| 环境或命令 | 预期 | 实际结果 |
| --- | --- | --- |
| `cargo quality` | 格式、分层检查、`clippy --all-features --all-targets -D warnings`、工作区全部单测与 hook 构建通过 | 通过（`aoidos-media` 8/8 单测通过，总计全部通过） |
| `cargo check -p aoidos-media --all-features` | `native-ffmpeg` 与 `native-libass` 薄 `extern "C"` FFI 模块零警告编译通过 | 通过 |
| `aoidos-sdk-media` 动态库实机联调 | 动态链接真实 LGPL FFmpeg 与 ISC `libass` 跑通解复用与 ASS 光栅化 | 待 `aoidos-sdk` 媒体包实机发版后联调 |

## 结果与剩余项

已完成 `crates/aoidos-media` 完整安全抽象与可选纯 C FFI 隔离层（零 `cxx`、零 `libclang`），并接入工作区 `xtask` 分层策略与 `MIRI_SPEC`；剩余项为待 `aoidos-sdk-media` 三平台动态库发版后补齐 FFmpeg 解码循环与实机联调测试。
