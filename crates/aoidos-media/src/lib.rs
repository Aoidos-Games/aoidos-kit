//! `aoidos-media`：Aoidos 组织级安全媒体抽象与纯 C FFI（FFmpeg LGPL + `libass` ISC）收口层。
//!
//! ## 架构边界
//! - **SDK v1.0.0 组件化运行时**：`ffmpeg`、`media-bridge`、`libass` 及其依赖包从同一
//!   Release 校验后合并为本地前缀；`sdk-lock.toml` 按目标平台和组件包记录摘要。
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
pub use sdk::{
    LockedArtifact, SUPPORTED_SDK_ABI_MAJOR, SdkLock, SdkPackage, SdkRuntimeLayout, SdkTarget,
};
pub use types::{
    AudioPcmChunk, AudioStreamInfo, HwAccelBackend, HwAccelPolicy, MediaError, MediaInfo,
    PixelFormat, Pts, RgbaBitmapSlice, SubtitleCodec, SubtitleStreamInfo, VideoFrame,
    VideoStreamInfo,
};

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::time::Duration;

    use yuki_platform::host::HostOs;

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

        let zero_channels = AudioPcmChunk {
            pts: Pts::ZERO,
            sample_rate: 16_000,
            channels: 0,
            samples: Vec::new(),
        };
        assert!(matches!(
            zero_channels.to_asr_pcm_16k_mono(),
            Err(MediaError::UnsupportedFormat(_))
        ));
        assert!(matches!(
            zero_channels.into_asr_pcm_16k_mono(),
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
    fn sdk_lock_rejects_ambiguous_tables_and_duplicate_keys() {
        let root = "sdk_version = \"1.0.0\"\nabi_major = 1";
        let header = "[media.linux-x64.ffmpeg]";
        let filename = "filename = \"aoidos-sdk-ffmpeg-linux-x64.tar.gz\"";
        let digest = format!("sha256 = \"{}\"", "a".repeat(64));
        let valid = format!("{root}\n{header}\n{filename}\n{digest}");
        let spaced = "[ media . linux-x64 . ffmpeg ]";
        assert!(SdkLock::parse(&valid).is_ok());
        assert_eq!(
            SdkLock::parse(&valid.replace(header, spaced)).ok(),
            SdkLock::parse(&valid).ok()
        );
        for input in [
            valid.replace(header, "[[media.linux-x64.ffmpeg]]"),
            format!("{valid}\n{spaced}"),
            valid.replace(header, "[\"media\".linux-x64.ffmpeg]"),
            valid.replace(header, "[media.linux-x64.ffmpeg.extra]"),
            format!("{root}\nabi_major = 1"),
            format!("{valid}\n{header}"),
            format!("{valid}\n{filename}"),
            format!("{valid}\nsha256 = \"{}\"", "b".repeat(64)),
        ] {
            assert!(
                matches!(SdkLock::parse(&input), Err(MediaError::InvalidSdkLock(_))),
                "{input}"
            );
        }
    }

    #[test]
    fn sdk_lock_keeps_components_separate_and_normalizes_sha256() -> Result<(), MediaError> {
        let digest = "A".repeat(64);
        let valid = format!(
            r#"
            # aoidos-sdk 锁定清单
            sdk_version = "1.0.0"
            abi_major = 1

            [media.linux-x64.ffmpeg]
            filename = "aoidos-sdk-ffmpeg-linux-x64.tar.gz"
            sha256 = "{digest}"

            [media.linux-x64.media-bridge]
            filename = "aoidos-sdk-media-bridge-linux-x64.tar.gz"
            sha256 = "{digest}"

            [media.macos-arm64.libass]
            filename = "aoidos-sdk-libass-macos-arm64.tar.gz"
            sha256 = "{digest}"
            "#
        );
        let lock = SdkLock::parse(&valid)?;
        assert_eq!(
            lock.artifact_for(SdkTarget::LinuxX64, SdkPackage::Ffmpeg)
                .map(|a| a.sha256.clone()),
            Some("a".repeat(64))
        );
        assert_eq!(lock.sdk_version, "1.0.0");
        assert_eq!(lock.abi_major, SUPPORTED_SDK_ABI_MAJOR);
        assert_eq!(
            lock.artifact_for(SdkTarget::LinuxX64, SdkPackage::Ffmpeg)
                .map(|a| a.filename.as_str()),
            Some("aoidos-sdk-ffmpeg-linux-x64.tar.gz")
        );
        assert_eq!(
            lock.artifact_for(SdkTarget::LinuxX64, SdkPackage::MediaBridge)
                .map(|a| a.filename.as_str()),
            Some("aoidos-sdk-media-bridge-linux-x64.tar.gz")
        );
        assert!(
            lock.artifact_for(SdkTarget::LinuxX64, SdkPackage::LibAss)
                .is_none()
        );
        assert!(
            lock.artifact_for(SdkTarget::WinX64, SdkPackage::Ffmpeg)
                .is_none()
        );
        assert_eq!(
            lock.artifacts_for(SdkTarget::LinuxX64).count(),
            2,
            "应保留同一目标平台的多个组件条目"
        );
        assert_eq!(
            SdkPackage::MediaBridge.archive_filename(SdkTarget::WinX64),
            "aoidos-sdk-media-bridge-win-x64.zip"
        );

        Ok(())
    }

    #[test]
    fn sdk_lock_preserves_abi_and_component_error_variants() {
        let digest = "a".repeat(64);
        let wrong_abi = "sdk_version = \"0.2.0\"\nabi_major = 2\n";
        assert!(matches!(
            SdkLock::parse(wrong_abi),
            Err(MediaError::AbiMismatch {
                expected: 1,
                found: 2
            })
        ));

        let unsupported_target = format!(
            "sdk_version = \"1.0.0\"\nabi_major = 1\n[media.macos-x64.ffmpeg]\nfilename = \"x\"\nsha256 = \"{digest}\"\n"
        );
        assert!(matches!(
            SdkLock::parse(&unsupported_target),
            Err(MediaError::UnsupportedTarget(_))
        ));

        let unsupported_package = format!(
            "sdk_version = \"1.0.0\"\nabi_major = 1\n[media.linux-x64.unknown]\nfilename = \"x\"\nsha256 = \"{digest}\"\n"
        );
        assert!(matches!(
            SdkLock::parse(&unsupported_package),
            Err(MediaError::UnsupportedPackage(_))
        ));
    }

    #[test]
    fn other_sections_cannot_override_sdk_identity() -> Result<(), MediaError> {
        let digest = "a".repeat(64);
        let with_other_section = format!(
            r#"
            sdk_version = "1.0.0"
            abi_major = 1

            [asr.linux-x64]
            sdk_version = "9.9.9"
            abi_major = 99
            filename = "aoidos-sdk-asr-worker-linux-x64.tar.gz"
            sha256 = "{digest}"
            "#
        );
        let parsed = SdkLock::parse(&with_other_section)?;
        assert_eq!(parsed.sdk_version, "1.0.0");
        assert_eq!(parsed.abi_major, 1);

        Ok(())
    }

    #[test]
    fn sdk_lock_rejects_empty_names_and_legacy_archives() {
        let digest = "a".repeat(64);
        let empty_filename = format!(
            "sdk_version = \"1.0.0\"\nabi_major = 1\n[media.linux-x64.ffmpeg]\nfilename = \"\"\nsha256 = \"{digest}\"\n"
        );
        assert!(matches!(
            SdkLock::parse(&empty_filename),
            Err(MediaError::InvalidSdkLock(_))
        ));

        // 组件归档名必须与目标平台和扩展名匹配，避免误锁旧组合包或其他平台产物。
        let wrong_filename = format!(
            "sdk_version = \"1.0.0\"\nabi_major = 1\n[media.linux-x64.ffmpeg]\nfilename = \"aoidos-sdk-media-linux-x64.tar.gz\"\nsha256 = \"{digest}\"\n"
        );
        assert!(matches!(
            SdkLock::parse(&wrong_filename),
            Err(MediaError::InvalidSdkLock(_))
        ));

        let missing_package = format!(
            "sdk_version = \"1.0.0\"\nabi_major = 1\n[media.linux-x64]\nfilename = \"aoidos-sdk-media-linux-x64.tar.gz\"\nsha256 = \"{digest}\"\n"
        );
        assert!(matches!(
            SdkLock::parse(&missing_package),
            Err(MediaError::InvalidSdkLock(_))
        ));
    }

    #[test]
    fn sdk_runtime_layout_resolves_platform_library_names() {
        let linux = SdkRuntimeLayout::new(Path::new("/opt/sdk"), HostOs::Linux);
        assert_eq!(linux.shared_library_filename("avcodec"), "libavcodec.so");
        assert_eq!(linux.shared_library_filename("ass"), "libass.so");

        let macos = SdkRuntimeLayout::new(Path::new("/opt/sdk"), HostOs::Macos);
        assert_eq!(macos.shared_library_filename("ass"), "libass.dylib");

        let win = SdkRuntimeLayout::new(Path::new("C:/sdk"), HostOs::Windows);
        assert_eq!(win.shared_library_filename("avformat"), "avformat-61.dll");
        assert_eq!(win.shared_library_filename("ass"), "ass-9.dll");
        assert_eq!(win.shared_library_filename("fribidi"), "fribidi-0.dll");
        assert_eq!(
            win.shared_library_filename("aoidos_ffmpeg_bridge"),
            "aoidos_ffmpeg_bridge.dll"
        );
    }

    #[test]
    fn null_ass_renderer_tracks_canvas_and_returns_empty_slices() {
        let mut renderer = NullAssRenderer::new();
        assert_eq!(renderer.canvas_size(), None);
        assert!(!renderer.has_track());
        assert!(matches!(
            renderer.load_track(b""),
            Err(MediaError::SubtitleRenderFailed(_))
        ));
        assert!(!renderer.has_track());
        assert!(
            renderer
                .set_canvas_size(AssCanvasSize {
                    width: 1920,
                    height: 1080
                })
                .is_ok()
        );
        assert!(renderer.load_track(b"[Script Info]\nTitle: demo\n").is_ok());
        assert!(renderer.has_track());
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
        assert_eq!(
            renderer.canvas_size(),
            Some(AssCanvasSize {
                width: 1920,
                height: 1080
            })
        );
        assert!(matches!(
            renderer.set_canvas_size(AssCanvasSize {
                width: 1920,
                height: 0
            }),
            Err(MediaError::UnsupportedFormat(_))
        ));
    }

    #[test]
    #[cfg(not(all(feature = "native-ffmpeg", feature = "native-libass")))]
    fn native_handles_report_library_not_found_without_native_features() {
        #[cfg(not(feature = "native-libass"))]
        assert!(matches!(
            LibAssRenderer::new(AssCanvasSize {
                width: 0,
                height: 1
            }),
            Err(MediaError::UnsupportedFormat(_))
        ));
        #[cfg(not(feature = "native-libass"))]
        assert!(matches!(
            LibAssRenderer::new(AssCanvasSize {
                width: 1,
                height: 0
            }),
            Err(MediaError::UnsupportedFormat(_))
        ));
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
