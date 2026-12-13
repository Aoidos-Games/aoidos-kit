# 009 — 工程命令行为与工作区覆盖率

- 状态：`done`
- 依赖：008

## 目标与范围

以[任务 008](008-workspace-health.md) 的默认 feature 基线为起点，优先验证两个工程包的可观察行为，使[工作区行覆盖率](../standards/testing.md)超过 85%。本次验收限本地 macOS arm64。

## 设计与实施

- 按[工程命令契约](../architecture/xtask.md)在临时 Git 仓库、独立进程和隔离工具目录中测试选包、命令调度、退出状态、缓存和 hook 安装。诊断命令用替身记录参数，避免递归启动全套验证。
- 修复相对路径中连续上级目录的处理，用 Cargo 入口识别外置目标及其反向依赖。未知 feature 测试包报错，工具安装缺少可执行文件时保留原缓存。无效行计数不覆盖上次摘要。
- 补测几何、目录、进程、媒体时间与 [SDK 锁文件](../architecture/media.md)边界。锁文件拒绝表与键冲突及不支持的字符串写法。未新增依赖或修改公开函数签名。

## 验收与验证

- [x] 正常路径可执行，拒绝路径有可观察的错误，既有配置和有效缓存受保护。
- [x] 对检出路径包含 `tests`、根目录外置目标和独立测试文件验证归属。覆盖率按包内路径过滤，含内联测试，排除独立测试和构建脚本。

| 环境或命令 | 预期 | 实际结果 |
| --- | --- | --- |
| `cargo quality` | 格式、分层、Clippy、测试、hook 构建通过 | 默认 113 项通过，其中两个工程包集成测试 19 项。平台与工程库全 feature 单测分别通过 33、32 项 |
| `cargo coverage` | 工作区超过 85% | 2183/3160（69.1%）→ 3059/3294（92.9%）。aoidos-xtask 从 58.7% 到 95.7%（1364/1425），xtask 从 26.4% 到 87.7%（178/203） |
| `cargo ub-check`、`cargo dependency-audit` | Miri 与依赖审计通过 | 76 项通过。审计通过，保留 Windows 依赖重复版本与未命中许可警告 |
| `actionlint`、Python scope 单测 | 工作流与选包逻辑有效 | 通过，Python 7 项 |
| SDK v1.0.0 macOS arm64 | 校验六个归档并启用全部媒体 feature | 单测 27 项和原生集成 5 项通过 |
| 兼容性复查 | 旧 SDK 用例、选包 CI 与本地规划保持有效 | 在临时消费包原样运行 HEAD 中拆分前的 SDK 锁文件测试通过。两个工程包的 CI 脚本 lint、test 通过，`cargo test-plan --base HEAD` 选中全部 5 包和 hook |

## 结果与剩余项

分领域检查后补齐锁文件名称冲突与覆盖率路径回归，终审发现共用入口漏算、外置入口同目录的第三方文件误计，修复并补测后复核通过。复跑质量检查、Miri、审计与覆盖率，表内采用最后一次结果。未运行真实 ASan、远端 CI、Linux 或 Windows。覆盖率仅作本地基线，原生测试单独执行。

### Windows 崩溃日志回归

在独立子进程安装并核对系统登记的 SEH 过滤器，使用合成异常记录调用已核对的本模块回调。父进程核验日志异常码、子进程 PID、标准错误中的路径，子进程核验保留系统处置的返回值。仅修改测试，不触发真实 WER 对话框。macOS 复跑 `cargo quality` 通过，`cargo clippy --locked -p aoidos-platform --target x86_64-pc-windows-msvc --tests --features crash-reporting -- -D warnings` 通过，实际执行由 Windows CI 验证。
