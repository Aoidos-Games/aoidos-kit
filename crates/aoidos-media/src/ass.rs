//! ASS/SSA 特效字幕安全光栅化抽象（`AssRenderer`）。
//!
//! - 启用 `native-libass` feature 时，[`LibAssRenderer`] 通过 `ffi::libass` 薄 `extern "C"` 绑定
//!   动态调用 `aoidos-sdk` 提供的 ISC `libass`，并将 `ASS_Image` 链表转换为安全拥有的
//!   [`RgbaBitmapSlice`] 列表供 `wgpu` 纹理叠加。
//! - 未启用 `native-libass` 时，[`LibAssRenderer::new`] 返回 [`MediaError::LibraryNotFound`]，
//!   上层播放器可按契约自动降级为 Slint 纯文本字幕叠层。

use crate::types::{MediaError, Pts, RgbaBitmapSlice};

/// ASS 字幕渲染目标画布尺寸（像素）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AssCanvasSize {
    pub width: u32,
    pub height: u32,
}

impl AssCanvasSize {
    fn validate(self) -> Result<(), MediaError> {
        if self.width == 0 || self.height == 0 {
            return Err(MediaError::UnsupportedFormat(
                "ASS 渲染画布宽高必须大于 0".into(),
            ));
        }
        Ok(())
    }
}

/// 跨后端 ASS/SSA 字幕光栅化接口。
pub trait AssRenderer {
    /// 更新渲染目标画布分辨率（通常跟随视频分辨率或窗口逻辑尺寸）。
    fn set_canvas_size(&mut self, size: AssCanvasSize) -> Result<(), MediaError>;

    /// 加载完整的 ASS/SSA 脚本字节流（UTF-8）。
    fn load_track(&mut self, ass_script: &[u8]) -> Result<(), MediaError>;

    /// 渲染指定展示时间戳对应的特效字幕，返回带屏幕坐标的 RGBA8 位图切片。
    fn render_frame(&mut self, pts: Pts) -> Result<Vec<RgbaBitmapSlice>, MediaError>;
}

/// 空实现光栅化器（适用于单元测试与无头环境）。
#[derive(Debug, Default)]
pub struct NullAssRenderer {
    canvas: Option<AssCanvasSize>,
    has_track: bool,
}

impl NullAssRenderer {
    /// 创建空光栅化器。
    #[must_use]
    pub const fn new() -> Self {
        Self {
            canvas: None,
            has_track: false,
        }
    }

    /// 返回是否已加载字幕轨。
    #[must_use]
    pub const fn has_track(&self) -> bool {
        self.has_track
    }

    /// 返回当前画布尺寸。
    #[must_use]
    pub const fn canvas_size(&self) -> Option<AssCanvasSize> {
        self.canvas
    }
}

impl AssRenderer for NullAssRenderer {
    fn set_canvas_size(&mut self, size: AssCanvasSize) -> Result<(), MediaError> {
        size.validate()?;
        self.canvas = Some(size);
        Ok(())
    }

    fn load_track(&mut self, ass_script: &[u8]) -> Result<(), MediaError> {
        if ass_script.is_empty() {
            return Err(MediaError::SubtitleRenderFailed("ASS 脚本内容为空".into()));
        }
        self.has_track = true;
        Ok(())
    }

    fn render_frame(&mut self, _pts: Pts) -> Result<Vec<RgbaBitmapSlice>, MediaError> {
        Ok(Vec::new())
    }
}

/// 基于 `aoidos-sdk` ISC `libass` 动态库的安全光栅化封装。
pub struct LibAssRenderer {
    #[cfg(feature = "native-libass")]
    inner: crate::ffi::libass::LibAssHandle,
    #[cfg(not(feature = "native-libass"))]
    _canvas: AssCanvasSize,
}

impl std::fmt::Debug for LibAssRenderer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LibAssRenderer").finish_non_exhaustive()
    }
}

impl LibAssRenderer {
    /// 初始化 `libass` 库与渲染器上下文，并设置初始画布尺寸。
    pub fn new(size: AssCanvasSize) -> Result<Self, MediaError> {
        size.validate()?;
        #[cfg(feature = "native-libass")]
        {
            let inner = crate::ffi::libass::LibAssHandle::new(size.width, size.height)?;
            Ok(Self { inner })
        }
        #[cfg(not(feature = "native-libass"))]
        {
            let _ = size;
            Err(MediaError::LibraryNotFound(
                "未启用 aoidos-media/native-libass feature，无法加载 libass 动态库".into(),
            ))
        }
    }
}

impl AssRenderer for LibAssRenderer {
    fn set_canvas_size(&mut self, size: AssCanvasSize) -> Result<(), MediaError> {
        size.validate()?;
        #[cfg(feature = "native-libass")]
        {
            self.inner.set_frame_size(size.width, size.height)
        }
        #[cfg(not(feature = "native-libass"))]
        {
            self._canvas = size;
            Err(MediaError::LibraryNotFound(
                "未启用 aoidos-media/native-libass feature".into(),
            ))
        }
    }

    fn load_track(&mut self, ass_script: &[u8]) -> Result<(), MediaError> {
        if ass_script.is_empty() {
            return Err(MediaError::SubtitleRenderFailed("ASS 脚本内容为空".into()));
        }
        #[cfg(feature = "native-libass")]
        {
            self.inner.load_track(ass_script)
        }
        #[cfg(not(feature = "native-libass"))]
        {
            Err(MediaError::LibraryNotFound(
                "未启用 aoidos-media/native-libass feature".into(),
            ))
        }
    }

    fn render_frame(&mut self, pts: Pts) -> Result<Vec<RgbaBitmapSlice>, MediaError> {
        #[cfg(feature = "native-libass")]
        {
            self.inner.render_frame(pts)
        }
        #[cfg(not(feature = "native-libass"))]
        {
            let _ = pts;
            Err(MediaError::LibraryNotFound(
                "未启用 aoidos-media/native-libass feature".into(),
            ))
        }
    }
}
