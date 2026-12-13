//! 双解复用器（Dual Demuxer）与 FFmpeg LGPL 解码安全抽象。
//!
//! 调用方可以为同一媒体文件分别创建两个只读解复用实例：
//! - [`DemuxRole::Playback`] 输出 CPU 上的 RGBA8 视频帧与交错 `f32` PCM。
//! - [`DemuxRole::AiPrefetch`] 仅输出音频，保留源音轨的采样率与声道数。
//!   调用方可通过 [`AudioPcmChunk::to_asr_pcm_16k_mono`] 转换为 16 kHz 单声道。
//!
//! SDK v1.0.0 的 C99 桥以容器起点作为音视频公共时间零点，并让两条轨道独立推进到
//! EOF；较短轨道结束后不会截断另一轨。`seek` 与帧 `Pts` 都使用该公共时间轴。

use std::path::Path;

use crate::types::{AudioPcmChunk, HwAccelPolicy, MediaError, MediaInfo, Pts, VideoFrame};

/// 双解复用器角色标识。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DemuxRole {
    /// 主播放解复用器，提供视频帧和音频块。
    Playback,
    /// 供 AI 预读的解复用器，仅提供音频块。
    AiPrefetch,
}

impl DemuxRole {
    /// 返回 SDK v1 C ABI 使用的角色编号。
    #[cfg(feature = "native-ffmpeg")]
    pub(crate) const fn native_value(self) -> i32 {
        match self {
            Self::Playback => 0,
            Self::AiPrefetch => 1,
        }
    }
}

/// 跨后端媒体解复用与解码安全接口。
pub trait MediaDecoder {
    /// 返回容器探测后的媒体流总览。
    fn info(&self) -> &MediaInfo;

    /// 返回当前解复用器角色。
    fn role(&self) -> DemuxRole;

    /// 拉取下一帧托管视频帧（`AiPrefetch` 角色可返回 `Ok(None)`）。
    fn next_video_frame(&mut self) -> Result<Option<VideoFrame>, MediaError>;

    /// 拉取下一块交错 `f32` PCM 音频缓冲。
    fn next_audio_chunk(&mut self) -> Result<Option<AudioPcmChunk>, MediaError>;

    /// 定位至目标展示时间戳（微秒）。
    fn seek(&mut self, target: Pts) -> Result<(), MediaError>;
}

/// 基于 `aoidos-sdk` 精简 LGPL FFmpeg 动态库的安全解码封装。
pub struct FfmpegDecoder {
    role: DemuxRole,
    policy: HwAccelPolicy,
    info: MediaInfo,
    #[cfg(feature = "native-ffmpeg")]
    ctx: crate::ffi::ffmpeg::NativeFfmpegDecoder,
}

impl std::fmt::Debug for FfmpegDecoder {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FfmpegDecoder")
            .field("role", &self.role)
            .field("policy", &self.policy)
            .finish_non_exhaustive()
    }
}

impl FfmpegDecoder {
    /// 打开本地媒体文件并探测容器流信息。
    ///
    /// 启用 `native-ffmpeg` feature 时会先核验运行时 FFmpeg 严格为 LGPL 许可，再打开容器；
    /// 未启用该 feature 时返回 [`MediaError::LibraryNotFound`]。
    /// `policy` 记录调用方的硬件加速偏好。当前 SDK 桥采用软件解码。
    pub fn open(path: &Path, role: DemuxRole, policy: HwAccelPolicy) -> Result<Self, MediaError> {
        #[cfg(feature = "native-ffmpeg")]
        {
            let (ctx, info) =
                crate::ffi::ffmpeg::NativeFfmpegDecoder::open(path, role.native_value())?;
            Ok(Self {
                role,
                policy,
                info,
                ctx,
            })
        }
        #[cfg(not(feature = "native-ffmpeg"))]
        {
            let _ = (path, role, policy);
            Err(MediaError::LibraryNotFound(
                "未启用 aoidos-media/native-ffmpeg feature，无法加载 FFmpeg LGPL 动态库".into(),
            ))
        }
    }

    /// 返回调用方请求的硬件加速策略。
    #[must_use]
    pub fn hw_accel_policy(&self) -> &HwAccelPolicy {
        &self.policy
    }
}

impl MediaDecoder for FfmpegDecoder {
    fn info(&self) -> &MediaInfo {
        &self.info
    }

    fn role(&self) -> DemuxRole {
        self.role
    }

    fn next_video_frame(&mut self) -> Result<Option<VideoFrame>, MediaError> {
        if self.role == DemuxRole::AiPrefetch {
            return Ok(None);
        }
        #[cfg(feature = "native-ffmpeg")]
        {
            self.ctx.next_video_frame()
        }
        #[cfg(not(feature = "native-ffmpeg"))]
        {
            Err(MediaError::LibraryNotFound(
                "未启用 aoidos-media/native-ffmpeg feature".into(),
            ))
        }
    }

    fn next_audio_chunk(&mut self) -> Result<Option<AudioPcmChunk>, MediaError> {
        #[cfg(feature = "native-ffmpeg")]
        {
            self.ctx.next_audio_chunk()
        }
        #[cfg(not(feature = "native-ffmpeg"))]
        {
            Err(MediaError::LibraryNotFound(
                "未启用 aoidos-media/native-ffmpeg feature".into(),
            ))
        }
    }

    fn seek(&mut self, target: Pts) -> Result<(), MediaError> {
        #[cfg(feature = "native-ffmpeg")]
        {
            self.ctx.seek_micros(target.as_micros())
        }
        #[cfg(not(feature = "native-ffmpeg"))]
        {
            let _ = target;
            Err(MediaError::LibraryNotFound(
                "未启用 aoidos-media/native-ffmpeg feature".into(),
            ))
        }
    }
}

#[cfg(all(test, not(feature = "native-ffmpeg")))]
#[test]
fn prefetch_skips_video_before_calling_the_backend() {
    // SDK 本身也会屏蔽预读视频。使用未链接的后端，才能区分 Rust 守卫和 SDK 返回的 EOF。
    let mut decoder = FfmpegDecoder {
        role: DemuxRole::AiPrefetch,
        policy: HwAccelPolicy::software_only(),
        info: MediaInfo::default(),
    };
    assert!(matches!(decoder.next_video_frame(), Ok(None)));
    decoder.role = DemuxRole::Playback;
    assert!(matches!(
        decoder.next_video_frame(),
        Err(MediaError::LibraryNotFound(_))
    ));
}
