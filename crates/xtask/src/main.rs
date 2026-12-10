//! `aoidos-kit` 工作区开发、分层检查、Miri、覆盖率、依赖审计、增量验证与 Git hooks 调度入口。

mod command;
mod diagnostics;
mod hooks;
mod layering;
mod metadata;
mod paths;
mod test_scope;
mod tools;

use std::env;
use std::error::Error;
use std::process::ExitCode;

use crate::paths::Project;

pub(crate) type Result<T = ()> = std::result::Result<T, Box<dyn Error>>;

fn main() -> ExitCode {
    match dispatch() {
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

fn dispatch() -> Result {
    let args = env::args().skip(1).collect::<Vec<_>>();
    let project = Project::load()?;
    match args.first().map(String::as_str) {
        Some("format") => run_format(&project, &args[1..]),
        Some("lint") => run_lint(&project, &args[1..]),
        Some("quality") => run_quality(&project, &args[1..]),
        Some("ub-check") => {
            reject_extra_args("ub-check", &args[1..])?;
            diagnostics::miri(&project)
        }
        Some("coverage") => {
            reject_extra_args("coverage", &args[1..])?;
            diagnostics::coverage(&project)
        }
        Some("dependency-audit") => {
            reject_extra_args("dependency-audit", &args[1..])?;
            diagnostics::dependency_audit(&project)
        }
        Some("test-plan") => test_scope::print_plan(&project, parse_base_flag(&args[1..])?),
        Some("verify-changed") => {
            test_scope::verify_changed(&project, parse_base_flag(&args[1..])?)
        }
        Some("hooks") => run_hooks(&project, &args[1..]),
        _ => Err(usage().into()),
    }
}

fn usage() -> &'static str {
    "用法：cargo <format|lint|quality|ub-check|coverage|dependency-audit|test-plan|verify-changed|hooks>\n\
     - cargo format [--check]\n\
     - cargo lint [layering|clippy] --check\n\
     - cargo quality\n\
     - cargo ub-check\n\
     - cargo coverage\n\
     - cargo dependency-audit\n\
     - cargo test-plan [--base <ref>]\n\
     - cargo verify-changed [--base <ref>]\n\
     - cargo hooks <install|check>"
}

fn reject_extra_args(name: &str, args: &[String]) -> Result {
    if args.is_empty() {
        Ok(())
    } else {
        Err(format!("{name} 不接受额外参数：{args:?}").into())
    }
}

fn parse_base_flag(args: &[String]) -> Result<Option<&str>> {
    match args {
        [] => Ok(None),
        [flag, reference] if flag == "--base" => Ok(Some(reference.as_str())),
        _ => Err(format!("未知参数：{args:?}\n{}", usage()).into()),
    }
}

fn run_format(project: &Project, args: &[String]) -> Result {
    let check = match args {
        [] => false,
        [flag] if flag == "--check" => true,
        _ => return Err(format!("未知 format 参数：{args:?}\n{}", usage()).into()),
    };
    let mut cmd = project.cargo();
    cmd.args(["fmt", "--all"]);
    if check {
        cmd.args(["--", "--check"]);
    }
    command::run(&mut cmd)
}

fn run_lint(project: &Project, args: &[String]) -> Result {
    let (scope, check_flag) = match args {
        [flag] if flag == "--check" => ("all", true),
        [scope, flag] if flag == "--check" => (scope.as_str(), true),
        _ => ("", false),
    };
    if !check_flag {
        return Err(format!("未知 lint 参数：{args:?}\n{}", usage()).into());
    }
    match scope {
        "all" => {
            layering::check(project)?;
            run_clippy(project)
        }
        "layering" => layering::check(project),
        "clippy" => run_clippy(project),
        other => Err(format!("未知 lint 子域：{other}\n{}", usage()).into()),
    }
}

fn run_clippy(project: &Project) -> Result {
    let mut cmd = project.cargo();
    cmd.args([
        "clippy",
        "--workspace",
        "--all-targets",
        "--",
        "-D",
        "warnings",
    ]);
    command::run(&mut cmd)
}

fn run_quality(project: &Project, args: &[String]) -> Result {
    reject_extra_args("quality", args)?;
    run_format(project, &["--check".to_owned()])?;
    layering::check(project)?;
    run_clippy(project)?;
    command::run(project.cargo().args(["test", "--workspace"]))?;
    hooks::check_build(project)
}

fn run_hooks(project: &Project, args: &[String]) -> Result {
    match args {
        [sub] if sub == "install" => hooks::install(project),
        [sub] if sub == "check" => hooks::check_build(project),
        _ => Err(format!("未知 hooks 参数：{args:?}\n{}", usage()).into()),
    }
}
