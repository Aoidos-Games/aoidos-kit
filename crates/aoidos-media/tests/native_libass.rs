//! 使用 SDK v1.0.0 的 ISC `libass` 组件验证安全字幕渲染入口。
//!
//! 将 `AOIDOS_SDK_DIR` 指向由 `libass`、`harfbuzz`、`freetype` 与 `fribidi`
//! 组件归档组装的前缀，并配置平台动态库搜索路径。Linux x64 还需要系统
//! `libfontconfig1` 运行时及至少一种可用字体。

#![cfg(all(feature = "native-libass", not(miri)))]

use aoidos_media::{AssCanvasSize, AssRenderer, LibAssRenderer, Pts};

const ASS_SCRIPT: &[u8] = br#"
[Script Info]
ScriptType: v4.00+
PlayResX: 640
PlayResY: 360

[V4+ Styles]
Format: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding
Style: Default,Arial,48,&H00FFFFFF,&H000000FF,&H00000000,&H00000000,0,0,0,0,100,100,0,0,1,2,0,2,10,10,10,1

[Events]
Format: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text
Dialogue: 0,0:00:00.00,0:00:01.00,Default,,0,0,0,,Hello
"#;

#[test]
#[ignore = "需要 aoidos-sdk v1.0.0 或更新的组件化 libass 动态库"]
fn renders_ass_script_into_owned_rgba_slices() -> Result<(), Box<dyn std::error::Error>> {
    let mut renderer = LibAssRenderer::new(AssCanvasSize {
        width: 640,
        height: 360,
    })?;
    renderer.load_track(ASS_SCRIPT)?;
    let slices = renderer.render_frame(Pts::from_millis(500))?;
    assert!(!slices.is_empty(), "libass 未返回字幕位图切片");
    let mut visible_pixels = 0;
    let mut white_pixels = 0;
    for slice in slices {
        assert!(slice.width > 0 && slice.height > 0);
        assert_eq!(slice.rgba.len(), slice.stride * slice.height as usize);
        for pixel in slice.rgba.as_chunks::<4>().0 {
            if pixel[3] != 0 {
                visible_pixels += 1;
                if pixel[..3] == [255, 255, 255] {
                    white_pixels += 1;
                }
            }
        }
    }
    assert!(visible_pixels > 0, "字幕位图全部透明");
    assert!(white_pixels > 0, "字幕位图缺少白色文字像素");
    assert!(
        renderer.render_frame(Pts::from_millis(1_500))?.is_empty(),
        "字幕事件结束后仍返回位图"
    );
    Ok(())
}
