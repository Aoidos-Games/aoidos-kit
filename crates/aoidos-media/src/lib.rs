//! `aoidos-media`：Aoidos 组织级安全媒体抽象与纯 C FFI（FFmpeg LGPL + `libass` ISC）收口层。
//!
//! ## 架构边界
//! - **零 `cxx`**：FFmpeg 与 `libass` 均为纯 C API，不引入 C++ 桥接层；所有 `unsafe` FFI
//!   严格隔离在本 crate 的 `ffi` 子模块内（仅在启用 `native-ffmpeg` / `native-libass` 时编译）。
//! - **AI 侧零 FFI**：`whisper.cpp`、`llama.cpp` 与 Silero VAD 运行在 `aoidos-sdk` 提供的独立
//!   C++ Sidecar（`aoidos-asr-worker` / `aoidos-llm-worker`）中，不进入本 crate。
//! - **消费方零裸 FFI**：`aoidos-echo` 等产品仓只使用本 crate 暴露的纯安全 Rust 类型与 trait。

pub mod ass;
pub mod demux;
#[cfg(any(feature = "native-ffmpeg", feature = "native-libass"))]
mod ffi;
pub mod sdk;
pub mod types;

pub use ass::{AssCanvasSize, AssRenderer, LibAssRenderer, NullAssRenderer};
pub use demux::{DemuxRole, FfmpegDecoder, MediaDecoder};
pub use sdk::{LockedArtifact, SUPPORTED_SDK_ABI_MAJOR, SdkLock, SdkRuntimeLayout, SdkTarget};
pub use types::{
    AudioPcmChunk, AudioStreamInfo, HwAccelBackend, HwAccelPolicy, MediaError, MediaInfo,
    PixelFormat, Pts, RgbaBitmapSlice, SubtitleCodec, SubtitleStreamInfo, VideoFrame,
    VideoStreamInfo,
};

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::time::Duration;

    use aoidos_platform::host::HostOs;

    use super::*;

    #[test]
    fn pts_formats_srt_timestamps_and_clamps_negative_values() {
        assert_eq!(Pts::from_millis(-500).to_srt_timestamp(), "00:00:00,000");
        assert_eq!(Pts::ZERO.to_srt_timestamp(), "00:00:00,000");
        assert_eq!(
            Pts::from_millis(3_723_456).to_srt_timestamp(),
            "01:02:03,456"
        );
        assert_eq!(
            Pts::from_micros(1_500_000).to_duration(),
            Some(Duration::from_millis(1500))
        );
        assert_eq!(Pts::from_micros(-1).to_duration(), None);
    }

    #[test]
    fn hw_accel_policy_always_ends_with_software_fallback() {
        for host in [HostOs::Windows, HostOs::Linux, HostOs::Macos] {
            let policy = HwAccelPolicy::platform_default(host);
            assert_eq!(
                policy.fallback_order().last(),
                Some(&HwAccelBackend::Software)
            );
            assert!(policy.fallback_order().len() >= 2);
        }
        assert_eq!(
            HwAccelPolicy::software_only().fallback_order(),
            &[HwAccelBackend::Software]
        );
    }

    #[test]
    fn audio_chunk_downmixes_and_resamples_to_16khz_mono() -> Result<(), MediaError> {
        // 48kHz 双声道直流信号（左 0.25，右 0.75 -> 单声道均值 0.50）
        let mut samples = Vec::with_capacity(480 * 2);
        for _ in 0..480 {
            samples.push(0.25);
            samples.push(0.75);
        }
        let chunk = AudioPcmChunk {
            pts: Pts::from_millis(100),
            sample_rate: 48_000,
            channels: 2,
            samples,
        };
        let asr = chunk.to_asr_pcm_16k_mono()?;
        assert_eq!(chunk.into_asr_pcm_16k_mono()?, asr);
        assert_eq!(asr.sample_rate, AudioPcmChunk::ASR_TARGET_SAMPLE_RATE);
        assert_eq!(asr.channels, 1);
        assert_eq!(asr.pts, Pts::from_millis(100));
        assert_eq!(asr.samples.len(), 160);
        for &s in &asr.samples {
            assert!((s - 0.5).abs() < 1e-5, "预期单声道均值 0.5，实际 {s}");
        }
        Ok(())
    }

    #[test]
    fn asr_pcm_reuses_owned_target_format_samples() -> Result<(), MediaError> {
        let chunk = AudioPcmChunk {
            pts: Pts::from_millis(250),
            sample_rate: AudioPcmChunk::ASR_TARGET_SAMPLE_RATE,
            channels: 1,
            samples: vec![-1.0, 0.0, 1.0],
        };
        let sample_buffer = chunk.samples.as_ptr();
        let asr = chunk.into_asr_pcm_16k_mono()?;
        assert_eq!(asr.samples.as_ptr(), sample_buffer, "应复用输入缓冲区");
        assert_eq!(asr.samples, [-1.0, 0.0, 1.0]);
        assert_eq!(asr.pts, Pts::from_millis(250));
        Ok(())
    }

    #[test]
    fn asr_pcm_interpolates_mono_samples() -> Result<(), MediaError> {
        let chunk = AudioPcmChunk {
            pts: Pts::ZERO,
            sample_rate: 8_000,
            channels: 1,
            samples: vec![-1.0, 1.0],
        };
        let asr = chunk.to_asr_pcm_16k_mono()?;
        assert_eq!(asr.samples, [-1.0, 0.0, 1.0, 1.0]);
        assert_eq!(chunk.into_asr_pcm_16k_mono()?, asr);
        Ok(())
    }

    #[test]
    fn audio_chunk_rejects_unaligned_or_zero_channels() {
        let bad_rate = AudioPcmChunk {
            pts: Pts::ZERO,
            sample_rate: 0,
            channels: 2,
            samples: vec![0.0, 0.0],
        };
        assert!(matches!(
            bad_rate.to_asr_pcm_16k_mono(),
            Err(MediaError::UnsupportedFormat(_))
        ));
        assert!(matches!(
            bad_rate.into_asr_pcm_16k_mono(),
            Err(MediaError::UnsupportedFormat(_))
        ));

        let unaligned = AudioPcmChunk {
            pts: Pts::ZERO,
            sample_rate: 16_000,
            channels: 2,
            samples: vec![0.0, 0.0, 0.0],
        };
        assert!(matches!(
            unaligned.to_asr_pcm_16k_mono(),
            Err(MediaError::UnsupportedFormat(_))
        ));
        assert!(matches!(
            unaligned.into_asr_pcm_16k_mono(),
            Err(MediaError::UnsupportedFormat(_))
        ));
    }

    #[test]
    fn sdk_lock_parses_valid_manifest_and_rejects_abi_mismatch_or_macos_x64() {
        let digest = "a".repeat(64);
        let valid = format!(
            r#"
            # aoidos-sdk 锁定清单
            sdk_version = "0.1.0"
            abi_major = 1

            [media.linux-x64]
            filename = "aoidos-sdk-media-linux-x64.tar.gz"
            sha256 = "{digest}"

            [media.macos-arm64]
            filename = "aoidos-sdk-media-macos-arm64.tar.gz"
            sha256 = "{digest}"
            "#
        );
        let lock = match SdkLock::parse(&valid) {
            Ok(v) => v,
            Err(err) => panic!("合法 sdk-lock.toml 解析失败：{err}"),
        };
        assert_eq!(lock.sdk_version, "0.1.0");
        assert_eq!(lock.abi_major, SUPPORTED_SDK_ABI_MAJOR);
        assert_eq!(
            lock.media_for(SdkTarget::LinuxX64)
                .map(|a| a.filename.as_str()),
            Some("aoidos-sdk-media-linux-x64.tar.gz")
        );
        assert!(lock.media_for(SdkTarget::WinX64).is_none());

        let wrong_abi = "sdk_version = \"0.2.0\"\nabi_major = 2\n";
        assert!(matches!(
            SdkLock::parse(wrong_abi),
            Err(MediaError::AbiMismatch {
                expected: 1,
                found: 2
            })
        ));

        let unsupported_target = format!(
            "sdk_version = \"0.1.0\"\nabi_major = 1\n[media.macos-x64]\nfilename = \"x\"\nsha256 = \"{digest}\"\n"
        );
        assert!(matches!(
            SdkLock::parse(&unsupported_target),
            Err(MediaError::UnsupportedTarget(_))
        ));

        // 未知表节中的同名键不得覆盖顶层 sdk_version / abi_major
        let with_other_section = format!(
            r#"
            sdk_version = "0.1.0"
            abi_major = 1

            [asr.linux-x64]
            sdk_version = "9.9.9"
            abi_major = 99
            filename = "aoidos-sdk-asr-worker-linux-x64.tar.gz"
            sha256 = "{digest}"
            "#
        );
        let parsed = match SdkLock::parse(&with_other_section) {
            Ok(v) => v,
            Err(err) => panic!("包含非 media 表节的清单解析失败：{err}"),
        };
        assert_eq!(parsed.sdk_version, "0.1.0");
        assert_eq!(parsed.abi_major, 1);

        // 空 filename 应被拒绝
        let empty_filename = format!(
            "sdk_version = \"0.1.0\"\nabi_major = 1\n[media.linux-x64]\nfilename = \"\"\nsha256 = \"{digest}\"\n"
        );
        assert!(matches!(
            SdkLock::parse(&empty_filename),
            Err(MediaError::InvalidSdkLock(_))
        ));

        // 架构匹配校验（明确拒绝 macos-x64）
        assert_eq!(
            SdkTarget::from_host_and_arch(HostOs::Macos, "aarch64"),
            Some(SdkTarget::MacOsArm64)
        );
        assert_eq!(SdkTarget::from_host_and_arch(HostOs::Macos, "x86_64"), None);
    }

    #[test]
    fn sdk_runtime_layout_resolves_platform_library_names() {
        let linux = SdkRuntimeLayout::new(Path::new("/opt/sdk"), HostOs::Linux);
        assert_eq!(linux.shared_library_filename("avcodec"), "libavcodec.so");
        assert_eq!(linux.shared_library_filename("ass"), "libass.so");

        let macos = SdkRuntimeLayout::new(Path::new("/opt/sdk"), HostOs::Macos);
        assert_eq!(macos.shared_library_filename("ass"), "libass.dylib");

        let win = SdkRuntimeLayout::new(Path::new("C:/sdk"), HostOs::Windows);
        assert_eq!(win.shared_library_filename("avformat"), "avformat.dll");
    }

    #[test]
    fn null_ass_renderer_tracks_canvas_and_returns_empty_slices() {
        let mut renderer = NullAssRenderer::new();
        assert!(
            renderer
                .set_canvas_size(AssCanvasSize {
                    width: 1920,
                    height: 1080
                })
                .is_ok()
        );
        assert!(renderer.load_track(b"[Script Info]\nTitle: demo\n").is_ok());
        let slices = match renderer.render_frame(Pts::from_millis(1_000)) {
            Ok(v) => v,
            Err(err) => panic!("NullAssRenderer 渲染失败：{err}"),
        };
        assert!(slices.is_empty());
        assert!(matches!(
            renderer.set_canvas_size(AssCanvasSize {
                width: 0,
                height: 1080
            }),
            Err(MediaError::UnsupportedFormat(_))
        ));
    }

    #[test]
    fn native_handles_report_library_not_found_without_native_features() {
        #[cfg(not(feature = "native-libass"))]
        assert!(matches!(
            LibAssRenderer::new(AssCanvasSize {
                width: 1280,
                height: 720
            }),
            Err(MediaError::LibraryNotFound(_))
        ));

        #[cfg(not(feature = "native-ffmpeg"))]
        assert!(matches!(
            FfmpegDecoder::open(
                Path::new("demo.mkv"),
                DemuxRole::Playback,
                HwAccelPolicy::software_only()
            ),
            Err(MediaError::LibraryNotFound(_))
        ));
    }
}
