//! 双解复用器（Dual Demuxer）与 FFmpeg LGPL 解码安全抽象。
//!
//! `aoidos-echo` 对同一本地视频文件同时打开两个只读解复用上下文：
//! - [`DemuxRole::Playback`]：主播放管线，负责视频硬解（失败自动回退软解）与音频同步输出；
//! - [`DemuxRole::AiPrefetch`]：AI 预读管线，超前当前 PTS 15–30 秒抽取 16kHz Mono 音轨喂给
//!   `aoidos-asr-worker`，且无需开启视频解码器以节省显存。

use std::path::Path;

use crate::types::{AudioPcmChunk, HwAccelPolicy, MediaError, MediaInfo, Pts, VideoFrame};

/// 双解复用器角色标识。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DemuxRole {
    /// 主播放解复用器（视频硬解 + 音频播放 + 内嵌字幕提取）。
    Playback,
    /// AI 预读解复用器（仅抽取音频流并重采样为 16kHz Mono `f32` PCM）。
    AiPrefetch,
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
    pub fn open(path: &Path, role: DemuxRole, policy: HwAccelPolicy) -> Result<Self, MediaError> {
        #[cfg(feature = "native-ffmpeg")]
        {
            let (ctx, info) = crate::ffi::ffmpeg::NativeFfmpegDecoder::open(path, role)?;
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

    /// 返回当前生效的硬解降级策略。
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
