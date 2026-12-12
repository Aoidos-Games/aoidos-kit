//! 跨平台基础抽象：宿主信息、可移植相对路径、文件系统边界与权限、进程执行、换行规范化、系统标准目录，以及可选原生 OS 原语。
//!
//! 默认构建（`default = []`）仅依赖 Rust 标准库且零 `unsafe`，屏蔽 Windows、macOS 与 Linux
//! 在宿主标识、路径分隔符、Windows 保留设备名、符号链接边界、原子替换写入、权限与进程启动、
//! 行尾格式和标准用户目录上的差异。可选 feature 按需提供原生无覆盖发布（`file-publication`）、
//! 进程崩溃日志（`crash-reporting`）与原生 SDK 发现（`sdk-discovery`）。

#[cfg(all(feature = "crash-reporting", any(unix, windows)))]
pub mod crash;
pub mod dirs;
#[cfg(feature = "file-publication")]
pub mod file_publication;
pub mod fs;
pub mod host;
pub mod path;
pub mod process;
#[cfg(feature = "sdk-discovery")]
pub mod sdk;
pub mod text;

pub use dirs::{cache_dir, cache_dir_for, config_dir, config_dir_for, data_dir, data_dir_for};
pub use fs::{
    ContainmentError, FileIdentity, FileLock, canonical_directory, contained_path,
    create_dir_with_unix_mode, exists_without_following, file_identity, remove_dir_all_if_exists,
    remove_file_if_exists, same_canonical_path, set_unix_mode, write_atomic_replace,
};
pub use host::{
    HOST_ARCH, HOST_OS, HOST_OS_NAME, HOST_USES_MSVC_ABI, HostOs, executable_extension_matches,
    executable_name,
};
pub use path::{
    PortablePath, PortablePathError, display_portable_path, is_dos_device_name,
    is_windows_device_name,
};
pub use process::{exec_or_wait, forwarded_exit_code, run_with_timeout, spawn_background};
pub use text::normalize_line_endings;
