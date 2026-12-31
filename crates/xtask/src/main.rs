//! `aoidos-kit` 工作区开发调度入口（薄包装，核心逻辑复用 `yuki-xtask`）。

mod policy;

use std::env;
use std::io::{self, BufRead};
use std::process::ExitCode;

use yuki_xtask::diagnostics::{self, MiriHome, MiriMode};
use yuki_xtask::paths::Project;
use yuki_xtask::provision::{Provision, Tool};
use yuki_xtask::tools::CARGO_DENY;
use yuki_xtask::{
    Result, command, hooks, report_exit, run_clippy, run_clippy_locked, run_format,
    run_rust_tests_locked, test_scope,
};

use policy::{
    CI_POLICY, HOOK_BINARY, PORTABLE_FEATURE_PACKAGES, XTASK_PACKAGE, check_layers,
    validate_packages,
};

const COVERAGE_BASELINE_PCT: f64 = 85.0;

fn main() -> ExitCode {
    report_exit(dispatch())
}

fn dispatch() -> Result {
    let args = env::args().skip(1).collect::<Vec<_>>();
    let project = Project::from_xtask_manifest(env!("CARGO_MANIFEST_DIR"))?;
    match args.first().map(String::as_str) {
        Some("format") => match &args[1..] {
            [] => run_format(&project, false),
            [flag] if flag == "--check" => run_format(&project, true),
            other => Err(format!("未知 format 参数：{other:?}\n{}", usage()).into()),
        },
        Some("lint") => match &args[1..] {
            [flag] if flag == "--check" => {
                check_layers(&project)?;
                run_clippy(&project, &[], true)
            }
            [scope, flag] if scope == "layering" && flag == "--check" => check_layers(&project),
            [scope, flag] if scope == "clippy" && flag == "--check" => {
                run_clippy(&project, &[], true)
            }
            [scope, pkg_flag, package, flag]
                if scope == "clippy" && pkg_flag == "--package" && flag == "--check" =>
            {
                let selected = std::slice::from_ref(package);
                validate_packages(selected)?;
                run_clippy_locked(&project, selected, &PORTABLE_FEATURE_PACKAGES)
            }
            other => Err(format!("未知 lint 参数：{other:?}\n{}", usage()).into()),
        },
        Some("quality") => {
            reject_extra_args("quality", &args[1..])?;
            run_format(&project, true)?;
            check_layers(&project)?;
            run_clippy(&project, &[], true)?;
            run_rust_tests_locked(&project, &[], &PORTABLE_FEATURE_PACKAGES)?;
            hooks::check_build(&project, XTASK_PACKAGE, HOOK_BINARY, true)
        }
        Some("provision") => run_provision(&project, &args[1..]),
        Some("test-features") => {
            let selected = &args[1..];
            validate_packages(selected)?;
            for name in PORTABLE_FEATURE_PACKAGES {
                if selected.is_empty() || selected.iter().any(|pkg| pkg == name) {
                    command::run(project.cargo().args([
                        "test",
                        "--locked",
                        "-p",
                        name,
                        "--all-features",
                    ]))?;
                }
            }
            Ok(())
        }
        Some("test-rust") => run_test_rust(&project, &args[1..]),
        Some("ub-check") => {
            let mut mode = MiriMode::Full;
            let mut home = MiriHome::Shared;
            let mut packages = None;
            for flag in &args[1..] {
                match flag.as_str() {
                    "--quick" if mode == MiriMode::Full => mode = MiriMode::Quick,
                    "--isolated" if home == MiriHome::Shared => home = MiriHome::Isolated,
                    flag if packages.is_none() && flag.starts_with("--packages=") => {
                        packages = flag.strip_prefix("--packages=");
                    }
                    _ => {
                        return Err(format!("未知或重复 ub-check 参数：{flag}\n{}", usage()).into());
                    }
                }
            }
            policy::with_miri_targets(packages, |targets| home.run(&project, mode, targets))
        }
        Some("coverage") => {
            reject_extra_args("coverage", &args[1..])?;
            diagnostics::coverage(&project, COVERAGE_BASELINE_PCT)
        }
        Some("dependency-audit") => {
            reject_extra_args("dependency-audit", &args[1..])?;
            diagnostics::dependency_audit(&project, "deny.toml")
        }
        Some("test-plan") => run_test_plan(&project, &args[1..]),
        Some("verify-changed") => policy::verify_changed(&project, parse_base_flag(&args[1..])?),
        Some("hooks") => match &args[1..] {
            [sub] if sub == "install" => hooks::install(&project, XTASK_PACKAGE, HOOK_BINARY, true),
            [sub] if sub == "check" => {
                hooks::check_build(&project, XTASK_PACKAGE, HOOK_BINARY, true)
            }
            other => Err(format!("未知 hooks 参数：{other:?}\n{}", usage()).into()),
        },
        _ => Err(usage().into()),
    }
}

fn run_provision(project: &Project, args: &[String]) -> Result {
    let mut plan = Provision::new(project);
    let mut cache_info = false;
    for flag in args {
        let tool = match flag.as_str() {
            "--cache-info" => {
                if cache_info {
                    return Err(format!("重复的 provision 参数：{flag}").into());
                }
                cache_info = true;
                continue;
            }
            "--quality" => Tool::Cargo(CARGO_DENY),
            "--coverage" => Tool::Coverage,
            "--miri" => Tool::Miri(MiriHome::Isolated),
            _ => return Err(format!("未知或重复 provision 参数：{flag}\n{}", usage()).into()),
        };
        if plan.tools().contains(&tool) {
            return Err(format!("重复的 provision 参数：{flag}").into());
        }
        plan = plan.require(tool);
    }
    if cache_info {
        let [tool] = plan.tools() else {
            return Err("--cache-info 需要且仅接受一个工具".into());
        };
        let cache = tool.cache(project)?.ok_or("没有独立缓存")?;
        let path = cache.directory.strip_prefix(project.root())?;
        println!("key={}\npath={}", cache.key, path.display());
        return Ok(());
    }
    plan.run_each(|item| {
        eprintln!(
            "{:?}，本地命中={}，准备耗时={:?}",
            item.tool,
            item.cached
                .map_or("由工具链管理", |hit| if hit { "是" } else { "否" }),
            item.elapsed
        );
        Ok(())
    })
}

fn run_test_rust(project: &Project, args: &[String]) -> Result {
    let selected = match args {
        [flag] if flag == "--workspace" => &[][..],
        packages if !packages.is_empty() && !packages.iter().any(|arg| arg.starts_with('-')) => {
            packages
        }
        _ => return Err(format!("未知 test-rust 参数：{args:?}\n{}", usage()).into()),
    };
    validate_packages(selected)?;
    run_rust_tests_locked(project, selected, &PORTABLE_FEATURE_PACKAGES)
}

fn run_test_plan(project: &Project, args: &[String]) -> Result {
    let [ci, rest @ ..] = args else {
        return test_scope::print_plan(project, None);
    };
    if ci != "--ci" {
        return test_scope::print_plan(project, parse_base_flag(args)?);
    }
    let (paths, force_full) = match rest {
        [] => (
            io::stdin()
                .lock()
                .lines()
                .filter(|line| !matches!(line, Ok(path) if path.trim().is_empty()))
                .collect::<io::Result<Vec<_>>>()?,
            false,
        ),
        [flag] if flag == "--force-full" => (Vec::new(), true),
        _ => (
            test_scope::collect_changed_paths(project, parse_base_flag(rest)?)?,
            false,
        ),
    };
    CI_POLICY.write_ci_plan(project, &paths, force_full, io::stdout().lock())?;
    Ok(())
}

fn usage() -> &'static str {
    "用法：cargo <format|lint|quality|provision|test-features|ub-check|coverage|dependency-audit|test-plan|test-rust|verify-changed|hooks>\n\
     - cargo format [--check]\n\
     - cargo lint [layering|clippy [--package <pkg>]] --check\n\
     - cargo quality\n\
     - cargo provision [--cache-info <单个工具> | --quality --coverage --miri]\n\
     - cargo run --locked -p xtask -- test-features [package ...]\n\
     - cargo test-rust <--workspace | package ...>\n\
     - cargo ub-check [--quick] [--isolated] [--packages=<pkg,...>]\n\
     - cargo coverage\n\
     - cargo dependency-audit\n\
     - cargo test-plan [--ci [--force-full | --base <ref>] | --base <ref>]\n\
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
        [flag, reference]
            if flag == "--base" && !reference.trim().is_empty() && !reference.starts_with('-') =>
        {
            Ok(Some(reference.as_str()))
        }
        _ => Err(format!("未知参数：{args:?}\n{}", usage()).into()),
    }
}
