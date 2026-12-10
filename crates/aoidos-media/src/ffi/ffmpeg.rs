//! FFmpeg（精简 LGPL 动态库）极薄 `extern "C"` 绑定与 RAII 安全封装。

#![allow(unsafe_code)]

use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::path::Path;
use std::ptr::{self, NonNull};

use crate::types::MediaError;

#[repr(C)]
struct AvFormatContext {
    _private: [u8; 0],
}

unsafe extern "C" {
    fn avutil_license() -> *const c_char;
    fn avcodec_configuration() -> *const c_char;
    fn avformat_open_input(
        ps: *mut *mut AvFormatContext,
        url: *const c_char,
        fmt: *const c_void,
        options: *mut *mut c_void,
    ) -> c_int;
    fn avformat_find_stream_info(ic: *mut AvFormatContext, options: *mut *mut c_void) -> c_int;
    fn avformat_close_input(s: *mut *mut AvFormatContext);
    fn av_seek_frame(
        s: *mut AvFormatContext,
        stream_index: c_int,
        timestamp: i64,
        flags: c_int,
    ) -> c_int;
}

/// 运行期核验动态链接的 FFmpeg 严格为 LGPL 许可且无 GPL/nonfree 编译开关。
pub(crate) fn verify_lgpl_runtime() -> Result<(), MediaError> {
    // SAFETY: avutil_license 与 avcodec_configuration 返回静态以 NUL 结尾的 ASCII 字符串。
    let license = unsafe {
        let ptr = avutil_license();
        if ptr.is_null() {
            ""
        } else {
            CStr::from_ptr(ptr).to_str().unwrap_or("")
        }
    };
    let config = unsafe {
        let ptr = avcodec_configuration();
        if ptr.is_null() {
            ""
        } else {
            CStr::from_ptr(ptr).to_str().unwrap_or("")
        }
    };

    if !license.contains("LGPL") {
        return Err(MediaError::DecodeFailed(format!(
            "运行时 FFmpeg 未声明 LGPL 许可：{license}"
        )));
    }
    if config.contains("--enable-gpl") || config.contains("--enable-nonfree") {
        return Err(MediaError::DecodeFailed(format!(
            "运行时 FFmpeg 包含禁止的非 LGPL 开关：{config}"
        )));
    }
    Ok(())
}

/// 具备 RAII 释放保障的 `AVFormatContext` 句柄。
pub(crate) struct AvFormatContextHandle {
    raw: NonNull<AvFormatContext>,
}

impl AvFormatContextHandle {
    pub(crate) fn open(path: &Path) -> Result<Self, MediaError> {
        let path_str = path
            .to_str()
            .ok_or_else(|| MediaError::UnsupportedFormat("媒体文件路径不是合法 UTF-8".into()))?;
        let c_path = CString::new(path_str)
            .map_err(|_| MediaError::UnsupportedFormat("媒体文件路径包含 NUL 字节".into()))?;

        let mut ctx: *mut AvFormatContext = ptr::null_mut();
        // SAFETY: ctx 初始为空指针，c_path 为合法 NUL 结尾字符串；失败时 FFmpeg 保持 ctx 为空。
        let open_rc =
            unsafe { avformat_open_input(&mut ctx, c_path.as_ptr(), ptr::null(), ptr::null_mut()) };
        if open_rc < 0 {
            return Err(MediaError::DecodeFailed(format!(
                "avformat_open_input 打开失败（错误码 {open_rc}）"
            )));
        }

        let Some(raw) = NonNull::new(ctx) else {
            return Err(MediaError::DecodeFailed(
                "avformat_open_input 返回空上下文".into(),
            ));
        };

        // SAFETY: raw 有效，若探测失败立即关闭释放避免泄漏。
        let info_rc = unsafe { avformat_find_stream_info(raw.as_ptr(), ptr::null_mut()) };
        if info_rc < 0 {
            let mut to_close = raw.as_ptr();
            unsafe { avformat_close_input(&mut to_close) };
            return Err(MediaError::DecodeFailed(format!(
                "avformat_find_stream_info 探测失败（错误码 {info_rc}）"
            )));
        }

        Ok(Self { raw })
    }

    pub(crate) fn seek_micros(&mut self, micros: i64) -> Result<(), MediaError> {
        // AVSEEK_FLAG_BACKWARD = 1；stream_index = -1 时时间基为 AV_TIME_BASE（微秒）
        // SAFETY: raw 在 Self 存活期间有效。
        let rc = unsafe { av_seek_frame(self.raw.as_ptr(), -1, micros, 1) };
        if rc < 0 {
            return Err(MediaError::DecodeFailed(format!(
                "av_seek_frame 定位失败（错误码 {rc}）"
            )));
        }
        Ok(())
    }
}

impl Drop for AvFormatContextHandle {
    fn drop(&mut self) {
        let mut ptr = self.raw.as_ptr();
        // SAFETY: raw 由 avformat_open_input 分配且仅在 Drop 中释放一次。
        unsafe { avformat_close_input(&mut ptr) };
    }
}

// SAFETY: AvFormatContextHandle 独占底层解复用上下文，可跨线程移动所有权（不实现 Sync）。
unsafe impl Send for AvFormatContextHandle {}
