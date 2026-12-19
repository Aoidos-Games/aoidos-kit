//! 跨平台基础抽象：宿主信息、可移植相对路径、文件系统边界与权限、进程执行、换行规范化、系统标准目录，以及可选原生 OS 原语。
//!
//! 通用平台原语直接复用 `yuki-platform`，本 crate 仅保留 Aoidos 现有契约所需的
//! 标准目录解析、可移植相对路径、换行规范化及文件系统辅助封装。

#[cfg(all(feature = "crash-reporting", any(unix, windows)))]
pub use yuki_platform::crash;
pub mod dirs;
#[cfg(feature = "file-publication")]
pub use yuki_platform::file_publication;
pub mod fs;
pub use yuki_platform::host;
pub mod path;
pub use yuki_platform::process;
#[cfg(feature = "sdk-discovery")]
pub use yuki_platform::sdk;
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
