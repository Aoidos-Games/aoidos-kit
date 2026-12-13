//! Aoidos 组织级可复用工程调度库（`xtask` 公共内核）。
//!
//! 为各产品与基础库工作区提供统一的：
//! - 子进程执行与超时进程树清理（[`command`]）；
//! - 工作区路径与 `.toolchain/` 缓存环境解析（[`paths`]）；
//! - `cargo metadata` 元数据解析（[`metadata`]）；
//! - 数据驱动的 workspace 分层与外部依赖红线检查（[`layering`]）；
//! - 锁定工具的互斥锁、原子暂存与按需安装（[`tools`]）；
//! - Miri、依赖审计与 85% 行覆盖率基线统计（[`diagnostics`]）；
//! - 变更路径与反向依赖闭包的增量验证规划（[`test_scope`]）；
//! - 本机 Rust Git hooks 编译与安装（[`hooks`]）。

pub mod command;
pub mod diagnostics;
pub mod hooks;
pub mod layering;
pub mod metadata;
pub mod paths;
pub mod test_scope;
pub mod tools;

use std::error::Error;
use std::process::ExitCode;

use crate::paths::Project;

/// `aoidos-xtask` 统一结果类型。
pub type Result<T = ()> = std::result::Result<T, Box<dyn Error>>;

/// 运行 `cargo fmt --all`（`check = true` 时执行只读检查）。
///
/// # Errors
/// 格式化失败或 `cargo fmt` 无法启动时返回错误。
pub fn run_format(project: &Project, check: bool) -> Result {
    let mut cmd = project.cargo();
    cmd.args(["fmt", "--all"]);
    if check {
        cmd.args(["--", "--check"]);
    }
    command::run(&mut cmd)
}

/// 运行全工作区或指定包的 `cargo clippy --all-targets -- -D warnings`。
///
/// # Errors
/// Clippy 检查失败或无法启动时返回错误。
pub fn run_clippy(project: &Project, packages: &[String], all_features: bool) -> Result {
    let mut cmd = project.cargo();
    cmd.arg("clippy");
    if packages.is_empty() {
        cmd.arg("--workspace");
    } else {
        for pkg in packages {
            cmd.args(["-p", pkg]);
        }
    }
    if all_features {
        cmd.arg("--all-features");
    }
    cmd.args(["--all-targets", "--", "-D", "warnings"]);
    command::run(&mut cmd)
}

/// 以 `--locked` 运行全工作区或指定包的 `cargo clippy --all-targets -- -D warnings`。
///
/// 当 `packages` 为空时检查 `--workspace`；若指定了 `all_features_packages`，
/// 会对其中匹配当前范围的包逐包额外执行 `--all-features` 检查。
///
/// # Errors
/// 包名包含空字符串、Clippy 检查失败或无法启动时返回错误。
pub fn run_clippy_locked(
    project: &Project,
    packages: &[String],
    all_features_packages: &[&str],
) -> Result {
    validate_package_names(packages)?;
    let mut cmd = project.cargo();
    cmd.args(["clippy", "--locked"]);
    if packages.is_empty() {
        cmd.arg("--workspace");
    } else {
        for pkg in packages {
            cmd.args(["-p", pkg]);
        }
    }
    cmd.args(["--all-targets", "--", "-D", "warnings"]);
    command::run(&mut cmd)?;

    for pkg in matching_feature_packages(packages, all_features_packages) {
        let mut feature_cmd = project.cargo();
        feature_cmd.args([
            "clippy",
            "--locked",
            "-p",
            pkg,
            "--all-features",
            "--all-targets",
            "--",
            "-D",
            "warnings",
        ]);
        command::run(&mut feature_cmd)?;
    }
    Ok(())
}

/// 以 `--locked` 依次运行全工作区或指定包的 `cargo check --benches` 与 `cargo test`。
///
/// 当 `packages` 为空时检查并测试 `--workspace`；若指定了 `all_features_packages`，
/// 会对其中匹配当前范围的包逐包额外执行 `cargo test --locked -p <pkg> --all-features`。
///
/// # Errors
/// 包名包含空字符串、任一检查或测试失败或无法启动时返回错误。
pub fn run_rust_tests_locked(
    project: &Project,
    packages: &[String],
    all_features_packages: &[&str],
) -> Result {
    validate_package_names(packages)?;
    let mut check = project.cargo();
    check.args(["check", "--locked", "--benches"]);
    let mut test = project.cargo();
    test.args(["test", "--locked"]);
    if packages.is_empty() {
        check.arg("--workspace");
        test.arg("--workspace");
    } else {
        for pkg in packages {
            check.args(["-p", pkg]);
            test.args(["-p", pkg]);
        }
    }
    command::run(&mut check)?;
    command::run(&mut test)?;

    for pkg in matching_feature_packages(packages, all_features_packages) {
        let mut feature_test = project.cargo();
        feature_test.args(["test", "--locked", "-p", pkg, "--all-features"]);
        command::run(&mut feature_test)?;
    }
    Ok(())
}

fn validate_package_names(packages: &[String]) -> Result {
    if packages.iter().any(String::is_empty) {
        return Err("包名列表包含空名称".into());
    }
    Ok(())
}

fn matching_feature_packages<'a>(
    packages: &[String],
    all_features_packages: &[&'a str],
) -> Vec<&'a str> {
    let mut matched = Vec::new();
    for &pkg in all_features_packages {
        if pkg.is_empty() || matched.contains(&pkg) {
            continue;
        }
        if packages.is_empty() || packages.iter().any(|selected| selected == pkg) {
            matched.push(pkg);
        }
    }
    matched
}

/// 将 `xtask` 顶层错误输出至 stderr 并返回对应的进程退出码。
pub fn report_exit(result: Result) -> ExitCode {
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("xtask 错误：{error}");
            if let Some(failure) = error.downcast_ref::<command::Failure>() {
                return aoidos_platform::forwarded_exit_code(&failure.status, ExitCode::FAILURE);
            }
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{matching_feature_packages, validate_package_names};

    #[test]
    fn validate_package_names_rejects_empty_entries() -> crate::Result {
        validate_package_names(&[])?;
        validate_package_names(&["aoidos-platform".to_owned()])?;
        let Err(err) = validate_package_names(&["aoidos-platform".to_owned(), String::new()])
        else {
            return Err("empty package name must be rejected".into());
        };
        assert!(err.to_string().contains("空名称"));
        Ok(())
    }

    #[test]
    fn matching_feature_packages_filters_and_deduplicates() {
        assert_eq!(
            matching_feature_packages(&[], &["pkg-a", "pkg-b", "pkg-a", ""]),
            vec!["pkg-a", "pkg-b"]
        );
        assert_eq!(
            matching_feature_packages(&["pkg-b".to_owned()], &["pkg-a", "pkg-b"]),
            vec!["pkg-b"]
        );
        assert!(matching_feature_packages(&["pkg-c".to_owned()], &["pkg-a", "pkg-b"]).is_empty());
    }
}
