# 跨平台基础 `aoidos-platform`

`aoidos-platform` 是默认纯标准库、零外部依赖、零 `unsafe` 的 L1 跨平台基础库，用于消除 Windows、macOS 与 Linux 在宿主标识、路径分隔符、Windows 保留设备名、符号链接边界、原子替换写入、文件权限、进程超时与退出码、文本换行与系统标准目录上的差异；同时按可选 feature 提供原生 OS FFI 原语。

## 默认零依赖模块契约（`default = []`）

| 模块 | 公开 API | 契约要点 |
| --- | --- | --- |
| `host` | `HostOs`、`HOST_OS`、`HOST_ARCH`、`HOST_OS_NAME`、`HOST_USES_MSVC_ABI`、`executable_name`、`executable_extension_matches` | 统一当前编译单元的宿主操作系统、架构、MSVC ABI 标识以及跨平台可执行文件名/后缀规则。 |
| `path` | `PortablePath`（含 `file_name`、`parent`、`extension`、`starts_with_dir`、`has_windows_device_name`）、`PortablePathError`、`display_portable_path`、`is_dos_device_name`、`is_windows_device_name` | 逻辑相对路径强制使用 `/` 分隔；拒绝 `\`、`:`、控制字符、绝对前缀、`..`、非 UTF-8 或空路径；提供 Windows 传统与扩展保留设备名校验。 |
| `fs` | `ContainmentError`、`FileIdentity`、`FileLock`、`canonical_directory`、`contained_path`、`same_canonical_path`、`exists_without_following`、`file_identity`、`set_unix_mode`、`create_dir_with_unix_mode`、`remove_file_if_exists`、`remove_dir_all_if_exists`、`write_atomic_replace` | 校验目录身份与根目录包含边界（阻止符号链接逃逸）；提供 Unix 文件身份、权限设置、幂等清理与同目录临时文件原子覆盖写入，以及进程间文件互斥。 |
| `process` | `spawn_background`、`forwarded_exit_code`、`exec_or_wait`、`run_with_timeout` | 后台启动子进程（Windows `CREATE_NO_WINDOW`）、统一退出码转换（含 Unix 信号 `128 + signal`）、Unix `exec` / 非 Unix 等待，以及超时整树清理。 |
| `text` | `normalize_line_endings` | 将 `\r\n` 与孤立 `\r` 统一规范化为 `\n`；输入为纯 LF 时返回 `Cow::Borrowed` 零分配。 |
| `dirs` | `config_dir`、`data_dir`、`cache_dir`、`config_dir_for`、`data_dir_for`、`cache_dir_for` | 按三平台规范解析应用配置、数据与缓存目录；提供纯内存可注入查询函数以支持确定性单测与 Miri。 |

`FileLock::acquire` 通过操作系统锁定专用文件，并在销毁时显式解锁，避免并发启动的子进程因短暂继承文件描述符而延长锁的持有时间。若解锁失败，操作系统仍可在最后一个共享句柄关闭时释放锁。锁文件保留在原处，确保后续调用锁定同一个文件。

`run_with_timeout` 使用同一截止时间判断进程状态并限制轮询等待，超时后尝试清理子进程树。

## 可选原生 Feature（默认关闭）

| Feature | 模块与 API | 目标依赖与安全边界 |
| --- | --- | --- |
| `file-publication` | `file_publication::publish_without_replace` | Linux/macOS 使用 `rustix`（`renameat_with(NOREPLACE)` / 硬链接回退），Windows 使用 `windows-sys`（`MoveFileExW`）；原子发布且绝不覆盖已有目标。 |
| `crash-reporting` | `crash::install_crash_handler`、`crash::crash_log_path` | Unix 使用 `libc` 注册 POSIX 信号处理并输出回溯，Windows 注册 SEH 顶层过滤器并保留 WER 处置；手写 `unsafe` 严格收敛在模块内部。 |
| `sdk-discovery` | `sdk::msvc_environment`、`sdk::macos_sdk_path` | Windows 使用 `cc` 探测 MSVC Build Tools，macOS 调用 `xcrun` 定位 Apple SDK。 |
