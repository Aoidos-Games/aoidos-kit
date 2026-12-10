//! 原生纯 C FFI 隔离层（零 `cxx`，零编译期 `libclang` 依赖）。
//!
//! 所有 `unsafe` 代码严格收敛在本模块内部，对外仅暴露具备 RAII `Drop` 保障的安全句柄。

#[cfg(feature = "native-ffmpeg")]
pub(crate) mod ffmpeg;
#[cfg(feature = "native-libass")]
pub(crate) mod libass;
