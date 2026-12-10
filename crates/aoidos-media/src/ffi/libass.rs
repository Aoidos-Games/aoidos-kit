//! `libass`（ISC 动态库）极薄 `extern "C"` 绑定与 RAII 安全封装。

#![allow(unsafe_code)]

use std::ffi::{c_char, c_int, c_uchar};
use std::ptr::{self, NonNull};

use crate::types::{MediaError, Pts, RgbaBitmapSlice};

#[repr(C)]
struct AssLibrary {
    _private: [u8; 0],
}

#[repr(C)]
struct AssRendererRaw {
    _private: [u8; 0],
}

#[repr(C)]
struct AssTrack {
    _private: [u8; 0],
}

#[repr(C)]
struct AssImage {
    w: c_int,
    h: c_int,
    stride: c_int,
    bitmap: *mut c_uchar,
    color: u32,
    dst_x: c_int,
    dst_y: c_int,
    next: *mut AssImage,
    _type: c_int,
}

unsafe extern "C" {
    fn ass_library_init() -> *mut AssLibrary;
    fn ass_library_done(priv_: *mut AssLibrary);
    fn ass_renderer_init(library: *mut AssLibrary) -> *mut AssRendererRaw;
    fn ass_renderer_done(priv_: *mut AssRendererRaw);
    fn ass_set_frame_size(priv_: *mut AssRendererRaw, w: c_int, h: c_int);
    fn ass_set_fonts(
        priv_: *mut AssRendererRaw,
        default_font: *const c_char,
        default_family: *const c_char,
        dfp: c_int,
        config: *const c_char,
        update: c_int,
    );
    fn ass_read_memory(
        library: *mut AssLibrary,
        buf: *mut c_char,
        bufsize: usize,
        codepage: *mut c_char,
    ) -> *mut AssTrack;
    fn ass_free_track(track: *mut AssTrack);
    fn ass_render_frame(
        priv_: *mut AssRendererRaw,
        track: *mut AssTrack,
        now: i64,
        detect_change: *mut c_int,
    ) -> *mut AssImage;
}

/// 具备严格释放顺序（`track` -> `renderer` -> `library`）的 `libass` RAII 句柄。
pub(crate) struct LibAssHandle {
    track: Option<NonNull<AssTrack>>,
    renderer: NonNull<AssRendererRaw>,
    library: NonNull<AssLibrary>,
}

impl LibAssHandle {
    pub(crate) fn new(width: u32, height: u32) -> Result<Self, MediaError> {
        let w = c_int::try_from(width)
            .map_err(|_| MediaError::UnsupportedFormat("画布宽度超出 c_int 范围".into()))?;
        let h = c_int::try_from(height)
            .map_err(|_| MediaError::UnsupportedFormat("画布高度超出 c_int 范围".into()))?;

        // SAFETY: libass C 初始化函数返回空指针时按错误处理，且在 Drop 中按逆序释放。
        let library = NonNull::new(unsafe { ass_library_init() }).ok_or_else(|| {
            MediaError::SubtitleRenderFailed("ass_library_init 返回空指针".into())
        })?;

        // SAFETY: library 指针有效。
        let Some(renderer) = NonNull::new(unsafe { ass_renderer_init(library.as_ptr()) }) else {
            // SAFETY: 失败路径立即释放已创建的 library 避免泄漏。
            unsafe { ass_library_done(library.as_ptr()) };
            return Err(MediaError::SubtitleRenderFailed(
                "ass_renderer_init 返回空指针".into(),
            ));
        };

        // SAFETY: renderer 有效，使用系统默认字体提供者（dfp = 1: ASS_FONTPROVIDER_AUTODETECT）。
        unsafe {
            ass_set_frame_size(renderer.as_ptr(), w, h);
            ass_set_fonts(
                renderer.as_ptr(),
                ptr::null(),
                ptr::null(),
                1,
                ptr::null(),
                1,
            );
        }

        Ok(Self {
            track: None,
            renderer,
            library,
        })
    }

    pub(crate) fn set_frame_size(&mut self, width: u32, height: u32) -> Result<(), MediaError> {
        let w = c_int::try_from(width)
            .map_err(|_| MediaError::UnsupportedFormat("画布宽度超出 c_int 范围".into()))?;
        let h = c_int::try_from(height)
            .map_err(|_| MediaError::UnsupportedFormat("画布高度超出 c_int 范围".into()))?;
        // SAFETY: renderer 在 Self 存活期间始终有效。
        unsafe { ass_set_frame_size(self.renderer.as_ptr(), w, h) };
        Ok(())
    }

    pub(crate) fn load_track(&mut self, ass_script: &[u8]) -> Result<(), MediaError> {
        // SAFETY: library 有效；ass_read_memory 自动处理 UTF-8 BOM 且不修改输入缓冲区，
        // 仅因历史 C API 签名为 char* 而做指针转换。
        let track = NonNull::new(unsafe {
            ass_read_memory(
                self.library.as_ptr(),
                ass_script.as_ptr().cast::<c_char>().cast_mut(),
                ass_script.len(),
                ptr::null_mut(),
            )
        })
        .ok_or_else(|| {
            MediaError::SubtitleRenderFailed("ass_read_memory 解析 ASS 脚本失败".into())
        })?;

        if let Some(old) = self.track.replace(track) {
            // SAFETY: old track 由同一 library 分配且不再被引用。
            unsafe { ass_free_track(old.as_ptr()) };
        }
        Ok(())
    }

    pub(crate) fn render_frame(&mut self, pts: Pts) -> Result<Vec<RgbaBitmapSlice>, MediaError> {
        let Some(track) = self.track else {
            return Ok(Vec::new());
        };

        let mut detect_change: c_int = 0;
        // SAFETY: renderer 与 track 均由本对象持有且生命周期覆盖本次调用。
        let mut current = unsafe {
            ass_render_frame(
                self.renderer.as_ptr(),
                track.as_ptr(),
                pts.as_millis(),
                &mut detect_change,
            )
        };

        let mut slices = Vec::new();
        while !current.is_null() {
            // SAFETY: libass 返回的 ASS_Image 链表在下一次 ass_render_frame 调用前均有效。
            let img = unsafe { &*current };
            if img.w > 0 && img.h > 0 && img.stride >= img.w && !img.bitmap.is_null() {
                let width = img.w as u32;
                let height = img.h as u32;
                let src_stride = img.stride as usize;
                let dst_stride = (width as usize)
                    .checked_mul(4)
                    .ok_or_else(|| MediaError::SubtitleRenderFailed("ASS 位图行步长溢出".into()))?;
                let total_bytes = dst_stride.checked_mul(height as usize).ok_or_else(|| {
                    MediaError::SubtitleRenderFailed("ASS 位图缓冲区尺寸溢出".into())
                })?;

                // libass color 格式为 0xRRGGBBAA，其中 AA 为透明度（0=不透明，255=全透明）
                let r = ((img.color >> 24) & 0xFF) as u8;
                let g = ((img.color >> 16) & 0xFF) as u8;
                let b = ((img.color >> 8) & 0xFF) as u8;
                let color_alpha = 255_u32.saturating_sub(u32::from((img.color & 0xFF) as u8));

                let mut rgba = vec![0_u8; total_bytes];
                for row in 0..(height as usize) {
                    // SAFETY: bitmap 至少包含 height * stride 字节。
                    let src_row = unsafe {
                        std::slice::from_raw_parts(img.bitmap.add(row * src_stride), width as usize)
                    };
                    let dst_row = &mut rgba[row * dst_stride..(row + 1) * dst_stride];
                    for (col, &mask) in src_row.iter().enumerate() {
                        let a = ((u32::from(mask) * color_alpha) / 255) as u8;
                        let base = col * 4;
                        dst_row[base] = r;
                        dst_row[base + 1] = g;
                        dst_row[base + 2] = b;
                        dst_row[base + 3] = a;
                    }
                }

                slices.push(RgbaBitmapSlice {
                    x: img.dst_x,
                    y: img.dst_y,
                    width,
                    height,
                    stride: dst_stride,
                    rgba,
                });
            }
            current = img.next;
        }
        Ok(slices)
    }
}

impl Drop for LibAssHandle {
    fn drop(&mut self) {
        // SAFETY: 严格按 track -> renderer -> library 的逆序释放 libass 资源。
        unsafe {
            if let Some(track) = self.track.take() {
                ass_free_track(track.as_ptr());
            }
            ass_renderer_done(self.renderer.as_ptr());
            ass_library_done(self.library.as_ptr());
        }
    }
}

// SAFETY: LibAssHandle 独占底层 libass 实例，跨线程移动所有权安全（不实现 Sync）。
unsafe impl Send for LibAssHandle {}
