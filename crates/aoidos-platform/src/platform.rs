//! 跨平台基础抽象：宿主信息、可移植相对路径、文件系统边界与权限、进程执行、换行规范化与系统标准目录。
//!
//! 本 crate 仅依赖 Rust 标准库，屏蔽 Windows、macOS 与 Linux 在宿主标识、
//! 路径分隔符、Windows 保留设备名、符号链接边界、权限与进程启动、
//! 行尾格式和标准用户目录上的差异。

pub mod dirs;
pub mod fs;
pub mod host;
pub mod path;
pub mod process;
pub mod text;

pub use dirs::{config_dir, config_dir_for, data_dir, data_dir_for};
pub use fs::{
    ContainmentError, FileIdentity, canonical_directory, contained_path,
    create_dir_with_unix_mode, exists_without_following, file_identity, same_canonical_path,
    set_unix_mode,
};
pub use host::{
    HOST_ARCH, HOST_OS, HOST_OS_NAME, HOST_USES_MSVC_ABI, HostOs, executable_extension_matches,
    executable_name,
};
pub use path::{
    PortablePath, PortablePathError, display_portable_path, is_dos_device_name,
    is_windows_device_name,
};
pub use process::{exec_or_wait, forwarded_exit_code, spawn_background};
pub use text::normalize_line_endings;
