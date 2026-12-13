//! 验证 SDK v1.0.0 的公共时间原点、定位与音视频独立片尾行为。
//!
//! 将 `AOIDOS_AV1_FIXTURE_DIR` 指向 SDK 仓库的 `media-bridge/tests/fixtures`，
//! 并按 `native_av1` 测试的说明配置 v1.0.0 组件化媒体前缀。

#![cfg(all(feature = "native-ffmpeg", not(miri)))]

use std::path::PathBuf;

use aoidos_media::{DemuxRole, FfmpegDecoder, HwAccelPolicy, MediaDecoder, Pts};

fn fixture_path(name: &str) -> Result<PathBuf, Box<dyn std::error::Error>> {
    let fixtures = std::env::var_os("AOIDOS_AV1_FIXTURE_DIR")
        .map(PathBuf::from)
        .ok_or("请将 AOIDOS_AV1_FIXTURE_DIR 指向 SDK 的 media-bridge/tests/fixtures")?;
    Ok(fixtures.join(name))
}

fn open_fixture(name: &str) -> Result<FfmpegDecoder, Box<dyn std::error::Error>> {
    Ok(FfmpegDecoder::open(
        &fixture_path(name)?,
        DemuxRole::Playback,
        HwAccelPolicy::software_only(),
    )?)
}

#[test]
#[ignore = "需要 aoidos-sdk v1.0.0 或更新的组件化原生媒体库及时间线样片"]
fn ai_prefetch_role_never_returns_video_frames() -> Result<(), Box<dyn std::error::Error>> {
    let mut decoder = FfmpegDecoder::open(
        &fixture_path("offset-timeline.ts")?,
        DemuxRole::AiPrefetch,
        HwAccelPolicy::software_only(),
    )?;
    assert_eq!(decoder.role(), DemuxRole::AiPrefetch);
    assert!(decoder.next_video_frame()?.is_none());
    assert!(decoder.next_audio_chunk()?.is_some());
    assert!(decoder.next_video_frame()?.is_none());
    Ok(())
}

#[test]
#[ignore = "需要 aoidos-sdk v1.0.0 或更新的组件化原生媒体库及时间线样片"]
fn normalizes_offset_timeline_and_seeks_relative_to_media_start()
-> Result<(), Box<dyn std::error::Error>> {
    let mut decoder = open_fixture("offset-timeline.ts")?;
    let duration = decoder
        .info()
        .duration
        .ok_or("offset-timeline.ts 缺少容器时长")?;
    assert!(
        (3_000..=3_100).contains(&duration.as_millis()),
        "偏移时间线时长异常：{duration:?}"
    );

    let audio = decoder
        .next_audio_chunk()?
        .ok_or("offset-timeline.ts 缺少音频首块")?;
    assert!(
        audio.pts.as_micros().abs() <= 50_000,
        "音频首块未归一化到容器起点：{:?}",
        audio.pts
    );
    assert_eq!(audio.sample_rate, 48_000);

    let video = decoder
        .next_video_frame()?
        .ok_or("offset-timeline.ts 缺少视频首帧")?;
    assert!(
        (0..=50_000).contains(&video.pts.as_micros()),
        "视频首帧未归一化到容器起点：{:?}",
        video.pts
    );
    let relative_offset = video.pts.as_micros() - audio.pts.as_micros();
    assert!(
        (10_000..=40_000).contains(&relative_offset),
        "音视频相对时间差异常：{relative_offset} µs"
    );

    decoder.seek(Pts::from_millis(1_000))?;
    let frame = decoder
        .next_video_frame()?
        .ok_or("offset-timeline.ts 定位后缺少视频帧")?;
    assert!(
        (900_000..=1_300_000).contains(&frame.pts.as_micros()),
        "定位结果未使用公共时间原点：{:?}",
        frame.pts
    );
    Ok(())
}

fn drain_video(decoder: &mut FfmpegDecoder) -> Result<usize, Box<dyn std::error::Error>> {
    let mut count = 0;
    while decoder.next_video_frame()?.is_some() {
        count += 1;
    }
    Ok(count)
}

fn drain_audio(decoder: &mut FfmpegDecoder) -> Result<(usize, usize), Box<dyn std::error::Error>> {
    let mut chunks = 0;
    let mut samples = 0;
    while let Some(chunk) = decoder.next_audio_chunk()? {
        let channels = usize::from(chunk.channels);
        if channels == 0 {
            return Err("音频块声道数为 0".into());
        }
        chunks += 1;
        samples += chunk.samples.len() / channels;
    }
    Ok((chunks, samples))
}

#[test]
#[ignore = "需要 aoidos-sdk v1.0.0 或更新的组件化原生媒体库及独立游标样片"]
fn preserves_long_track_after_other_track_eof() -> Result<(), Box<dyn std::error::Error>> {
    let mut video_first = open_fixture("independent-cursors.ts")?;
    let videos = drain_video(&mut video_first)?;
    let (chunks, samples) = drain_audio(&mut video_first)?;

    let mut audio_first = open_fixture("independent-cursors.ts")?;
    let (reverse_chunks, reverse_samples) = drain_audio(&mut audio_first)?;
    let reverse_videos = drain_video(&mut audio_first)?;

    assert_eq!(videos, 800, "视频先读完时视频帧数不完整");
    assert_eq!(chunks, 1_501, "视频先读完时音频块数不完整");
    assert_eq!(reverse_videos, videos, "音频先读完时视频帧数不完整");
    assert_eq!(reverse_chunks, chunks, "音频先读完时音频块数不完整");
    assert_eq!(reverse_samples, samples, "读取顺序改变了 PCM 样本总数");
    Ok(())
}
