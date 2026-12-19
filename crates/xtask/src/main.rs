//! `aoidos-kit` 工作区开发调度入口（薄包装，核心逻辑复用 `yuki-xtask`）。

use std::env;
use std::io::{self, BufRead};
use std::process::ExitCode;

use yuki_xtask::diagnostics::{self, MiriHome, MiriMode, MiriSpec};
use yuki_xtask::layering::{self, LayerSpec, LayeringPolicy};
use yuki_xtask::paths::Project;
use yuki_xtask::provision::{Provision, Tool};
use yuki_xtask::tools::CARGO_DENY;
use yuki_xtask::{
    Result, command, hooks, report_exit, run_clippy, run_clippy_locked, run_format,
    run_rust_tests_locked, test_scope,
};

const XTASK_PACKAGE: &str = "xtask";
const HOOK_BINARY: &str = "kit-git-hook";
const COVERAGE_BASELINE_PCT: f64 = 85.0;
const PORTABLE_FEATURE_PACKAGES: [&str; 1] = ["aoidos-platform"];
const MIRI_PACKAGES: &[&str] = &["aoidos-platform", "aoidos-foundation", "aoidos-media"];

// 与 ai-docs/standards/layering.md 的允许边一同维护。
const LAYERING_POLICY: LayeringPolicy = LayeringPolicy {
    layers: &[
        LayerSpec {
            package: "aoidos-platform",
            rank: 1,
            allowed: &[],
            zero_required_dependencies: false,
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
            allowed: &[],
            zero_required_dependencies: false,
        },
        LayerSpec {
            package: "xtask",
            rank: 5,
            allowed: &[],
            zero_required_dependencies: false,
        },
    ],
    forbidden_engine_prefixes: &["bevy", "slint", "wgpu", "ffmpeg-next"],
    max_engine_free_rank: 3,
    forbidden_product_prefixes: &["historia-", "echo-"],
};

const CI_POLICY: test_scope::CiPolicy<'static> = test_scope::CiPolicy {
    independent_paths: &[".github/scripts/"],
    miri_packages: MIRI_PACKAGES,
};

const MIRI_SPEC: MiriSpec<'static> = MiriSpec {
    lib_packages: MIRI_PACKAGES,
    bin_targets: &[(XTASK_PACKAGE, XTASK_PACKAGE), (XTASK_PACKAGE, HOOK_BINARY)],
};

fn main() -> ExitCode {
    report_exit(dispatch())
}

fn check_layers(project: &Project) -> Result {
    let resolved = yuki_xtask::metadata::load_resolved_locked(project)?;
    let workspace = yuki_xtask::metadata::parse_workspace_metadata(&resolved)?;
    check_workspace_path_dependencies(&workspace)?;
    layering::validate_metadata_with_resolved(&workspace, &resolved, &LAYERING_POLICY)
        .map_err(|error| format!("Cargo 分层检查失败：\n{error}").into())
}

// 路径依赖只允许指向本仓成员，防止意外引入工作区外本地路径。
fn check_workspace_path_dependencies(
    workspace: &yuki_xtask::metadata::WorkspaceMetadata,
) -> Result {
    let members: std::collections::HashMap<_, _> = workspace
        .packages
        .iter()
        .map(|member| (member.name.as_str(), member.directory.as_path()))
        .collect();
    for package in &workspace.packages {
        for dependency in &package.dependencies {
            if let Some(path) = &dependency.path
                && members.get(dependency.name.as_str()) != Some(&path.as_path())
            {
                return Err(format!(
                    "{} 引用了工作区外的路径依赖 {} ({})",
                    package.name,
                    dependency.name,
                    path.display()
                )
                .into());
            }
        }
    }
    Ok(())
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
            for flag in &args[1..] {
                match flag.as_str() {
                    "--quick" if mode == MiriMode::Full => mode = MiriMode::Quick,
                    "--isolated" if home == MiriHome::Shared => home = MiriHome::Isolated,
                    _ => {
                        return Err(format!("未知或重复 ub-check 参数：{flag}\n{}", usage()).into());
                    }
                }
            }
            home.run(&project, mode, &MIRI_SPEC)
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
        Some("verify-changed") => test_scope::verify_changed(
            &project,
            parse_base_flag(&args[1..])?,
            &LAYERING_POLICY,
            XTASK_PACKAGE,
            HOOK_BINARY,
        ),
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

fn validate_packages(selected: &[String]) -> Result {
    for package in selected {
        if !LAYERING_POLICY
            .layers
            .iter()
            .any(|layer| layer.package == package)
        {
            return Err(format!("未知 workspace 包：{package}").into());
        }
    }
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
     - cargo ub-check [--quick] [--isolated]\n\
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
