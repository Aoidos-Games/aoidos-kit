//! 编译并原子安装仓库本机 Rust Git hooks（`pre-commit`、`pre-push`）。

use std::env::consts::EXE_SUFFIX;
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::{Result, command, paths::Project, tools};

const DIRECTORY: &str = ".githooks";

/// 编译指定 `xtask` 二进制目标并原子安装至 `.githooks/`，随后配置本地 `core.hooksPath`。
///
/// `locked = true` 时向 `cargo build` 透传 `--locked`。
///
/// # Errors
/// 已配置非 `.githooks` 的自定义 `core.hooksPath`、编译失败或文件安装失败时返回错误。
pub fn install(project: &Project, xtask_package: &str, hook_binary: &str, locked: bool) -> Result {
    let _lock = tools::install_lock(project, "git-hooks")?;
    let directory = project.root().join(DIRECTORY);
    let current = project
        .command("git")
        .args(["config", "--type=path", "--get", "core.hooksPath"])
        .output()?;
    match current.status.code() {
        Some(0) => {
            let value = std::str::from_utf8(&current.stdout)?.trim_end_matches(['\n', '\r']);
            if Path::new(value) != Path::new(DIRECTORY) && Path::new(value) != directory {
                return Err(format!("已配置其他 Git hooksPath（{value}）").into());
            }
        }
        Some(1) if current.stderr.is_empty() => {}
        _ => {
            return Err(format!(
                "读取 Git hooksPath 失败：{}",
                String::from_utf8_lossy(&current.stderr)
            )
            .into());
        }
    }

    let executable = build_hook(project, xtask_package, hook_binary, locked)?;
    let staging = tools::Staging::create(&directory, "hook")?;
    for hook in ["pre-commit", "pre-push"] {
        let name = format!("{hook}{EXE_SUFFIX}");
        let pending = staging.path().join(&name);
        fs::copy(&executable, &pending)?;
        fs::rename(pending, directory.join(name))?;
    }
    command::run(
        project
            .command("git")
            .args(["config", "--local", "core.hooksPath", DIRECTORY]),
    )?;
    println!("已安装 Git hooks：pre-commit、pre-push");
    Ok(())
}

/// 仅编译 Git hook 可执行文件，供 `cargo quality` 与 CI 复核构建边界。
///
/// # Errors
/// 编译失败或 Cargo 未产出可执行文件路径时返回错误。
pub fn check_build(
    project: &Project,
    xtask_package: &str,
    hook_binary: &str,
    locked: bool,
) -> Result {
    build_hook(project, xtask_package, hook_binary, locked).map(|_| ())
}

fn build_hook(
    project: &Project,
    xtask_package: &str,
    hook_binary: &str,
    locked: bool,
) -> Result<PathBuf> {
    let mut cmd = project.cargo();
    cmd.arg("build");
    if locked {
        cmd.arg("--locked");
    }
    let output = command::output(cmd.args([
        "--package",
        xtask_package,
        "--bin",
        hook_binary,
        "--message-format=json-render-diagnostics",
    ]))?;
    for line in std::str::from_utf8(&output.stdout)?.lines() {
        let message: Value = serde_json::from_str(line)?;
        if message["reason"] == "compiler-artifact"
            && message["target"]["name"] == hook_binary
            && let Some(path) = message["executable"].as_str()
        {
            return Ok(PathBuf::from(path));
        }
    }
    Err("Cargo 未返回 Git hook 可执行文件".into())
}
