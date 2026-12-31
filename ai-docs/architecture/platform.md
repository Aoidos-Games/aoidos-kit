# 跨平台基础 `aoidos-platform`

`aoidos-platform` 是 L1 跨平台基础兼容与扩展库，保持零 `unsafe`（`unsafe_code = "forbid"`）。通用 OS、进程与可选原生原语已迁移至 `yuki-platform` 并直接重导出；本 crate 仅保留 Aoidos 现有契约所需的标准目录、可移植相对路径、换行规范化与文件系统边界/锁封装。

## 保留与重导出契约

| 模块 | 来源 | 公开 API / 契约要点 |
| --- | --- | --- |
| `host` | 重导出 `yuki_platform::host` | `HostOs`、`HOST_OS`、`HOST_ARCH`、`HOST_OS_NAME`、`HOST_USES_MSVC_ABI`、`executable_name`、`executable_extension_matches`。 |
| `process` | 重导出 `yuki_platform::process` | `spawn_background`、`forwarded_exit_code`、`exec_or_wait`、`run_with_timeout`。 |
| `path` | 本仓 + 重导出设备名校验 | `PortablePath`（已规范的相对路径校验后直接复制，其余输入按路径段折叠 `.` 与重复分隔符，拒绝绝对路径与 `..`）、`PortablePathError`、`display_portable_path`；`is_dos_device_name`、`is_windows_device_name` 重导出自 `yuki_platform`。 |
| `fs` | 本仓 + 重导出权限与身份 | `ContainmentError`、`FileLock`、`canonical_directory`、`contained_path`、`same_canonical_path`、`exists_without_following`、`remove_file_if_exists`、`remove_dir_all_if_exists`、`write_atomic_replace`；`FileIdentity`、`file_identity`、`set_unix_mode`、`create_dir_with_unix_mode` 重导出自 `yuki_platform`。 |
| `text` | 本仓 | `normalize_line_endings`：纯 LF 时返回 `Cow::Borrowed` 零分配；包含 `\r` 时按字节切片批量拷贝，避免逐字符 UTF-8 解码。 |
| `dirs` | 本仓 | `config_dir`、`data_dir`、`cache_dir` 与可注入查询的 `*_for` 版本。 |

## 可选原生 Feature（透传 `yuki-platform`，默认关闭）

| Feature | 透传目标与模块 |
| --- | --- |
| `file-publication` | `yuki-platform/file-publication` → `file_publication` |
| `crash-reporting` | `yuki-platform/crash-reporting` → `crash`（Unix/Windows） |
| `sdk-discovery` | `yuki-platform/sdk-discovery` → `sdk` |
