use super::*;

#[test]
fn pts_handles_extreme_units_and_timestamp_rollovers() {
    assert_eq!(Pts::ZERO.as_micros(), 0);
    assert_eq!(Pts::from_millis(i64::MAX).as_micros(), i64::MAX);
    assert_eq!(Pts::from_millis(i64::MIN).as_micros(), i64::MIN);
    assert_eq!(Pts::from_micros(-1_999).as_millis(), -1);
    assert_eq!(
        Pts::from_micros(i64::MAX).to_duration(),
        Some(Duration::from_micros(i64::MAX as u64))
    );
    assert_eq!(Pts::from_micros(i64::MIN).to_duration(), None);
    assert_eq!(
        Pts::from_micros(60_001_009).to_srt_timestamp(),
        "00:01:00,001"
    );
    assert_eq!(
        Pts::from_micros(86_400_123_999).to_srt_timestamp(),
        "24:00:00,123"
    );
}

#[test]
fn empty_pcm_preserves_timestamp() -> Result<(), MediaError> {
    let empty = AudioPcmChunk {
        pts: Pts::from_micros(-42),
        sample_rate: 48_000,
        channels: 1,
        samples: Vec::new(),
    }
    .into_asr_pcm_16k_mono()?;
    assert_eq!(empty.sample_rate, 16_000);
    assert_eq!(empty.channels, 1);
    assert_eq!(empty.samples, []);
    assert_eq!(empty.pts, Pts::from_micros(-42));
    Ok(())
}

#[test]
fn audio_conversion_resamples_single_sample_and_multichannel_frames() -> Result<(), MediaError> {
    let single = AudioPcmChunk {
        pts: Pts::ZERO,
        sample_rate: 8_000,
        channels: 1,
        samples: vec![0.75],
    }
    .to_asr_pcm_16k_mono()?;
    assert_eq!(single.samples, [0.75, 0.75]);

    let stereo = AudioPcmChunk {
        pts: Pts::from_millis(12),
        sample_rate: 32_000,
        channels: 2,
        samples: vec![1.0, -1.0, 0.0, 0.5],
    }
    .into_asr_pcm_16k_mono()?;
    assert_eq!(stereo.samples, [0.0]);
    assert_eq!(stereo.pts, Pts::from_millis(12));

    let three_channel = AudioPcmChunk {
        pts: Pts::ZERO,
        sample_rate: 16_000,
        channels: 3,
        samples: vec![1.0, 0.0, -1.0, 0.2, 0.4, 0.6],
    }
    .to_asr_pcm_16k_mono()?;
    assert_eq!(three_channel.samples.len(), 2);
    assert!((three_channel.samples[0] - 0.0).abs() < 1e-6);
    assert!((three_channel.samples[1] - 0.4).abs() < 1e-6);

    // 44.1kHz 非整数倍重采样与极高比率下限 1 采样钳位。
    let cd_stereo = AudioPcmChunk {
        pts: Pts::ZERO,
        sample_rate: 44_100,
        channels: 2,
        samples: vec![0.2, 0.6, 0.4, 0.8, 0.6, 1.0, 0.8, 1.0, 1.0, 1.0],
    }
    .to_asr_pcm_16k_mono()?;
    assert_eq!(cd_stereo.samples.len(), 2);
    assert!((cd_stereo.samples[0] - 0.4).abs() < 1e-6);

    let clamped = AudioPcmChunk {
        pts: Pts::ZERO,
        sample_rate: 192_000,
        channels: 1,
        samples: vec![0.25],
    }
    .to_asr_pcm_16k_mono()?;
    assert_eq!(clamped.samples, [0.25]);
    Ok(())
}

#[test]
fn resampling_keeps_frame_positions_and_rounds_tail_length() -> Result<(), MediaError> {
    // 整数步长的尾帧按输出长度四舍五入。8 kHz 会反复使用同一对源帧。
    for (sample_rate, frames, expected) in [
        (32_000, 5, &[0.0, 0.25, 0.5][..]),
        (48_000, 7, &[0.0, 0.375]),
        (48_000, 8, &[0.0, 0.375, 0.75]),
        (96_000, 8, &[0.0]),
        (24_000, 6, &[0.0, 0.1875, 0.375, 0.5625]),
        (8_000, 3, &[0.0, 0.0625, 0.125, 0.1875, 0.25, 0.25]),
    ] {
        for channels in [1, 2, 4] {
            let chunk = AudioPcmChunk {
                pts: Pts::from_micros(1234),
                sample_rate,
                channels,
                samples: (0..frames)
                    .flat_map(|i| std::iter::repeat_n(i as f32 / 8.0, usize::from(channels)))
                    .collect(),
            };
            let converted = chunk.to_asr_pcm_16k_mono()?;
            assert_eq!(converted.samples, expected);
            assert_eq!(converted.pts, chunk.pts);
            assert_eq!(converted, chunk.into_asr_pcm_16k_mono()?);
        }
    }
    Ok(())
}

#[test]
fn integer_downsampling_keeps_zero_weight_interpolation_semantics() -> Result<(), MediaError> {
    let mono = AudioPcmChunk {
        pts: Pts::ZERO,
        sample_rate: 32_000,
        channels: 1,
        samples: vec![-0.0, 1.0, -0.0, -1.0, 0.5, f32::INFINITY, 0.5, f32::NAN],
    }
    .into_asr_pcm_16k_mono()?;
    assert_eq!(mono.samples[0].to_bits(), 0.0_f32.to_bits());
    assert_eq!(mono.samples[1].to_bits(), (-0.0_f32).to_bits());
    assert!(mono.samples[2].is_nan() && mono.samples[3].is_nan());

    // 有限样本在混音时也可能溢出，不能只检查各声道是否有限。
    let stereo = AudioPcmChunk {
        pts: Pts::ZERO,
        sample_rate: 32_000,
        channels: 2,
        samples: vec![0.5, 0.5, f32::MAX, f32::MAX],
    }
    .into_asr_pcm_16k_mono()?;
    assert!(stereo.samples[0].is_nan());
    Ok(())
}

#[test]
fn media_errors_expose_io_as_source_and_keep_variant_messages() {
    let io_error = MediaError::from(io::Error::new(io::ErrorKind::NotFound, "clip.mkv"));
    assert_eq!(io_error.to_string(), "媒体 I/O 错误：clip.mkv");
    assert_eq!(
        io_error.source().map(ToString::to_string).as_deref(),
        Some("clip.mkv")
    );

    let variants = [
        (MediaError::InvalidSdkLock("bad line".into()), "bad line"),
        (
            MediaError::AbiMismatch {
                expected: 1,
                found: 2,
            },
            "2",
        ),
        (
            MediaError::UnsupportedTarget("macos-x64".into()),
            "macos-x64",
        ),
        (MediaError::UnsupportedPackage("unknown".into()), "unknown"),
        (MediaError::LibraryNotFound("libass".into()), "libass"),
        (MediaError::DecodeFailed("truncated".into()), "truncated"),
        (MediaError::SubtitleRenderFailed("empty".into()), "empty"),
        (MediaError::UnsupportedFormat("planar".into()), "planar"),
    ];
    for (error, expected) in variants {
        assert!(error.to_string().contains(expected), "{error}");
        assert!(error.source().is_none());
    }
}

#[test]
fn policy_has_software_only_fallback_for_unknown_hosts() {
    assert_eq!(
        HwAccelPolicy::platform_default(HostOs::Other).fallback_order(),
        [HwAccelBackend::Software]
    );
}
