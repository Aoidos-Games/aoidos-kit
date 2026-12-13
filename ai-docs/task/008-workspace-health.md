# 008 — 锁文件校验与工作区验证

- 状态：`done`
- 依赖：006、007

## 目标与范围

修复 SDK 锁文件校验、覆盖率统计与验证名单漂移，补齐原生媒体、崩溃日志和原子落位失败路径。保留公开 Rust 签名，默认构建不需要原生 SDK。

## 设计与实施

- [媒体契约](../architecture/media.md)明确锁文件语法子集和 ABI 1 的探测范围。拒绝数组表、重复表或键，保留未知目标和组件的专用错误。角色编号在解码入口转换，FFI 不再引用上层类型。
- [工具链](../standards/toolchain.md)从 Cargo 元数据派生 Miri 和可选 feature 的执行目标。[覆盖率](../standards/testing.md)按入口及模块目录归属，纳入外置 hook，拒绝缺失行数，无可执行行单列。
- [原生媒体 CI](../standards/ci.md)独立校验 SDK 归档和运行样片。平台测试隔离安装进程，验证日志发布、信号回调和拒绝路径。以非空目录触发替换失败，确认原目标内容与目录项不变。

## 验收与验证

| 环境或命令 | 预期 | 实际结果 |
| --- | --- | --- |
| `cargo quality` | 格式、分层、Clippy、默认测试、可选 feature 与 hook 构建 | macOS arm64 通过，平台全 feature 28 项、工程库全 feature 16 项 |
| SDK v1.0.0 macOS arm64 | 六个归档校验通过，执行全部原生测试 | 10 项单测、5 项原生回归通过，含 AiPrefetch 音频可读及视频抑制 |
| `actionlint`、Python scope 测试 | 工作流与选包逻辑有效 | 通过，7 项 Python 测试 |
| `cargo ub-check`、`cargo dependency-audit` | Miri 与依赖审计通过 | 通过，审计仅有重复版本及许可白名单未命中警告 |
| `cargo coverage` | 默认 feature 实测并输出基准差值 | 2183/3160（69.1%），低于基准 15.9 个百分点，含内联测试 |

## 结果与剩余项

分领域检查后恢复表头空白兼容，并仅对需要宿主的崩溃测试禁用 Miri。终审后补齐包内 `#[path]` 模块、`src/build.rs` 与显式库类型归属，复跑质量检查、Miri 和覆盖率。

[PR #10](https://github.com/Aoidos-Games/aoidos-kit/pull/10) 合并后，[主分支 CI](https://github.com/Aoidos-Games/aoidos-kit/actions/runs/49124202009) 的三平台工作区测试、macOS 原生媒体、Miri 及静态检查与依赖审计全部通过。Windows 回归用合成异常记录验证 SEH 过滤器注册、日志和返回值，未触发真实系统崩溃。上表保留本任务的初始测量，后续覆盖率和跨平台修复见[任务 009](009-xtask-behavior-coverage.md)。
