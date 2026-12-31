# 提交与分支规范

一个提交对应一个可验证的行为或改动。提交需包括使它成立的源码、测试、配置、锁文件、文档和任务更新。从组织内其他仓库迁入代码时，在对应任务或提交正文中记录原仓库路径与源 commit SHA。

## 提交消息

```text
<type>(<scope>): <可核对的行为>

说明触发条件、结果和必要取舍。

Task: NNN（无对应任务时写“无（原因）”）
Validation: 检查命令、结果或未执行原因
Cleanup: 删除项或无
Compat: 无，或例外标记和删除条件
```

`type` 用 `feat`、`fix`、`refactor`、`cleanup`、`build`、`test`、`docs`、`ci`、`chore` 或 `revert`。`scope` 用实际模块，例如 `platform`、`foundation`、`workspace`、`xtask`、`ci` 或 `docs`。破坏已有公开 API 时在冒号前加 `!`，并在正文说明下游仓库的迁移方式。

## 分支与合并

1. 实现、依赖或配置变更使用 `yuki/<scope>` 工作分支。
2. 对当前完整差异执行[验证与评审](validation-and-review.md)。
3. 取得对应授权后提交、推送或创建 PR。
4. 代码和配置须等待[普通 CI](ci.md) 按改动选中的检查全部通过后再合并，包含触发时的 Miri、依赖审计与原生回归。三平台全量验证由定期或手动工作流执行。纯文档以链接及差异审查为准。评审与 CI 结果不授予合并权限。
5. 合并获授权后再同步 `main` 并清理已合并分支。

## 本地 Git hooks

运行 `cargo hooks install` 编译 [.githooks/hooks.rs](../../.githooks/hooks.rs)，将 `pre-commit` 与 `pre-push` 安装到 `.githooks/` 并设置当前仓库的 `core.hooksPath`：

- `pre-commit` 在当前分支为 `main` 时拒绝提交。
- `pre-push` 执行 `cargo format --check`，有格式问题时终止推送。
