# 媒体适配 `aoidos-media`

`aoidos-media` 是 L2 媒体适配 crate，默认仅依赖 `yuki-platform`，提供不泄漏 FFmpeg 或 `libass` C 类型的纯安全 Rust API。所有 `unsafe` 与裸指针收口在 `src/ffi/`，仅在启用 `native-ffmpeg` 或 `native-libass` 时编译；不使用 `cxx`，也不要求消费方安装 `libclang` 或 C++ 编译器。

## SDK v1.0.0 组件运行时

上游 [aoidos-sdk v1.0.0](https://github.com/Aoidos-Games/aoidos-sdk/releases/tag/v1.0.0) 保持 C99 媒体桥 ABI 1，但不再发布旧的 `aoidos-sdk-media-<target>` 组合归档。媒体运行时由同一 Release 的以下组件组装：

| 组件 | 用途 |
| --- | --- |
| `ffmpeg` | 精简 LGPL FFmpeg 动态库，已静态集成 dav1d AV1 软件解码器 |
| `media-bridge` | Aoidos C99 解码桥，运行时依赖 `ffmpeg` |
| `libass` | ISC ASS/SSA 字幕光栅化库 |
| `harfbuzz`、`freetype`、`fribidi` | `libass` 的文本塑形、字形光栅化与双向文本依赖 |

Linux x64 的 v1.0.0 组件要求宿主提供 `libicuuc.so.74`、`libva.so.2` 和 `libva-drm.so.2`。`libass` 使用 Fontconfig，另需 `libfontconfig.so.1` 和至少一种可用字体。其他平台使用各自的系统字体提供器。

消费方从 `manifest.json` 取得匹配 `win-x64`、`linux-x64` 或 `macos-arm64` 的归档名与 SHA-256，校验后把各组件内的 `bin/`、`lib/`、`include/` 等目录合并到同一个前缀。`AOIDOS_SDK_DIR` 指向该组装前缀；`AOIDOS_SDK_MEDIA_LIB_DIR` 可显式覆盖构建脚本使用的链接库目录。Windows 运行时优先查找 `bin/`，Unix 平台动态库位于 `lib/`。

## `sdk-lock.toml`

锁定清单按目标平台和组件包记录产物摘要。解析器支持单行赋值、裸键和点分裸键表头，忽略其他命名空间的内容。版本、归档名和摘要必须是单个双引号字符串，不支持转义、控制字符或拼接。数组表、重复表、重复键、键与表路径冲突和层级错误的媒体表返回 `InvalidSdkLock`。表头各段两侧空白不影响重复判定。消费方仍须确认所需组件齐全。示例：

```toml
sdk_version = "1.0.0"
abi_major = 1

[media.linux-x64.ffmpeg]
filename = "aoidos-sdk-ffmpeg-linux-x64.tar.gz"
sha256 = "57667fb6be4ac43b645e49e84d65c0300662cb11b7eee816f1f014187eee2173"

[media.linux-x64.media-bridge]
filename = "aoidos-sdk-media-bridge-linux-x64.tar.gz"
sha256 = "630bdaf04b5fe981298c3304ae3248be336d27b4eed71b4ecb824a1536ec94b0"
```

启用 `native-libass` 时，按同一目标平台追加 `libass`、`harfbuzz`、`freetype` 与 `fribidi` 表节。解析器会拒绝 ABI 不匹配、未知目标或组件，以及与目标平台/扩展名不符的归档名。

## 播放时间轴与解码行为

- 帧 `Pts` 与 `seek` 参数都以容器起点为零点，音视频共享同一参考点并保留轨道间时间差。
- 播放模式使用独立音视频游标，两条轨道各自推进到 EOF；较短轨道结束后不会截断长轨尾部。
- `AiPrefetch` 只解码音频，并保留源采样率与声道数；调用方可通过 [`AudioPcmChunk`](../../crates/aoidos-media/src/types/pcm.rs) 转成 16 kHz 单声道 PCM，保持原时间戳。目标格式的已有缓冲区可直接移交。其他格式按帧取声道均值，按线性插值重采样，整数倍降采样按固定步长取帧。非空输入的输出帧数四舍五入且至少为 1。采样率或声道数为零、样本未按声道对齐时返回 `UnsupportedFormat`。
- ABI 1 最多探测各一条音视频流，未提供语言和字幕轨信息。`language = None` 和空的 `subtitle_streams` 无法证明源文件没有相应元数据。
- 当前 C99 桥输出 CPU RGBA8 视频帧与交错 `f32` PCM，`HwAccelPolicy` 表达调用方偏好并保证软件解码兜底。

## 原生回归

将 `AOIDOS_AV1_FIXTURE_DIR` 指向上游仓库的 `media-bridge/tests/fixtures`，配置组件前缀与平台动态库搜索路径后运行：

```sh
cargo test -p aoidos-media --all-features \
  --test native_av1 --test native_timeline --test native_libass -- --ignored
```

这些测试覆盖 8/10 位 AV1、EOF 后定位、偏移时间线、音视频独立片尾与 ASS 光栅化；常规工作区测试继续使用默认 feature 和纯 Rust 替身。
