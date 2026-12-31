# 015 — 同步 yuki-kit、统一可移植验证与优化路径和音频处理

- 状态：`implemented`
- 依赖：[014](014-yuki-kit-migration-and-optimization.md)

## 目标与范围

让产品仓能与本仓直接使用同一提交的 `yuki-platform` 和 `yuki-xtask`。保留公开 Rust 接口、媒体错误与 Ubuntu 安装入口。日常验证无需原生 SDK，原生链接与样片仍单独验证。

## 设计与实施

- 从 [yuki-kit](https://github.com/Yuki-Nagori/yuki-kit/commit/062d71e5af5fd088141829ed5a54e9a0571c85ff) 的 `crates/yuki-platform`、`crates/yuki-xtask` 和 `.github/actions` 复用 Apache-2.0 代码。根清单、锁文件和 Action 从 `91ad94673447dcf4463fb9b5e417443d4750df52` 同步到 `062d71e5af5fd088141829ed5a54e9a0571c85ff`。日常 Rust 1.101.0，MSRV 1.100，保留现有 feature。回退时一同回退这些固定点和调用方。
- [CI 缓存与版本](../standards/ci.md)统一委派给上游。保留供下游使用的 `linux-apt-install` 路径和输入，删除重复的 shell 下载逻辑。分组更新 Action，防止同一上游拆成多个升级 PR。
- [工作区策略](../architecture/xtask.md)与命令行分离。增量检查复用一次解析图，校验仓外路径，统一按可移植范围链接测试。全 feature 静态检查和原生验证保留。
- [平台路径](../architecture/platform.md)对规范输入省去重复拆装，纯 LF 文本走标准库查找，密集 CR 直接检查下一字节。文件系统测试复用上游 `Staging`。平台包继承统一 lint。
- [媒体类型](../architecture/media.md)与 PCM 实现分离。混音、插值与缓冲区交还各保留一套规则，整数步长跳过浮点位置计算，重叠区间复用混音结果。

## 验收与验证

- [x] 多个 Yuki 依赖解析至同一提交。测试检查工作流固定版本、缓存交接和成功条件。PR 仅读缓存。Ubuntu 接口仍接收 `packages`。
- [x] 无效路径、控制字符、音频零参数或未对齐输入仍被拒绝。覆盖混音溢出、有符号零、尾帧舍入与目标格式缓冲区复用。
- [x] 仓外同名路径依赖被拒绝。测试规划覆盖纯文档、单包与全量回退。失败即停止后续测试。

| Windows x64 验证 | 结果 |
| --- | --- |
| `cargo quality`、`cargo verify-changed --base origin/main` | 均通过。工作区 62 项，另运行平台全 feature 17 项。沙箱不能创建可执行文件硬链接，首次嵌套调用报错 5。在正常硬链接环境离线复验通过。 |
| `cargo ub-check --isolated`、`cargo doc --locked --workspace --all-features --no-deps` | 完整 Miri 47 项通过，两个二进制构建通过。rustdoc 以 `-D warnings` 通过。 |
| `cargo dependency-audit`、全目标全 feature `cargo tree --duplicates` | 四项通过。6 项允许但未命中的许可证提示，未发现重复包。 |
| `cargo test --locked -p aoidos-media --all-features -- --include-ignored` | 核对 aoidos-sdk v1.0.0 清单与六个 win-x64 组件摘要，样片来自 `b2fa0e5184f52c59ce43057269cc22ff520ea9ee` 的 `media-bridge/tests/fixtures`。29 项单测与 5 项原生回归通过。 |
| `cargo coverage`、包含原生样片的补测 | 未配置 SDK 时链接缺少 `aoidos_ffmpeg_bridge.lib`。设置 SDK 和 DLL 路径后，默认 1573/2141 行（73.5%，低于 85% 参考值）。同一 `cargo-llvm-cov 0.9.1` 命令加 `-- --include-ignored`，同口径 1846/2141 行（86.2%）。Windows 不执行 Unix 的 shell 替身测试。 |
| `cargo +1.100.0 check --locked --workspace --all-targets --all-features` | 最低 Rust 版本检查通过。 |
| 工作流 | actionlint 1.17.1、PyYAML 解析、Action 输入和固定点核对通过。远端三平台结果由 PR 记录。 |

## 普通 CI 仅使用 Linux

按追加要求，常规 PR 与主分支推送的所有作业都在 Ubuntu 24.04 上执行。保留原生媒体测试，用同版 Linux 组件和现有样片运行，定期和手动完整诊断额外验证 macOS。依据 SDK v1.0.0 的 `manifest.json`（SHA-256 `f715870f217f687c4b75c3dc2098988bbe356f77f9ebf79d07b7d4580f4ea13a`）核对两平台 12 个归档名与摘要。Linux 6 个归档已下载并校验，WSL 链接检查识别出 ICU 74 和 VA-API 系统依赖。Ubuntu 按需安装缺失包。缓存键由平台及其清单内容共同决定，命中后仍执行测试。

补充验证包括工作流解析、普通与完整矩阵断言、两个清单各自变更时触发媒体验证、`cargo quality`、`cargo verify-changed --base origin/main` 和 actionlint。Linux 实际执行交由 GitHub 的 Ubuntu runner 核验。两名原分领域评审（`gpt-6.1-terra`，medium）复核新增 CI、测试和文档，指出完整原生矩阵需同时断言 Linux 和 macOS。已补足两个完整矩阵的断言。WSL Bash 验证脚本语法以及已安装、缺单库和缺全部依赖三种分支。原终审代理复核 31 个文件的完整差异，未发现阻塞问题。

## 性能对照

Windows x64，Ryzen 7 9700X，Rust 1.101.0 MSVC release。临时对照程序用同一编译器编译 `c873ef88fa177018340c0022f6386b0d2dccd56d` 和本次源码。使用同一 Yuki 提交的 `yuki_perf::compare`，预热后交替测量 21 批，输入经 `black_box`。表中为每次操作的批均值中位数。数据仅代表该主机的微基准。

| 输入 | 次数/批 | 原耗时 | 新耗时 |
| --- | ---: | ---: | ---: |
| `scenes/story/rules/main.luau` 解析 | 50,000 | 127.9 ns | 49.1 ns |
| `let x = 17 -- 场景` 加 LF，重复 4096 行 | 130 | 15.63 µs | 2.56 µs |
| 同上，CRLF | 130 | 20.83 µs | 20.27 µs |
| 仅 CRLF，重复 4096 次 | 130 | 6.02 µs | 5.27 µs |
| 1 秒 48 kHz 单声道 | 32 | 33.89 µs | 6.88 µs |
| 1 秒 48 kHz 双声道 | 32 | 56.97 µs | 23.42 µs |
| 1 秒 44.1 kHz 双声道 | 32 | 55.98 µs | 49.84 µs |
| 1 秒 16 kHz 双声道 | 32 | 8.73 µs | 8.74 µs |

音频按 `((i % 257) - 128) / 128` 生成交错样本。另对 23 种路径片段的三段组合、四种字符的 8 位换行组合，以及 9 种采样率 × 5 种声道数 × 0 至 45 帧做新旧对照。12,167 组路径、65,536 组文本、2,070 组 PCM 均一致。音频按位比较，NaN 仅要求双方均为 NaN。

## 结果与剩余项

两名 `gpt-6-luna`（medium）分别实施工作流与音频初版。主代理统一版本、平台和验证策略，复核性能后简化音频实现并加入特殊值测试。三名 `gpt-6.1-terra`（medium）分别只读检查了平台与音频等价性和性能、依赖与 CI 缓存、工程调度与测试和文档。未发现可证实问题。评审未复跑基准或实际工作流，工作流字符串断言仅检查固定点和顺序。主代理另核对解析结果、63 个相对链接、MSRV 和上述本地命令。

独立终审由 `gpt-6.2-sol`（medium）检查全部 30 个文件。同版前序检查遗漏的空差异解析回归已修正，先比较 Git 路径再读取元数据。SDK 摘要单改跳过原生作业是原有跨领域遗漏，现纳入全量规划。两条路径均增补断言，其中无 Cargo 调用的 Unix 替身交由 Linux/macOS CI 运行。另撤销文档误增的候选依赖边，并明确上游安装动作只接受包名及可选架构、版本，旧实现未声明的 `name/release` 透传不再适用。已重新运行质量门禁、增量验证、两种覆盖率、MSRV、rustdoc、重复依赖检查与 Miri。 原终审代理已复核修正后的完整差异，未发现剩余阻塞项。
