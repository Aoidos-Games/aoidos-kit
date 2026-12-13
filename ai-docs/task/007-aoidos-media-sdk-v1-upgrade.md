# 007 — `aoidos-media` 对接 `aoidos-sdk` v1.0.0

- 状态：`done`
- 依赖：[005 `aoidos-media` 纯 C FFI 隔离](005-aoidos-media-ffi-boundary.md)
- 上游：[aoidos-sdk v1.0.0](https://github.com/Aoidos-Games/aoidos-sdk/releases/tag/v1.0.0)，源码标签 `b2fa0e5184f52c59ce43057269cc22ff520ea9ee`

## 目标与范围

将 `aoidos-media` 从 SDK v0.1.x 的组合媒体包迁移到 v1.0.0 的组件化发布，保持 C99 桥 ABI 1，并同步锁定清单、运行时前缀、测试与文档。

## 设计与实施

- 新增 `SdkPackage`，`sdk-lock.toml` 改为 `[media.<target>.<package>]` 表节，按组件记录文件名与 SHA-256，并校验归档名与目标平台/扩展名匹配。
- `SdkLock::artifact_for` / `artifacts_for` 替换单一组合包的 `media_for` 查询；公开 API 变更需要在消费仓迁移时同时更新锁定清单。
- `AOIDOS_SDK_DIR` 指向由 `ffmpeg`、`media-bridge`、`libass` 及其依赖包合并后的前缀；单个组件归档不再直接作为运行时根目录。
- 保持现有薄 `extern "C"` 绑定与安全 DTO，补充 SDK v1.0.0 公共时间原点、独立音视频 EOF 和 `libass` 原生回归。
- Windows 运行时 DLL 名称映射到 v1.0.0 实际带版本号文件名（如 `avformat-61.dll`、`ass-9.dll`）。
- 新增[媒体架构专题](../architecture/media.md)，同步 README、分层、依赖、CI 与任务索引。

## 验收与验证

- [x] C99 桥公开结构布局与 ABI 主版本保持兼容。
- [x] `sdk-lock.toml` 支持组件化产物，并拒绝旧组合包名、未知组件、未知目标与 ABI 不匹配。
- [x] 使用 v1.0.0 正式组件包在 macOS arm64 通过 AV1、偏移时间线、独立游标与 ASS 光栅化回归。
- [x] 全工作区格式、分层、Clippy、测试、Miri 与依赖审计通过。
- [x] 独立评审完成并修复发现。

| 环境或命令 | 预期 | 实际结果 |
| --- | --- | --- |
| `cargo check -p aoidos-media --all-features` | 两个原生 feature 的薄 FFI 模块零警告编译 | 通过 |
| `cargo test -p aoidos-media --all-features`（配置 v1.0.0 组件前缀） | 默认单测与原生测试编译通过 | 10/10 单测通过，4 个原生测试按 `ignored` 门控 |
| `native_av1`、`native_timeline`、`native_libass`（macOS arm64，正式 v1.0.0 组件） | AV1、Seek、EOF、公共时间原点、独立片尾与 ASS 渲染通过 | 4/4 通过 |
| Windows v1.0.0 组件归档 | DLL 名称与 `SdkRuntimeLayout` 映射一致 | 已核对 `avcodec-61` / `avformat-61` / `avutil-59` / `ass-9` / `fribidi-0` 等产物 |
| `cargo quality`、`cargo ub-check`、`cargo dependency-audit` | 全量质量门禁通过 | 全部通过；依赖审计仅有既有 duplicate/未使用许可白名单警告 |

独立只读评审首轮得分 92/100，无阻塞问题；补充 Linux Fontconfig 说明、相对时间差与可见像素断言、完整迁移清单及 Windows DLL 映射后，复核得分 100/100，未发现新问题。

## 验收结论

[PR #9](https://github.com/Aoidos-Games/aoidos-kit/pull/9) 已合入组件化迁移。[主分支原生作业](https://github.com/Aoidos-Games/aoidos-kit/actions/runs/49124202009/job/151112124606) 校验六个正式归档后，在 macOS arm64 通过 27 项单测与 5 项原生回归。Linux 和 Windows 的原生动态库运行未在该作业验证。

## 迁移说明

公开 API 对照：

| 旧 API | 新 API / 行为 |
| --- | --- |
| `media_artifacts: BTreeMap<SdkTarget, LockedArtifact>` | `media_artifacts: BTreeMap<SdkTarget, BTreeMap<SdkPackage, LockedArtifact>>` |
| `SdkLock::media_for(target)` | `SdkLock::artifact_for(target, package)` 或 `artifacts_for(target)` |
| 无组件错误 | 新增 `MediaError::UnsupportedPackage(String)`，穷举匹配需补分支 |
| 帧时间戳沿用容器原始时间基准 | v1.0.0 帧 `Pts` 与 `seek` 均改为相对容器起点，音视频保留相对偏移 |
| Windows DLL 使用无版本名 | `shared_library_filename` 返回 v1.0.0 实际带版本号名称 |

旧锁定项：

```toml
[media.linux-x64]
filename = "aoidos-sdk-media-linux-x64.tar.gz"
```

改为从同一 v1.0.0 Release 锁定 `ffmpeg` 与 `media-bridge` 两个组件；启用字幕时再追加 `libass`、`harfbuzz`、`freetype` 与 `fribidi`。解析器不会接受旧组合包文件名。

Linux x64 的 `native-libass` 还需要系统 `libfontconfig1` 与可用字体；SDK 组件归档不包含这两项。

## 下游影响

本次核对的 `aoidos-echo` 工作副本仍使用旧接口，其 `crates/xtask/src/fetch_sdk.rs` 使用 `SdkLock::media_for` 并按组合包解压。消费仓升级 Kit revision 时需同步改用 `artifact_for` / `artifacts_for`、组件化 `sdk-lock.toml` 与合并前缀布局；本任务不修改消费仓。
