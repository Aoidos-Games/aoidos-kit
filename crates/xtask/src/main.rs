//! `aoidos-kit` 工作区开发调度入口（薄包装，核心逻辑复用 `aoidos-xtask`）。

use std::env;
use std::io::{self, Read};
use std::process::ExitCode;

use aoidos_xtask::diagnostics::{self, MiriSpec};
use aoidos_xtask::layering::{self, LayerSpec, LayeringPolicy};
use aoidos_xtask::metadata::{load_raw_locked, required_array, required_string};
use aoidos_xtask::paths::Project;
use aoidos_xtask::{
    Result, command, hooks, report_exit, run_clippy, run_clippy_locked, run_format,
    run_rust_tests_locked, test_scope,
};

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
    engine_adapters: &[],
    forbidden_product_prefixes: &["historia-", "echo-"],
};

#[derive(Default)]
struct Checks {
    libraries: Vec<String>,
    binaries: Vec<(String, String)>,
    features: Vec<String>,
    members: Vec<String>,
}

impl Checks {
    fn load(project: &Project) -> Result<Self> {
        let metadata = load_raw_locked(project, "--no-deps")?;
        let mut checks = Self::default();
        for package in required_array(&metadata, "packages")? {
            let name = required_string(package, "name")?;
            checks.members.push(name.to_owned());
            // 原生媒体依赖独立的 SDK 前缀，由 macOS 作业执行。
            let features = package["features"]
                .as_object()
                .ok_or("缺少 Cargo features")?;
            if name != "aoidos-media" && features.keys().any(|key| key != "default") {
                checks.features.push(name.to_owned());
            }
            for target in required_array(package, "targets")? {
                let kinds = required_array(target, "kind")?;
                if kinds.iter().any(|kind| {
                    matches!(
                        kind.as_str(),
                        Some("lib" | "rlib" | "dylib" | "cdylib" | "staticlib" | "proc-macro")
                    )
                }) {
                    checks.libraries.push(name.to_owned());
                } else if kinds.iter().any(|kind| kind == "bin") {
                    checks
                        .binaries
                        .push((name.to_owned(), required_string(target, "name")?.to_owned()));
                }
            }
        }
        Ok(checks)
    }

    fn feature_refs(&self) -> Vec<&str> {
        self.features.iter().map(String::as_str).collect()
    }

    fn validate_packages(&self, selected: &[String]) -> Result {
        if let Some(unknown) = selected.iter().find(|name| !self.members.contains(name)) {
            return Err(format!("未知 workspace 包：{unknown}").into());
        }
        Ok(())
    }

    fn test_features(&self, project: &Project, selected: &[String]) -> Result {
        self.validate_packages(selected)?;
        // 逐包执行，避免依赖的 feature 被其他成员统一启用。
        for name in &self.features {
            if selected.is_empty() || selected.contains(name) {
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

    fn miri(&self, project: &Project) -> Result {
        let libraries: Vec<_> = self.libraries.iter().map(String::as_str).collect();
        let binaries: Vec<_> = self
            .binaries
            .iter()
            .map(|(package, bin)| (package.as_str(), bin.as_str()))
            .collect();
        diagnostics::miri(
            project,
            &MiriSpec {
                lib_packages: &libraries,
                bin_targets: &binaries,
            },
        )
    }
}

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
            [scope, pkg_flag, package, flag]
                if scope == "clippy" && pkg_flag == "--package" && flag == "--check" =>
            {
                let checks = Checks::load(&project)?;
                let selected = vec![package.clone()];
                checks.validate_packages(&selected)?;
                let features = checks.feature_refs();
                run_clippy_locked(&project, &selected, &features)
            }
            other => Err(format!("未知 lint 参数：{other:?}\n{}", usage()).into()),
        },
        Some("quality") => {
            reject_extra_args("quality", &args[1..])?;
            run_format(&project, true)?;
            layering::check(&project, &LAYERING_POLICY)?;
            run_clippy(&project, &[], true)?;
            command::run(project.cargo().args(["test", "--workspace"]))?;
            Checks::load(&project)?.test_features(&project, &[])?;
            hooks::check_build(&project, XTASK_PACKAGE, HOOK_BINARY, false)
        }
        Some("test-features") => Checks::load(&project)?.test_features(&project, &args[1..]),
        Some("test-rust") => run_test_rust(&project, &args[1..]),
        Some("ub-check") => {
            reject_extra_args("ub-check", &args[1..])?;
            Checks::load(&project)?.miri(&project)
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

fn run_test_rust(project: &Project, args: &[String]) -> Result {
    match args {
        [flag] if flag == "--workspace" => {
            let checks = Checks::load(project)?;
            let features = checks.feature_refs();
            run_rust_tests_locked(project, &[], &features)
        }
        packages if !packages.is_empty() && !packages.iter().any(|arg| arg.starts_with('-')) => {
            let checks = Checks::load(project)?;
            checks.validate_packages(packages)?;
            let features = checks.feature_refs();
            run_rust_tests_locked(project, packages, &features)
        }
        _ => Err(format!("未知 test-rust 参数：{args:?}\n{}", usage()).into()),
    }
}

fn run_test_plan(project: &Project, args: &[String]) -> Result {
    match args {
        [flag] if flag == "--ci" => run_ci_test_plan(project, false),
        [flag, force] if flag == "--ci" && force == "--force-full" => {
            run_ci_test_plan(project, true)
        }
        _ => test_scope::print_plan(project, parse_base_flag(args)?),
    }
}

fn run_ci_test_plan(project: &Project, force_full: bool) -> Result {
    let paths = if force_full {
        Vec::new()
    } else {
        let mut input = String::new();
        io::stdin().read_to_string(&mut input)?;
        input
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .map(str::to_owned)
            .collect()
    };
    let mut stdout = io::stdout().lock();
    let plan = test_scope::write_ci_plan(project, &paths, force_full, &mut stdout)?;
    let miri = plan.full_scope || !plan.packages.is_empty();
    use std::io::Write;
    writeln!(stdout, "miri={miri}")?;
    eprintln!(
        "测试选择：L1={}；L2={}；全工作区={}",
        test_scope::json_array(&plan.packages_l1),
        test_scope::json_array(&plan.packages_l2),
        plan.full_scope
    );
    Ok(())
}

fn usage() -> &'static str {
    "用法：cargo <format|lint|quality|ub-check|coverage|dependency-audit|test-plan|verify-changed|hooks>\n\
     - cargo format [--check]\n\
     - cargo lint [layering|clippy [--package <pkg>]] --check\n\
     - cargo quality\n\
     - cargo run -p xtask -- test-features [package ...]\n\
     - cargo run -p xtask -- test-rust <--workspace | package ...>\n\
     - cargo ub-check\n\
     - cargo coverage\n\
     - cargo dependency-audit\n\
     - cargo test-plan [--ci [--force-full] | --base <ref>]\n\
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

#[cfg(all(test, not(miri)))]
#[test]
fn checks_include_workspace_targets_and_portable_features() -> Result {
    let project = Project::from_xtask_manifest(env!("CARGO_MANIFEST_DIR"))?;
    let checks = Checks::load(&project)?;
    for layer in LAYERING_POLICY.layers {
        assert!(
            checks.libraries.iter().any(|name| name == layer.package)
                || checks
                    .binaries
                    .iter()
                    .any(|(name, _)| name == layer.package),
            "{} 未进入 Miri 验证",
            layer.package
        );
    }
    for bin in [XTASK_PACKAGE, HOOK_BINARY] {
        assert!(
            checks
                .binaries
                .contains(&(XTASK_PACKAGE.to_owned(), bin.to_owned())),
            "缺少 {bin}"
        );
    }
    for name in ["aoidos-platform", "aoidos-xtask"] {
        assert!(
            checks.features.iter().any(|package| package == name),
            "缺少 {name}"
        );
    }
    assert!(!checks.features.iter().any(|name| name == "aoidos-media"));
    Ok(())
}
