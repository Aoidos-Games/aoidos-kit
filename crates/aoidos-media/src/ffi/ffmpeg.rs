//! `aoidos_ffmpeg_bridge`（FFmpeg LGPL 稳定 C99 ABI v1）极薄 `extern "C"` 绑定与 RAII 封装。
//!
//! SDK v1.0.0 起帧时间戳与定位参数均相对于容器起点，音视频使用独立解复用游标。

#![allow(unsafe_code)]

use std::ffi::{CStr, CString, c_char};
use std::path::Path;
use std::ptr::{self, NonNull};
use std::time::Duration;

use crate::demux::DemuxRole;
use crate::types::{
    AudioPcmChunk, AudioStreamInfo, HwAccelBackend, MediaError, MediaInfo, PixelFormat, Pts,
    VideoFrame, VideoStreamInfo,
};

#[repr(C)]
struct AoidosDecoder {
    _private: [u8; 0],
}

#[repr(C)]
#[derive(Clone, Copy)]
struct AoidosMediaInfoRaw {
    duration_us: i64,
    video_width: u32,
    video_height: u32,
    video_stream_index: i32,
    audio_sample_rate: u32,
    audio_channels: u16,
    reserved: u16,
    audio_stream_index: i32,
    video_codec: [c_char; 32],
    audio_codec: [c_char; 32],
}

impl Default for AoidosMediaInfoRaw {
    fn default() -> Self {
        Self {
            duration_us: 0,
            video_width: 0,
            video_height: 0,
            video_stream_index: -1,
            audio_sample_rate: 0,
            audio_channels: 0,
            reserved: 0,
            audio_stream_index: -1,
            video_codec: [0; 32],
            audio_codec: [0; 32],
        }
    }
}

#[repr(C)]
struct AoidosVideoFrameRaw {
    pts_us: i64,
    width: u32,
    height: u32,
    stride: u32,
    rgba_data: *mut u8,
    rgba_len: usize,
}

impl Default for AoidosVideoFrameRaw {
    fn default() -> Self {
        Self {
            pts_us: 0,
            width: 0,
            height: 0,
            stride: 0,
            rgba_data: ptr::null_mut(),
            rgba_len: 0,
        }
    }
}

#[repr(C)]
struct AoidosAudioChunkRaw {
    pts_us: i64,
    sample_rate: u32,
    channels: u16,
    reserved: u16,
    samples: *mut f32,
    sample_count: usize,
}

impl Default for AoidosAudioChunkRaw {
    fn default() -> Self {
        Self {
            pts_us: 0,
            sample_rate: 0,
            channels: 0,
            reserved: 0,
            samples: ptr::null_mut(),
            sample_count: 0,
        }
    }
}

unsafe extern "C" {
    fn aoidos_ffmpeg_verify_lgpl() -> i32;
    fn aoidos_decoder_open(
        path: *const c_char,
        role: i32,
        out_decoder: *mut *mut AoidosDecoder,
    ) -> i32;
    fn aoidos_decoder_get_info(dec: *const AoidosDecoder, out_info: *mut AoidosMediaInfoRaw)
    -> i32;
    fn aoidos_decoder_next_video(
        dec: *mut AoidosDecoder,
        out_frame: *mut AoidosVideoFrameRaw,
    ) -> i32;
    fn aoidos_decoder_next_audio(
        dec: *mut AoidosDecoder,
        out_chunk: *mut AoidosAudioChunkRaw,
    ) -> i32;
    fn aoidos_decoder_seek(dec: *mut AoidosDecoder, target_us: i64) -> i32;
    fn aoidos_video_frame_free(frame: *mut AoidosVideoFrameRaw);
    fn aoidos_audio_chunk_free(chunk: *mut AoidosAudioChunkRaw);
    fn aoidos_decoder_close(dec: *mut AoidosDecoder);
}

/// 运行期核验动态链接的 FFmpeg 严格为 LGPL 许可且无 GPL/nonfree 编译开关。
pub(crate) fn verify_lgpl_runtime() -> Result<(), MediaError> {
    // SAFETY: 纯查询函数，无指针参数。
    let rc = unsafe { aoidos_ffmpeg_verify_lgpl() };
    if rc != 0 {
        return Err(MediaError::DecodeFailed(format!(
            "运行时 FFmpeg LGPL 合规核验失败（错误码 {rc}）"
        )));
    }
    Ok(())
}

fn c_char_buf_to_string(buf: &[c_char; 32]) -> String {
    let bytes: Vec<u8> = buf
        .iter()
        .take_while(|&&ch| ch != 0)
        .map(|&ch| ch as u8)
        .collect();
    CStr::from_bytes_until_nul(&[bytes.as_slice(), &[0]].concat())
        .ok()
        .and_then(|s| s.to_str().ok())
        .map_or_else(
            || String::from_utf8_lossy(&bytes).into_owned(),
            str::to_owned,
        )
}

/// 具备 RAII 释放保障的 `aoidos_ffmpeg_bridge` 原生解码器句柄。
pub(crate) struct NativeFfmpegDecoder {
    raw: NonNull<AoidosDecoder>,
}

impl NativeFfmpegDecoder {
    pub(crate) fn open(path: &Path, role: DemuxRole) -> Result<(Self, MediaInfo), MediaError> {
        verify_lgpl_runtime()?;

        let path_str = path
            .to_str()
            .ok_or_else(|| MediaError::UnsupportedFormat("媒体文件路径不是合法 UTF-8".into()))?;
        let c_path = CString::new(path_str)
            .map_err(|_| MediaError::UnsupportedFormat("媒体文件路径包含 NUL 字节".into()))?;

        let role_id = match role {
            DemuxRole::Playback => 0,
            DemuxRole::AiPrefetch => 1,
        };

        let mut ptr_out: *mut AoidosDecoder = ptr::null_mut();
        // SAFETY: c_path 为合法 NUL 结尾字符串，ptr_out 有效且失败时保持空。
        let rc = unsafe { aoidos_decoder_open(c_path.as_ptr(), role_id, &mut ptr_out) };
        if rc < 0 {
            return Err(MediaError::DecodeFailed(format!(
                "aoidos_decoder_open 打开失败（错误码 {rc}）"
            )));
        }
        let Some(raw) = NonNull::new(ptr_out) else {
            return Err(MediaError::DecodeFailed(
                "aoidos_decoder_open 返回空句柄".into(),
            ));
        };

        let handle = Self { raw };
        let info = handle.query_info()?;
        Ok((handle, info))
    }

    fn query_info(&self) -> Result<MediaInfo, MediaError> {
        let mut raw_info = AoidosMediaInfoRaw::default();
        // SAFETY: self.raw 有效，raw_info 为栈上可写结构。
        let rc = unsafe { aoidos_decoder_get_info(self.raw.as_ptr(), &mut raw_info) };
        if rc < 0 {
            return Err(MediaError::DecodeFailed(format!(
                "aoidos_decoder_get_info 查询失败（错误码 {rc}）"
            )));
        }

        let duration = u64::try_from(raw_info.duration_us)
            .ok()
            .filter(|&us| us > 0)
            .map(Duration::from_micros);

        let mut video_streams = Vec::new();
        if raw_info.video_stream_index >= 0 {
            video_streams.push(VideoStreamInfo {
                stream_index: raw_info.video_stream_index as usize,
                codec_name: c_char_buf_to_string(&raw_info.video_codec),
                width: raw_info.video_width,
                height: raw_info.video_height,
            });
        }

        let mut audio_streams = Vec::new();
        if raw_info.audio_stream_index >= 0 {
            audio_streams.push(AudioStreamInfo {
                stream_index: raw_info.audio_stream_index as usize,
                codec_name: c_char_buf_to_string(&raw_info.audio_codec),
                sample_rate: raw_info.audio_sample_rate,
                channels: raw_info.audio_channels,
                language: None,
            });
        }

        Ok(MediaInfo {
            duration,
            video_streams,
            audio_streams,
            subtitle_streams: Vec::new(),
        })
    }

    pub(crate) fn next_video_frame(&mut self) -> Result<Option<VideoFrame>, MediaError> {
        let mut raw = AoidosVideoFrameRaw::default();
        // SAFETY: self.raw 有效；返回 1 时由本方法负责调用 aoidos_video_frame_free 释放。
        let rc = unsafe { aoidos_decoder_next_video(self.raw.as_ptr(), &mut raw) };
        if rc == 0 {
            return Ok(None);
        }
        if rc < 0 {
            return Err(MediaError::DecodeFailed(format!(
                "aoidos_decoder_next_video 解码失败（错误码 {rc}）"
            )));
        }

        let rgba = if raw.rgba_data.is_null() || raw.rgba_len == 0 {
            Vec::new()
        } else {
            // SAFETY: 桥接层保证 rgba_data 指向长度至少 rgba_len 的有效只读字节区间。
            unsafe { std::slice::from_raw_parts(raw.rgba_data, raw.rgba_len) }.to_vec()
        };
        let frame = VideoFrame {
            pts: Pts::from_micros(raw.pts_us),
            width: raw.width,
            height: raw.height,
            format: PixelFormat::Rgba8,
            backend: HwAccelBackend::Software,
            planes: vec![rgba],
            strides: vec![raw.stride as usize],
        };
        // SAFETY: 立即释放 C 侧分配的帧缓冲，由 Rust 托管副本独立存活。
        unsafe { aoidos_video_frame_free(&mut raw) };
        Ok(Some(frame))
    }

    pub(crate) fn next_audio_chunk(&mut self) -> Result<Option<AudioPcmChunk>, MediaError> {
        let mut raw = AoidosAudioChunkRaw::default();
        // SAFETY: self.raw 有效；返回 1 时由本方法负责调用 aoidos_audio_chunk_free 释放。
        let rc = unsafe { aoidos_decoder_next_audio(self.raw.as_ptr(), &mut raw) };
        if rc == 0 {
            return Ok(None);
        }
        if rc < 0 {
            return Err(MediaError::DecodeFailed(format!(
                "aoidos_decoder_next_audio 解码失败（错误码 {rc}）"
            )));
        }

        let samples = if raw.samples.is_null() || raw.sample_count == 0 {
            Vec::new()
        } else {
            // SAFETY: 桥接层保证 samples 指向长度至少 sample_count 的有效 f32 切片。
            unsafe { std::slice::from_raw_parts(raw.samples, raw.sample_count) }.to_vec()
        };
        let chunk = AudioPcmChunk {
            pts: Pts::from_micros(raw.pts_us),
            sample_rate: raw.sample_rate,
            channels: raw.channels,
            samples,
        };
        // SAFETY: 立即释放 C 侧分配的音频缓冲。
        unsafe { aoidos_audio_chunk_free(&mut raw) };
        Ok(Some(chunk))
    }

    pub(crate) fn seek_micros(&mut self, micros: i64) -> Result<(), MediaError> {
        // SAFETY: self.raw 在 Self 存活期间有效。
        let rc = unsafe { aoidos_decoder_seek(self.raw.as_ptr(), micros.max(0)) };
        if rc < 0 {
            return Err(MediaError::DecodeFailed(format!(
                "aoidos_decoder_seek 定位失败（错误码 {rc}）"
            )));
        }
        Ok(())
    }
}

impl Drop for NativeFfmpegDecoder {
    fn drop(&mut self) {
        // SAFETY: self.raw 由 aoidos_decoder_open 分配且仅在 Drop 中释放一次。
        unsafe { aoidos_decoder_close(self.raw.as_ptr()) };
    }
}

// SAFETY: NativeFfmpegDecoder 独占底层解码器实例，可跨线程移动所有权（不实现 Sync）。
unsafe impl Send for NativeFfmpegDecoder {}
