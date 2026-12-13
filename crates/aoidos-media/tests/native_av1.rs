//! 通过安全解码入口验证 SDK 的 AV1 软件解码与 RGBA8 ABI。
//!
//! 将 `AOIDOS_AV1_FIXTURE_DIR` 指向 SDK 仓库的 `media-bridge/tests/fixtures` 后，
//! 将 `AOIDOS_SDK_DIR` 指向由 v1.0.0 `ffmpeg` 与 `media-bridge` 组件归档组装的前缀，
//! 或把 `AOIDOS_SDK_MEDIA_LIB_DIR` 直接指向该前缀的链接库目录，
//! 并通过平台的动态库搜索路径找到运行时库（Linux 为 `LD_LIBRARY_PATH`）。
//! 运行 `cargo test --locked -p aoidos-media --features native-ffmpeg --test native_av1 -- --ignored`。

#![cfg(all(feature = "native-ffmpeg", not(miri)))]

use std::path::PathBuf;

use aoidos_media::{
    DemuxRole, FfmpegDecoder, HwAccelBackend, HwAccelPolicy, MediaDecoder, PixelFormat, Pts,
};

#[test]
#[ignore = "需要 aoidos-sdk v1.0.0 或更新的组件化原生媒体库及 SDK AV1 样片"]
fn decodes_av1_in_software_and_seeks_after_eof() -> Result<(), Box<dyn std::error::Error>> {
    let fixtures = std::env::var_os("AOIDOS_AV1_FIXTURE_DIR")
        .map(PathBuf::from)
        .ok_or("请将 AOIDOS_AV1_FIXTURE_DIR 指向 SDK 的 media-bridge/tests/fixtures")?;
    for name in ["av1-8bit.mp4", "av1-10bit.mkv"] {
        let mut decoder = FfmpegDecoder::open(
            &fixtures.join(name),
            DemuxRole::Playback,
            HwAccelPolicy::software_only(),
        )?;
        let [video] = decoder.info().video_streams.as_slice() else {
            return Err(format!("{name}: 期望探测到一条 AV1 视频流").into());
        };
        assert_eq!(video.codec_name, "av1", "{name}");
        assert_eq!((video.width, video.height), (64, 48), "{name}");

        for initial_pts in [0, 1_000_000] {
            if initial_pts > 0 {
                decoder.seek(Pts::from_micros(initial_pts))?;
            }
            for micros in (initial_pts..2_000_000).step_by(250_000) {
                let frame = decoder
                    .next_video_frame()?
                    .ok_or_else(|| format!("{name}: 在 {micros} µs 处提前到达 EOF"))?;
                assert_eq!(frame.pts, Pts::from_micros(micros), "{name}");
                assert_eq!(frame.backend, HwAccelBackend::Software, "{name}");
                assert_eq!(frame.format, PixelFormat::Rgba8, "{name}");
                assert_eq!((frame.width, frame.height), (64, 48), "{name}");
                assert_eq!(frame.strides, [256], "{name}");
                let [rgba] = frame.planes.as_slice() else {
                    return Err(format!("{name}: 期望一个 RGBA8 平面").into());
                };
                assert_eq!(rgba.len(), 64 * 48 * 4, "{name}");
                assert!(
                    rgba.iter().step_by(4).any(|&red| red != 0),
                    "{name}: {micros} µs 的像素红色分量为空"
                );
            }
            assert!(decoder.next_video_frame()?.is_none(), "{name}: 缺少 EOF");
        }
    }
    Ok(())
}
