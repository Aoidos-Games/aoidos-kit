//! 只替换外部工具，实际执行诊断调度、缓存发布及报告解析。子进程独占 PATH。
#![cfg(all(unix, not(miri)))]

use std::env;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::process::Command;

use aoidos_xtask::Result;
use aoidos_xtask::diagnostics::{self, MiriSpec};
use aoidos_xtask::paths::Project;
use aoidos_xtask::tools::{NIGHTLY, Staging};

fn isolated(name: &str, body: impl FnOnce(&Project) -> Result) -> Result {
    if let Some(root) = env::var_os("KIT_DIAGNOSTIC_CHILD") {
        let dir = env::current_dir()?;
        assert_eq!(dir, std::path::PathBuf::from(root));
        assert!(dir.join("rustup").is_file());
        return body(&Project::from_root(dir));
    }
    let temp = Staging::create(&env::temp_dir(), "diagnostics")?;
    let dir = temp.path();
    for (tool, script) in [
        (
            "rustup",
            "if [ \"$1\" = show ]; then echo 'stable (default)'; fi",
        ),
        ("rustc", "echo 'host: x86_64-unknown-linux-gnu'"),
        ("cargo", include_str!("fixtures/diagnostic-cargo.sh")),
    ] {
        let path = dir.join(tool);
        fs::write(
            &path,
            format!("#!/bin/sh\nset -eu\necho \"{tool} $*\" >> trace\n{script}\n"),
        )?;
        fs::set_permissions(path, fs::Permissions::from_mode(0o755))?;
    }
    let output = Command::new(env::current_exe()?)
        .args(["--exact", name, "--nocapture"])
        .current_dir(dir)
        .env("KIT_DIAGNOSTIC_CHILD", dir.canonicalize()?)
        .env("PATH", dir)
        .env("MIRIFLAGS", "should-be-removed")
        .output()?;
    assert!(output.status.success(), "{name}: {output:?}");
    assert!(dir.join("trace").is_file(), "未执行子进程测试 {name}");
    Ok(())
}

#[test]
fn miri_separates_libraries_and_binaries() -> Result {
    isolated("miri_separates_libraries_and_binaries", |project| {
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
    })
}

#[test]
fn sanitizer_targets_host_and_respects_the_lock() -> Result {
    isolated("sanitizer_targets_host_and_respects_the_lock", |project| {
        diagnostics::sanitize(project, &["core", "utils"], true)?;
        let trace = fs::read_to_string("trace")?;
        assert!(trace.contains(
            "cargo test --locked -p core -p utils -Zbuild-std --target x86_64-unknown-linux-gnu"
        ));
        Ok(())
    })
}

#[test]
fn audit_reuses_the_installed_tool_but_checks_each_policy() -> Result {
    isolated(
        "audit_reuses_the_installed_tool_but_checks_each_policy",
        |project| {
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
        },
    )
}

#[test]
fn coverage_publishes_only_a_valid_summary() -> Result {
    isolated("coverage_publishes_only_a_valid_summary", |project| {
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
    })
}

#[test]
fn missing_binary_does_not_replace_the_previous_cache() -> Result {
    isolated(
        "missing_binary_does_not_replace_the_previous_cache",
        |project| {
            use aoidos_platform::{HOST_ARCH, HOST_OS_NAME};
            use aoidos_xtask::tools::CARGO_DENY;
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
        },
    )
}
