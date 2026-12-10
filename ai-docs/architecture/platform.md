# 跨平台基础 `aoidos-platform`

`aoidos-platform` 是纯标准库、零外部依赖的 L1 跨平台基础库，用于消除 Windows、macOS 与 Linux 在宿主标识、路径分隔符、Windows 保留设备名、符号链接边界、文件权限与进程启动、文本换行与系统标准目录上的差异。

## 模块契约

| 模块 | 公开 API | 契约要点 |
| --- | --- | --- |
| `host` | `HostOs`、`HOST_OS`、`HOST_ARCH`、`HOST_OS_NAME`、`HOST_USES_MSVC_ABI`、`executable_name`、`executable_extension_matches` | 统一当前编译单元的宿主操作系统、架构、MSVC ABI 标识以及跨平台可执行文件名/后缀规则。 |
| `path` | `PortablePath`、`PortablePathError`、`display_portable_path`、`is_dos_device_name`、`is_windows_device_name` | 逻辑相对路径强制使用 `/` 分隔；拒绝 `\`、`:`、控制字符、绝对前缀、`..`、非 UTF-8 或空路径；提供 Windows 传统与扩展保留设备名（`CON`、`COM¹`、`CONIN$` 等）校验。 |
| `fs` | `ContainmentError`、`FileIdentity`、`canonical_directory`、`contained_path`、`same_canonical_path`、`exists_without_following`、`file_identity`、`set_unix_mode`、`create_dir_with_unix_mode` | 通过规范化路径校验目录身份与根目录包含边界，阻止符号链接逃逸；提供 Unix 文件身份（dev/inode）与权限设置/目录创建（非 Unix 平台安全退回默认行为）。 |
| `process` | `spawn_background`、`forwarded_exit_code`、`exec_or_wait` | 后台启动子进程（Windows 自动附带 `CREATE_NO_WINDOW` 避免控制台闪窗）、统一子进程退出码转换（含 Unix 信号 `128 + signal`）与 Unix `exec` / 非 Unix 等待执行。 |
| `text` | `normalize_line_endings` | 将 `\r\n` 与孤立 `\r` 统一规范化为 `\n`；输入为纯 LF 时返回 `Cow::Borrowed` 零分配。 |
| `dirs` | `config_dir`、`data_dir`、`config_dir_for`、`data_dir_for` | 按三平台规范解析应用配置与数据目录（Windows `%APPDATA%` / `%LOCALAPPDATA%`，macOS `~/Library/Application Support`，Linux `XDG_CONFIG_HOME` / `XDG_DATA_HOME` 回退 `~/.config` / `~/.local/share`）；提供纯内存可注入查询函数以支持确定性单测与 Miri。 |

后续若出现原子无覆盖发布（`renameat_with` / `MoveFileExW`）或原生崩溃捕获等需可选平台 FFI 依赖的能力，以独立 feature 按需评估，不影响默认零依赖与 `unsafe_code = "forbid"` 基线。
