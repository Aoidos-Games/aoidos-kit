//! `aoidos-kit` 工作区开发调度入口（薄包装，核心逻辑复用 `aoidos-xtask`）。

use std::env;
use std::process::ExitCode;

use aoidos_xtask::diagnostics::{self, MiriSpec};
use aoidos_xtask::layering::{self, LayerSpec, LayeringPolicy};
use aoidos_xtask::paths::Project;
use aoidos_xtask::{Result, command, hooks, report_exit, run_clippy, run_format, test_scope};

const XTASK_PACKAGE: &str = "xtask";
const HOOK_BINARY: &str = "kit-git-hook";
const COVERAGE_BASELINE_PCT: f64 = 85.0;

// 与 ai-docs/standards/layering.md 的允许边一同维护。
const LAYERING_POLICY: LayeringPolicy = LayeringPolicy {
    layers: &[
        LayerSpec {
            package: "aoidos-platform",
            rank: 1,
            allowed: &[],
            zero_required_dependencies: true,
        },
        LayerSpec {
            package: "aoidos-foundation",
            rank: 1,
            allowed: &[],
            zero_required_dependencies: false,
        },
        LayerSpec {
            package: "aoidos-media",
            rank: 2,
            allowed: &["aoidos-platform"],
            zero_required_dependencies: false,
        },
        LayerSpec {
            package: "aoidos-xtask",
            rank: 2,
            allowed: &["aoidos-platform"],
            zero_required_dependencies: false,
        },
        LayerSpec {
            package: "xtask",
            rank: 5,
            allowed: &["aoidos-xtask"],
            zero_required_dependencies: false,
        },
    ],
    forbidden_engine_prefixes: &["bevy", "slint", "wgpu", "ffmpeg-next"],
    max_engine_free_rank: 3,
    forbidden_product_prefixes: &["historia-", "echo-"],
};

const MIRI_SPEC: MiriSpec<'static> = MiriSpec {
    lib_packages: &[
        "aoidos-platform",
        "aoidos-foundation",
        "aoidos-media",
        "aoidos-xtask",
    ],
    bin_targets: &[],
};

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
                layering::check(&project, &LAYERING_POLICY)?;
                run_clippy(&project, &[], true)
            }
            [scope, flag] if scope == "layering" && flag == "--check" => {
                layering::check(&project, &LAYERING_POLICY)
            }
            [scope, flag] if scope == "clippy" && flag == "--check" => {
                run_clippy(&project, &[], true)
            }
            other => Err(format!("未知 lint 参数：{other:?}\n{}", usage()).into()),
        },
        Some("quality") => {
            reject_extra_args("quality", &args[1..])?;
            run_format(&project, true)?;
            layering::check(&project, &LAYERING_POLICY)?;
            run_clippy(&project, &[], true)?;
            command::run(project.cargo().args(["test", "--workspace"]))?;
            command::run(project.cargo().args([
                "test",
                "-p",
                "aoidos-platform",
                "--all-features",
            ]))?;
            command::run(
                project
                    .cargo()
                    .args(["test", "-p", "aoidos-xtask", "--all-features"]),
            )?;
            hooks::check_build(&project, XTASK_PACKAGE, HOOK_BINARY, false)
        }
        Some("ub-check") => {
            reject_extra_args("ub-check", &args[1..])?;
            diagnostics::miri(&project, &MIRI_SPEC)
        }
        Some("coverage") => {
            reject_extra_args("coverage", &args[1..])?;
            diagnostics::coverage(&project, COVERAGE_BASELINE_PCT)
        }
        Some("dependency-audit") => {
            reject_extra_args("dependency-audit", &args[1..])?;
            diagnostics::dependency_audit(&project, "deny.toml")
        }
        Some("test-plan") => test_scope::print_plan(&project, parse_base_flag(&args[1..])?),
        Some("verify-changed") => test_scope::verify_changed(
            &project,
            parse_base_flag(&args[1..])?,
            &LAYERING_POLICY,
            XTASK_PACKAGE,
            HOOK_BINARY,
        ),
        Some("hooks") => match &args[1..] {
            [sub] if sub == "install" => {
                hooks::install(&project, XTASK_PACKAGE, HOOK_BINARY, false)
            }
            [sub] if sub == "check" => {
                hooks::check_build(&project, XTASK_PACKAGE, HOOK_BINARY, false)
            }
            other => Err(format!("未知 hooks 参数：{other:?}\n{}", usage()).into()),
        },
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
