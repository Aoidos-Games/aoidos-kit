# 016 — 按受影响包执行 Miri

- 状态：`implemented`
- 依赖：[015](015-yuki-sync-and-portable-validation.md)

## 目标与范围

让 [CI](../standards/ci.md) 在决定运行 Miri 之后，把实际受影响的包传给执行器，避免每个局部改动都解释执行全部库。保留普通 Ubuntu 检查和独立的多平台诊断。

## 设计与实施

对照 [yuki-kit 的选包入口](https://github.com/Yuki-Nagori/yuki-kit/blob/062d71e5af5fd088141829ed5a54e9a0571c85ff/crates/xtask/src/main.rs) 和 [工作流](https://github.com/Yuki-Nagori/yuki-kit/blob/062d71e5af5fd088141829ed5a54e9a0571c85ff/.github/workflows/ci.yml)。沿用 [CiPolicy](../architecture/xtask.md) 的 `packages` 并集和 `MiriSpec` 的登记顺序。二进制按所属包选择，`xtask` 现含可在 Miri 下执行的纯逻辑单测。工作区外的包、空项、重复包和重复参数均在准备工具链之前失败。未传包列表时保留[全量入口](../standards/toolchain.md)。

## 验收与验证

- [x] 单库、单工具包、混合包与全量计划只选各自的库和二进制。
- [x] 非法清单返回非零，文档范围不启动 Miri。普通 PR 使用快速模式，主分支和定期任务全量执行。

| Windows x86_64 / Rust 1.101.0 | 实际结果 |
| --- | --- |
| `cargo quality`、`cargo verify-changed --base origin/main` | 各 82 次测试执行通过，包含真实 CLI、选包与工作流回归 |
| `cargo ub-check --isolated --quick --packages=aoidos-platform` | 仅平台库 12 项通过 |
| `cargo ub-check --quick --isolated --packages=xtask` | 仅调度器 2 项通过，Git hook 二进制构建通过 |
| `cargo ub-check --isolated` | 基础 5、媒体 30、平台 12、调度器 2 项通过，Git hook 构建通过 |
| `actionlint`、`cargo dependency-audit` | 工作流语法和四项审计通过，保留已有的未使用许可提示 |

## 结果与剩余项

主代理实现选包边界与工作流接线，沿用现有上游版本和产品库代码。托管验证仅跟进普通 Ubuntu CI。

两项独立只读检查由 `gpt-6.1-terra`（`medium`）执行。目标映射与错误返回检查未发现阻断项，CI 评审指出静态清单无法验证上游实际规划结果。已用真实 CLI 对强制全量、空输入和共享文件回退的包并集及 L2 四个成员做精确断言，修复后全仓和增量验证各通过 82 次测试执行。

`gpt-6.2-sol`（`medium`）只读终审了全部差异、锁定上游的目标选择与执行以及本地日志，未发现阻断项。终审补充了前序未指出的 `--quick` 语义，工具链文档已说明当前用例未读取小夹具开关。单包耗时差异来自减少执行目标。
