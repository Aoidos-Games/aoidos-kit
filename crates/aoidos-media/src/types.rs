//! 媒体安全领域类型：时间戳、像素格式、硬解策略、音频 PCM 缓冲、ASS RGBA 位图与错误枚举。
//!
//! 本模块不暴露任何 FFmpeg 或 `libass` 裸指针/C 类型，供上层产品仓以纯安全 Rust 消费。

use std::borrow::Cow;
use std::error::Error;
use std::fmt;
use std::io;
use std::time::Duration;

use aoidos_platform::host::HostOs;

/// 媒体展示时间戳（Presentation Timestamp），单位为微秒。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Pts(i64);

impl Pts {
    /// 零时间戳常量。
    pub const ZERO: Self = Self(0);

    /// 从微秒构造时间戳。
    #[must_use]
    pub const fn from_micros(micros: i64) -> Self {
        Self(micros)
    }

    /// 从毫秒构造时间戳。
    #[must_use]
    pub const fn from_millis(millis: i64) -> Self {
        Self(millis.saturating_mul(1_000))
    }

    /// 返回微秒表示。
    #[must_use]
    pub const fn as_micros(self) -> i64 {
        self.0
    }

    /// 返回向零截断的毫秒表示。
    #[must_use]
    pub const fn as_millis(self) -> i64 {
        self.0 / 1_000
    }

    /// 若时间戳非负，则转换为标准库 [`Duration`]。
    #[must_use]
    pub fn to_duration(self) -> Option<Duration> {
        u64::try_from(self.0).ok().map(Duration::from_micros)
    }

    /// 格式化为标准 `.srt` 时间码（`HH:MM:SS,mmm`，负时间戳按 `00:00:00,000` 截断）。
    #[must_use]
    pub fn to_srt_timestamp(self) -> String {
        let total_ms = self.as_millis().max(0);
        let ms = total_ms % 1_000;
        let total_secs = total_ms / 1_000;
        let secs = total_secs % 60;
        let total_mins = total_secs / 60;
        let mins = total_mins % 60;
        let hours = total_mins / 60;
        format!("{hours:02}:{mins:02}:{secs:02},{ms:03}")
    }
}

/// 视频帧像素格式。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PixelFormat {
    /// 8-bit 半平面 YUV 4:2:0（硬解主流输出格式）。
    Nv12,
    /// 10-bit 半平面 YUV 4:2:0（HDR 常见硬解输出格式）。
    P010,
    /// 8-bit 平面 YUV 4:2:0（CPU 软解常见输出格式）。
    Yuv420p,
    /// 8-bit 交错 RGBA。
    Rgba8,
}

/// 跨平台视频硬件解码后端。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HwAccelBackend {
    /// Windows Direct3D 11 Video Acceleration。
    D3d11Va,
    /// Linux VA-API。
    VaApi,
    /// 跨平台 Vulkan Video。
    VulkanVideo,
    /// macOS Apple Silicon VideoToolbox。
    VideoToolbox,
    /// FFmpeg CPU 软解兜底。
    Software,
}

/// 硬件解码探测与降级策略。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HwAccelPolicy {
    preferred_order: Vec<HwAccelBackend>,
}

impl HwAccelPolicy {
    /// 按宿主平台返回默认的硬解优先级与软解兜底顺序。
    #[must_use]
    pub fn platform_default(host: HostOs) -> Self {
        let preferred_order = match host {
            HostOs::Windows => vec![HwAccelBackend::D3d11Va, HwAccelBackend::Software],
            HostOs::Linux => vec![
                HwAccelBackend::VaApi,
                HwAccelBackend::VulkanVideo,
                HwAccelBackend::Software,
            ],
            HostOs::Macos => vec![HwAccelBackend::VideoToolbox, HwAccelBackend::Software],
            HostOs::Other => vec![HwAccelBackend::Software],
        };
        Self { preferred_order }
    }

    /// 仅使用 CPU 软解（适用于无头服务器或硬解故障隔离）。
    #[must_use]
    pub fn software_only() -> Self {
        Self {
            preferred_order: vec![HwAccelBackend::Software],
        }
    }

    /// 返回按优先级排列的后端列表，末尾始终保证存在 [`HwAccelBackend::Software`]。
    #[must_use]
    pub fn fallback_order(&self) -> &[HwAccelBackend] {
        &self.preferred_order
    }
}

/// 字幕轨道编码类型。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SubtitleCodec {
    Ass,
    Ssa,
    Srt,
    WebVtt,
    Pgs,
    Unknown,
}

/// 视频流基础元数据。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VideoStreamInfo {
    pub stream_index: usize,
    pub codec_name: String,
    pub width: u32,
    pub height: u32,
}

/// 音频流基础元数据。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AudioStreamInfo {
    pub stream_index: usize,
    pub codec_name: String,
    pub sample_rate: u32,
    pub channels: u16,
    pub language: Option<String>,
}

/// 内嵌字幕流基础元数据。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SubtitleStreamInfo {
    pub stream_index: usize,
    pub codec: SubtitleCodec,
    pub language: Option<String>,
    pub title: Option<String>,
}

/// 容器探测后的媒体总览信息。
///
/// SDK ABI 1 仅返回最多一条视频流和一条音频流的基础元数据，不提供字幕流详情、
/// 语言标签或多轨列表；原生 FFmpeg 后端会将这两条流映射到对应向量，字幕列表为空。
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct MediaInfo {
    pub duration: Option<Duration>,
    pub video_streams: Vec<VideoStreamInfo>,
    pub audio_streams: Vec<AudioStreamInfo>,
    pub subtitle_streams: Vec<SubtitleStreamInfo>,
}

/// 托管的视频帧数据（无底层 FFmpeg 生命周期耦合）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VideoFrame {
    pub pts: Pts,
    pub width: u32,
    pub height: u32,
    pub format: PixelFormat,
    pub backend: HwAccelBackend,
    pub planes: Vec<Vec<u8>>,
    pub strides: Vec<usize>,
}

/// 交错 `f32` PCM 音频块（范围归一化至 `[-1.0, 1.0]`）。
#[derive(Debug, Clone, PartialEq)]
pub struct AudioPcmChunk {
    pub pts: Pts,
    pub sample_rate: u32,
    pub channels: u16,
    pub samples: Vec<f32>,
}

impl AudioPcmChunk {
    /// 目标 AI 语音识别标准采样率（16kHz）。
    pub const ASR_TARGET_SAMPLE_RATE: u32 = 16_000;

    /// 借用交错 `f32` PCM 并转换为 16 kHz 单声道。
    ///
    /// # Errors
    ///
    /// 采样率或声道数为零，或样本数与声道数不对齐时，返回 [`MediaError::UnsupportedFormat`]。
    pub fn to_asr_pcm_16k_mono(&self) -> Result<Self, MediaError> {
        Self::convert_asr_pcm(
            self.pts,
            self.sample_rate,
            self.channels,
            Cow::Borrowed(&self.samples),
        )
    }

    /// 消耗交错 `f32` PCM 并转换为 16 kHz 单声道，目标格式的输入直接复用样本缓冲区。
    ///
    /// # Errors
    ///
    /// 采样率或声道数为零，或样本数与声道数不对齐时，返回 [`MediaError::UnsupportedFormat`]。
    pub fn into_asr_pcm_16k_mono(self) -> Result<Self, MediaError> {
        Self::convert_asr_pcm(
            self.pts,
            self.sample_rate,
            self.channels,
            Cow::Owned(self.samples),
        )
    }

    fn convert_asr_pcm(
        pts: Pts,
        sample_rate: u32,
        channels: u16,
        samples: Cow<'_, [f32]>,
    ) -> Result<Self, MediaError> {
        if sample_rate == 0 || channels == 0 {
            return Err(MediaError::UnsupportedFormat(
                "音频采样率与声道数必须大于 0".into(),
            ));
        }
        let ch = usize::from(channels);
        if !samples.len().is_multiple_of(ch) {
            return Err(MediaError::UnsupportedFormat(
                "交错 PCM 采样长度与声道数不对齐".into(),
            ));
        }

        let mono = if ch == 1 {
            samples
        } else {
            let inv = 1.0_f32 / f32::from(channels);
            Cow::Owned(
                samples
                    .chunks_exact(ch)
                    .map(|frame| frame.iter().copied().sum::<f32>() * inv)
                    .collect(),
            )
        };

        // 目标格式可直接使用已有样本；其余单声道数据直接从源缓冲区插值。
        if sample_rate == Self::ASR_TARGET_SAMPLE_RATE || mono.is_empty() {
            return Ok(Self {
                pts,
                sample_rate: Self::ASR_TARGET_SAMPLE_RATE,
                channels: 1,
                samples: mono.into_owned(),
            });
        }

        let ratio = f64::from(sample_rate) / f64::from(Self::ASR_TARGET_SAMPLE_RATE);
        let out_len = ((mono.len() as f64) / ratio).round().max(1.0) as usize;
        let mut resampled = Vec::with_capacity(out_len);
        let last_idx = mono.len() - 1;

        for i in 0..out_len {
            let src_pos = (i as f64) * ratio;
            let idx0 = (src_pos.floor() as usize).min(last_idx);
            let idx1 = (idx0 + 1).min(last_idx);
            let frac = (src_pos - (idx0 as f64)).clamp(0.0, 1.0) as f32;
            let sample = mono[idx0] * (1.0 - frac) + mono[idx1] * frac;
            resampled.push(sample);
        }

        Ok(Self {
            pts,
            sample_rate: Self::ASR_TARGET_SAMPLE_RATE,
            channels: 1,
            samples: resampled,
        })
    }
}

/// 单个光栅化后的 ASS/SSA 特效字幕 RGBA8 位图切片，可直接上传至 `wgpu` 纹理叠加。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RgbaBitmapSlice {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub stride: usize,
    pub rgba: Vec<u8>,
}

/// `aoidos-media` 统一错误类型（不泄漏任何底层 C/FFI 错误码）。
#[derive(Debug)]
pub enum MediaError {
    Io(io::Error),
    InvalidSdkLock(String),
    AbiMismatch { expected: u32, found: u32 },
    UnsupportedTarget(String),
    UnsupportedPackage(String),
    LibraryNotFound(String),
    DecodeFailed(String),
    SubtitleRenderFailed(String),
    UnsupportedFormat(String),
}

impl fmt::Display for MediaError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(err) => write!(f, "媒体 I/O 错误：{err}"),
            Self::InvalidSdkLock(msg) => write!(f, "sdk-lock.toml 解析或校验失败：{msg}"),
            Self::AbiMismatch { expected, found } => {
                write!(
                    f,
                    "aoidos-sdk ABI 主版本不兼容：预期 {expected}，实际 {found}"
                )
            }
            Self::UnsupportedTarget(target) => write!(f, "不支持的目标平台：{target}"),
            Self::UnsupportedPackage(package) => {
                write!(f, "不支持的 aoidos-sdk 媒体组件：{package}")
            }
            Self::LibraryNotFound(detail) => {
                write!(f, "未找到所需原生动态库或未启用对应 feature：{detail}")
            }
            Self::DecodeFailed(msg) => write!(f, "媒体解码失败：{msg}"),
            Self::SubtitleRenderFailed(msg) => write!(f, "ASS 字幕光栅化失败：{msg}"),
            Self::UnsupportedFormat(msg) => write!(f, "不支持的媒体格式或参数：{msg}"),
        }
    }
}

impl Error for MediaError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Io(err) => Some(err),
            _ => None,
        }
    }
}

impl From<io::Error> for MediaError {
    fn from(value: io::Error) -> Self {
        Self::Io(value)
    }
}

#[cfg(test)]
#[path = "types/tests.rs"]
mod tests;
