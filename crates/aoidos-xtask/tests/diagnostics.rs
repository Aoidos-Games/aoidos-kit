//! 只替换外部工具，实际执行诊断调度、缓存发布及报告解析。跨平台纯 Rust 替身，子进程独占 PATH。

#[cfg(miri)]
fn main() {}

#[cfg(not(miri))]
fn main() -> std::process::ExitCode {
    real::main()
}

#[cfg(not(miri))]
mod real {
    use std::env;
    use std::fs::{self, OpenOptions};
    use std::io::Write as _;
    use std::path::{Path, PathBuf};
    use std::process::{Command, ExitCode};

    use aoidos_platform::{HOST_ARCH, HOST_OS_NAME, executable_name};
    use aoidos_xtask::Result;
    use aoidos_xtask::diagnostics::{self, MiriSpec};
    use aoidos_xtask::layering::{self, LayerSpec, LayeringPolicy};
    use aoidos_xtask::paths::Project;
    use aoidos_xtask::tools::{CARGO_DENY, NIGHTLY, Staging};

    type TestCase = (&'static str, fn(&Project) -> Result);

    const TESTS: &[TestCase] = &[
        (
            "miri_separates_libraries_and_binaries",
            miri_separates_libraries_and_binaries,
        ),
        (
            "miri_locked_passes_locked_flag_only_to_test_invocations",
            miri_locked_passes_locked_flag_only_to_test_invocations,
        ),
        (
            "sanitizer_targets_host_and_respects_the_lock",
            sanitizer_targets_host_and_respects_the_lock,
        ),
        (
            "audit_reuses_the_installed_tool_but_checks_each_policy",
            audit_reuses_the_installed_tool_but_checks_each_policy,
        ),
        (
            "audit_locked_passes_locked_flag_to_cargo_deny",
            audit_locked_passes_locked_flag_to_cargo_deny,
        ),
        (
            "layering_check_and_check_locked_toggle_locked_metadata_flag",
            layering_check_and_check_locked_toggle_locked_metadata_flag,
        ),
        (
            "ensure_rustup_components_skips_install_when_already_installed",
            ensure_rustup_components_skips_install_when_already_installed,
        ),
        (
            "coverage_publishes_only_a_valid_summary",
            coverage_publishes_only_a_valid_summary,
        ),
        (
            "missing_binary_does_not_replace_the_previous_cache",
            missing_binary_does_not_replace_the_previous_cache,
        ),
    ];

    pub(super) fn main() -> ExitCode {
        if let Some(root) = env::var_os("KIT_DIAGNOSTIC_CHILD") {
            let tool = env::args_os()
                .next()
                .and_then(|arg0| {
                    Path::new(&arg0)
                        .file_stem()
                        .and_then(|stem| stem.to_str())
                        .map(str::to_owned)
                })
                .unwrap_or_default();
            if matches!(
                tool.as_str(),
                "rustup" | "rustc" | "cargo" | "cargo-deny" | "cargo-llvm-cov"
            ) {
                let args: Vec<String> = env::args().skip(1).collect();
                return match run_fake_tool(&tool, &args) {
                    Ok(code) => code,
                    Err(error) => {
                        eprintln!("fake tool {tool} failed: {error}");
                        ExitCode::from(1)
                    }
                };
            }
            return match run_isolated_case(&root) {
                Ok(()) => ExitCode::SUCCESS,
                Err(error) => {
                    eprintln!("isolated diagnostic test failed: {error}");
                    ExitCode::FAILURE
                }
            };
        }

        let raw_args: Vec<String> = env::args().skip(1).collect();
        let mut list = false;
        let mut exact = false;
        let mut ignored_only = false;
        let mut filters: Vec<&str> = Vec::new();
        let mut skips: Vec<&str> = Vec::new();
        let mut index = 0;
        while index < raw_args.len() {
            let arg = raw_args[index].as_str();
            match arg {
                "--list" => list = true,
                "--exact" => exact = true,
                "--ignored" => ignored_only = true,
                "--skip" => {
                    if let Some(pattern) = raw_args.get(index + 1) {
                        skips.push(pattern.as_str());
                        index += 1;
                    }
                }
                "--test-threads" | "--format" | "--color" | "--logfile" => {
                    index += 1;
                }
                _ if arg.starts_with("--skip=") => {
                    if let Some(pattern) = arg.strip_prefix("--skip=") {
                        skips.push(pattern);
                    }
                }
                _ if arg.starts_with('-') => {}
                _ => filters.push(arg),
            }
            index += 1;
        }

        let matches_pattern = |name: &str, pattern: &str| {
            if exact {
                name == pattern
            } else {
                name.contains(pattern)
            }
        };
        let selected: Vec<TestCase> = if ignored_only {
            Vec::new()
        } else {
            TESTS
                .iter()
                .copied()
                .filter(|(name, _)| {
                    (filters.is_empty()
                        || filters.iter().any(|filter| matches_pattern(name, filter)))
                        && !skips.iter().any(|skip| matches_pattern(name, skip))
                })
                .collect()
        };

        if list {
            for (name, _) in &selected {
                println!("{name}: test");
            }
            return ExitCode::SUCCESS;
        }

        println!("\nrunning {} tests", selected.len());
        let mut passed = 0usize;
        let mut failed = 0usize;
        for (name, _) in selected {
            match spawn_isolated(name) {
                Ok(()) => {
                    println!("test {name} ... ok");
                    passed += 1;
                }
                Err(error) => {
                    eprintln!("test {name} ... FAILED\n{error}");
                    failed += 1;
                }
            }
        }
        let status = if failed == 0 { "ok" } else { "FAILED" };
        println!(
            "\ntest result: {status}. {passed} passed; {failed} failed; 0 ignored; 0 measured"
        );
        if failed == 0 {
            ExitCode::SUCCESS
        } else {
            ExitCode::FAILURE
        }
    }

    fn copy_or_link_exe(source: &Path, destination: &Path) -> Result {
        if fs::hard_link(source, destination).is_err() {
            fs::copy(source, destination)?;
        }
        Ok(())
    }

    fn spawn_isolated(name: &str) -> Result {
        let temp = Staging::create(&env::temp_dir(), "diagnostics")?;
        let dir = temp.path();
        let current_exe = env::current_exe()?;
        for tool in ["rustup", "rustc", "cargo"] {
            copy_or_link_exe(&current_exe, &dir.join(executable_name(tool)))?;
        }
        let mut cmd = Command::new(&current_exe);
        cmd.current_dir(dir)
            .env("KIT_DIAGNOSTIC_CHILD", std::path::absolute(dir)?)
            .env("KIT_DIAGNOSTIC_CASE", name)
            .env("PATH", dir)
            .env("MIRIFLAGS", "should-be-removed");
        let output = cmd.output()?;
        if !output.status.success() {
            return Err(format!(
                "{name} exited with {}:\nstdout: {}\nstderr: {}",
                output.status,
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            )
            .into());
        }
        if !dir.join("trace").is_file() {
            return Err(format!("未执行子进程测试 {name}").into());
        }
        Ok(())
    }

    fn run_isolated_case(root: &std::ffi::OsStr) -> Result {
        let dir = env::current_dir()?;
        assert!(aoidos_platform::same_canonical_path(&dir, Path::new(root)));
        assert!(dir.join(executable_name("rustup")).is_file());
        let name = env::var("KIT_DIAGNOSTIC_CASE")?;
        let (_, body) = TESTS
            .iter()
            .copied()
            .find(|(candidate, _)| *candidate == name)
            .ok_or_else(|| format!("未知测试：{name}"))?;
        body(&Project::from_root(dir))
    }

    fn run_fake_tool(tool: &str, args: &[String]) -> Result<ExitCode> {
        let mut trace = OpenOptions::new().create(true).append(true).open("trace")?;
        if args.is_empty() {
            writeln!(trace, "{tool}")?;
        } else {
            writeln!(trace, "{tool} {}", args.join(" "))?;
        }

        match tool {
            "rustup" => {
                match args.first().map(String::as_str) {
                    Some("show") => println!("stable (default)"),
                    Some("component") if Path::new("installed-components").is_file() => {
                        print!("{}", fs::read_to_string("installed-components")?);
                    }
                    _ => {}
                }
                Ok(ExitCode::SUCCESS)
            }
            "rustc" => {
                println!("host: x86_64-unknown-linux-gnu");
                Ok(ExitCode::SUCCESS)
            }
            "cargo" => run_fake_cargo(args),
            "cargo-llvm-cov" => {
                if args.first().map(String::as_str) == Some("llvm-cov") {
                    assert_eq!(env::var("RUSTUP_TOOLCHAIN")?.as_str(), "stable");
                    let output_path = args
                        .windows(2)
                        .find_map(|pair| (pair[0] == "--output-path").then_some(&pair[1]))
                        .ok_or("cargo-llvm-cov missing --output-path")?;
                    let lines = fs::read_to_string("lines")?;
                    let report = format!(
                        r#"{{"data":[{{"files":[{{"filename":"/demo/src/lib.rs","summary":{{"lines":{lines}}}}}]}}]}}"#
                    );
                    fs::write(output_path, report)?;
                }
                Ok(ExitCode::SUCCESS)
            }
            "cargo-deny" => Ok(ExitCode::SUCCESS),
            _ => Ok(ExitCode::from(42)),
        }
    }

    fn run_fake_cargo(args: &[String]) -> Result<ExitCode> {
        let cwd = env::current_dir()?;
        match args.first().map(String::as_str) {
            Some("miri") => {
                assert!(env::var_os("MIRIFLAGS").is_none());
                let toolchain = env::var("RUSTUP_TOOLCHAIN")?;
                let sysroot =
                    PathBuf::from(env::var_os("MIRI_SYSROOT").ok_or("missing MIRI_SYSROOT")?);
                let target_dir = PathBuf::from(
                    env::var_os("CARGO_TARGET_DIR").ok_or("missing CARGO_TARGET_DIR")?,
                );
                assert_eq!(
                    sysroot,
                    cwd.join(".toolchain").join("miri-sysroot").join(toolchain)
                );
                assert_eq!(target_dir, cwd.join("target").join("miri"));
                Ok(ExitCode::SUCCESS)
            }
            Some("test") => {
                assert_eq!(env::var("CARGO_ENCODED_RUSTFLAGS")?, "-Zsanitizer=address");
                assert_eq!(
                    env::var("CARGO_ENCODED_RUSTDOCFLAGS")?,
                    "-Zsanitizer=address"
                );
                let target_dir = PathBuf::from(
                    env::var_os("CARGO_TARGET_DIR").ok_or("missing CARGO_TARGET_DIR")?,
                );
                assert_eq!(target_dir, cwd.join("target").join("asan"));
                Ok(ExitCode::SUCCESS)
            }
            Some("metadata") => {
                if Path::new("metadata.json").is_file() {
                    print!("{}", fs::read_to_string("metadata.json")?);
                } else {
                    println!(
                        r#"{{"workspace_members":["demo"],"packages":[{{"name":"demo","id":"demo","manifest_path":"/demo/Cargo.toml","targets":[{{"kind":["lib"],"src_path":"/demo/src/lib.rs"}}]}}]}}"#
                    );
                }
                Ok(ExitCode::SUCCESS)
            }
            Some("install") => {
                let root = args
                    .windows(2)
                    .find_map(|pair| (pair[0] == "--root").then_some(&pair[1]))
                    .ok_or("cargo install missing --root")?;
                let crate_name = args.last().ok_or("cargo install missing crate name")?;
                if Path::new("incomplete").is_file() {
                    return Ok(ExitCode::SUCCESS);
                }
                let bin_dir = Path::new(root).join("bin");
                fs::create_dir_all(&bin_dir)?;
                copy_or_link_exe(
                    &env::current_exe()?,
                    &bin_dir.join(executable_name(crate_name)),
                )?;
                Ok(ExitCode::SUCCESS)
            }
            _ => Ok(ExitCode::from(42)),
        }
    }

    fn miri_separates_libraries_and_binaries(project: &Project) -> Result {
        diagnostics::miri(
            project,
            &MiriSpec {
                lib_packages: &["foundation", "platform"],
                bin_targets: &[("cli", "hook"), ("cli", "tool")],
            },
        )?;
        let trace = fs::read_to_string("trace")?;
        assert!(trace.contains(&format!("toolchain install {NIGHTLY}")));
        assert!(trace.contains("--component miri --component rust-src"));
        let commands: Vec<_> = trace
            .lines()
            .filter(|s| s.starts_with("cargo miri"))
            .collect();
        assert_eq!(
            commands,
            [
                "cargo miri setup",
                "cargo miri test -p foundation -p platform --lib",
                "cargo miri test -p cli --bin hook",
                "cargo miri test -p cli --bin tool",
            ]
        );
        Ok(())
    }

    fn miri_locked_passes_locked_flag_only_to_test_invocations(project: &Project) -> Result {
        diagnostics::miri_locked(
            project,
            &MiriSpec {
                lib_packages: &["foundation"],
                bin_targets: &[("cli", "tool")],
            },
        )?;
        let trace = fs::read_to_string("trace")?;
        let commands: Vec<_> = trace
            .lines()
            .filter(|s| s.starts_with("cargo miri"))
            .collect();
        assert_eq!(
            commands,
            [
                "cargo miri setup",
                "cargo miri test --locked -p foundation --lib",
                "cargo miri test --locked -p cli --bin tool",
            ]
        );
        Ok(())
    }

    fn sanitizer_targets_host_and_respects_the_lock(project: &Project) -> Result {
        diagnostics::sanitize(project, &["core", "utils"], true)?;
        let trace = fs::read_to_string("trace")?;
        assert!(trace.contains(
            "cargo test --locked -p core -p utils -Zbuild-std --target x86_64-unknown-linux-gnu"
        ));
        Ok(())
    }

    fn audit_reuses_the_installed_tool_but_checks_each_policy(project: &Project) -> Result {
        for config in ["deny.toml", "strict.toml"] {
            diagnostics::dependency_audit(project, config)?;
        }
        let trace = fs::read_to_string("trace")?;
        assert_eq!(trace.matches("cargo install --locked").count(), 1);
        for config in ["deny.toml", "strict.toml"] {
            assert!(trace.contains(&format!(
                "cargo-deny --all-features --config {config} check --hide-inclusion-graph"
            )));
        }
        Ok(())
    }

    fn audit_locked_passes_locked_flag_to_cargo_deny(project: &Project) -> Result {
        diagnostics::dependency_audit_locked(project, "deny.toml")?;
        let trace = fs::read_to_string("trace")?;
        assert!(trace.contains(
            "cargo-deny --locked --all-features --config deny.toml check --hide-inclusion-graph"
        ));
        Ok(())
    }

    fn layering_check_and_check_locked_toggle_locked_metadata_flag(project: &Project) -> Result {
        const POLICY: LayeringPolicy = LayeringPolicy {
            layers: &[
                LayerSpec {
                    package: "base",
                    rank: 1,
                    allowed: &[],
                    zero_required_dependencies: false,
                },
                LayerSpec {
                    package: "app",
                    rank: 2,
                    allowed: &["base"],
                    zero_required_dependencies: false,
                },
            ],
            forbidden_engine_prefixes: &["bevy"],
            max_engine_free_rank: 1,
            engine_adapters: &["app"],
            forbidden_product_prefixes: &[],
        };
        // app 对 base 省略 path，迫使 layering 触发第二阶段 --all-features 元数据解析。
        fs::write(
            "metadata.json",
            r#"{
                "workspace_members": ["base#1", "app#1"],
                "packages": [
                    {"id": "base#1", "name": "base", "manifest_path": "/repo/base/Cargo.toml", "dependencies": []},
                    {"id": "app#1", "name": "app", "manifest_path": "/repo/app/Cargo.toml", "dependencies": [
                        {"name": "base", "path": null, "kind": null, "optional": false}
                    ]}
                ],
                "resolve": {
                    "nodes": [
                        {"id": "base#1", "deps": []},
                        {"id": "app#1", "deps": [{"pkg": "base#1", "name": "base", "dep_kinds": [{"kind": null, "target": null}]}]}
                    ]
                }
            }"#,
        )?;
        layering::check(project, &POLICY)?;
        layering::check_locked(project, &POLICY)?;
        let trace = fs::read_to_string("trace")?;
        let metadata_calls: Vec<_> = trace
            .lines()
            .filter(|line| line.starts_with("cargo metadata"))
            .collect();
        assert_eq!(
            metadata_calls,
            [
                "cargo metadata --no-deps --format-version 1",
                "cargo metadata --all-features --format-version 1",
                "cargo metadata --locked --no-deps --format-version 1",
                "cargo metadata --locked --all-features --format-version 1",
            ]
        );
        Ok(())
    }

    fn ensure_rustup_components_skips_install_when_already_installed(project: &Project) -> Result {
        fs::write(
            "installed-components",
            "miri-aarch64-apple-darwin\nrust-src\n",
        )?;
        diagnostics::ensure_rustup_components(project, NIGHTLY, &["miri", "rust-src"])?;
        let trace = fs::read_to_string("trace")?;
        assert!(trace.contains(&format!(
            "rustup component list --installed --toolchain {NIGHTLY}"
        )));
        assert!(!trace.contains("toolchain install"), "{trace}");
        Ok(())
    }

    fn coverage_publishes_only_a_valid_summary(project: &Project) -> Result {
        fs::write("lines", r#"{"covered":3,"count":4}"#)?;
        diagnostics::coverage(project, 85.0)?;
        let path = "target/rust-coverage/summary.txt";
        let summary = fs::read_to_string(path)?;
        assert!(
            summary.lines().any(|line| line.contains("demo")
                && line.contains("75.0%")
                && line.contains("-10.0%")),
            "{summary}"
        );
        fs::write("lines", r#"{"covered":3}"#)?;
        let Err(error) = diagnostics::coverage(project, 85.0) else {
            panic!("缺少可执行行数应拒绝报告");
        };
        assert!(error.to_string().contains("lines.count"), "{error}");
        fs::write("lines", r#"{"covered":5,"count":4}"#)?;
        let Err(error) = diagnostics::coverage(project, 85.0) else {
            panic!("不能发布超过 100% 的覆盖率");
        };
        assert!(error.to_string().contains("超出总行数"), "{error}");
        assert_eq!(fs::read_to_string(path)?, summary);
        Ok(())
    }

    fn missing_binary_does_not_replace_the_previous_cache(project: &Project) -> Result {
        let cache = project
            .cache()
            .join("tools")
            .join(CARGO_DENY.crate_name)
            .join(format!("{}-{HOST_OS_NAME}-{HOST_ARCH}", CARGO_DENY.version));
        fs::create_dir_all(&cache)?;
        let marker = cache.join("previous");
        fs::write(&marker, "original")?;
        fs::write("incomplete", "")?;
        let Err(error) = CARGO_DENY.install(project) else {
            panic!("缺少产物时不能发布暂存目录");
        };
        assert!(error.to_string().contains("未生成可执行文件"), "{error}");
        assert_eq!(fs::read_to_string(marker)?, "original");
        assert_eq!(
            fs::read_dir(cache.parent().ok_or("缺少工具目录")?)?.count(),
            1
        );
        Ok(())
    }
}
