//! 通过 Cargo 构建的两个真实二进制验证退出状态、诊断与调度行为。
#![cfg(not(miri))]

use std::env;
use std::fs;
use std::process::Command;

use aoidos_xtask::Result;
use aoidos_xtask::tools::Staging;

const XTASK: &str = env!("CARGO_BIN_EXE_xtask");
const HOOK: &str = env!("CARGO_BIN_EXE_kit-git-hook");

#[test]
fn rejects_invalid_commands_before_starting_tools() -> Result {
    for (args, message) in [
        ("", "用法"),
        ("format --write", "未知 format 参数"),
        ("lint unknown --check", "未知 lint 参数"),
        ("hooks reset", "未知 hooks 参数"),
        ("test-plan --base", "未知参数"),
        ("verify-changed --all", "未知参数"),
        ("quality extra", "不接受额外参数"),
        ("coverage extra", "不接受额外参数"),
        ("ub-check extra", "不接受额外参数"),
        ("dependency-audit extra", "不接受额外参数"),
    ] {
        let output = Command::new(XTASK)
            .args(args.split_whitespace())
            .env("PATH", "")
            .output()?;
        assert_eq!(output.status.code(), Some(1), "{args}: {output:?}");
        assert!(
            String::from_utf8_lossy(&output.stderr).contains(message),
            "{args}: {output:?}"
        );
    }
    let output = Command::new(HOOK).output()?;
    assert_eq!(output.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&output.stderr).contains("无法识别"));
    Ok(())
}

#[test]
fn pre_commit_checks_the_current_branch_and_fails_outside_a_repository() -> Result {
    let temp = Staging::create(&env::temp_dir(), "kit-commit")?;
    let dir = temp.path();
    let hook = dir.join(format!("pre-commit{}", env::consts::EXE_SUFFIX));
    fs::copy(HOOK, &hook)?;
    let run = |exe: &std::path::Path, args: &[&str]| {
        Command::new(exe)
            .args(args)
            .current_dir(dir)
            .env_remove("GIT_DIR")
            .env_remove("GIT_WORK_TREE")
            .env_remove("GIT_COMMON_DIR")
            .env_remove("GIT_INDEX_FILE")
            .env_remove("GIT_CONFIG_COUNT")
            .env_remove("GIT_CONFIG_PARAMETERS")
            .env("GIT_CEILING_DIRECTORIES", env::temp_dir())
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", dir.join("empty"))
            .output()
    };
    let outside = run(&hook, &[])?;
    assert_eq!(outside.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&outside.stderr).contains("读取 Git HEAD 失败"));
    let git = std::path::Path::new("git");
    assert!(run(git, &["init", "-b", "main"])?.status.success());
    let main = run(&hook, &[])?;
    assert_eq!(main.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&main.stderr).contains("main 禁止直接提交"));
    assert!(
        run(git, &["symbolic-ref", "HEAD", "refs/heads/main-fix"])?
            .status
            .success()
    );
    assert!(run(&hook, &[])?.status.success());
    Ok(())
}

#[cfg(unix)]
mod unix {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    // 只替换子进程 PATH 中的工具，避免真实发布、格式化或递归调用 cargo test。
    fn fixture() -> Result<Staging> {
        let temp = Staging::create(&env::temp_dir(), "kit-cli")?;
        let dir = temp.path();
        let metadata = Command::new(env!("CARGO"))
            .args(["metadata", "--locked", "--no-deps", "--format-version", "1"])
            .output()?;
        assert!(metadata.status.success(), "{metadata:?}");
        fs::write(dir.join("metadata"), metadata.stdout)?;
        let cargo = dir.join("cargo");
        fs::write(
            &cargo,
            r#"#!/bin/sh
if [ "$1" = test ]; then
    printf '%s\000' "$@" >> "$CASE/trace"
    printf '\n' >> "$CASE/trace"
else
    echo "$*" >> "$CASE/trace"
fi
case "$1" in
    metadata) /bin/cat "$CASE/metadata" ;;
    build) echo '{"reason":"compiler-artifact","target":{"name":"kit-git-hook"},"executable":"hook"}' ;;
    fmt|clippy|test|format) [ "$1" != "$FAIL" ] || exit 37 ;;
    *) exit 41 ;;
esac
"#,
        )?;
        fs::set_permissions(cargo, fs::Permissions::from_mode(0o755))?;
        Ok(temp)
    }

    fn cli(temp: &Staging) -> Command {
        let mut cmd = Command::new(XTASK);
        cmd.env("CASE", temp.path())
            .env("PATH", temp.path())
            .env_remove("FAIL");
        cmd
    }

    // 用 NUL 保留真实参数边界，允许开关重排，但 -p 必须与包名相邻。
    fn test_commands(log: &str) -> impl Iterator<Item = &str> {
        log.lines().filter_map(|line| line.strip_prefix("test\0"))
    }

    fn feature_test_package(command: &str) -> &str {
        let mut args = command.split_terminator('\0');
        let mut flags = Vec::new();
        let mut package = None;
        while let Some(arg) = args.next() {
            if arg == "-p" {
                assert!(package.is_none(), "重复 -p 参数：{command:?}");
                package = args.next();
            } else {
                flags.push(arg);
            }
        }
        flags.sort_unstable();
        assert_eq!(flags, ["--all-features", "--locked"], "{command:?}");
        package.unwrap_or_else(|| panic!("缺少 -p 包名：{command:?}"))
    }

    #[test]
    fn quality_runs_portable_features_separately_and_stops_on_failure() -> Result {
        let temp = fixture()?;
        let trace = temp.path().join("trace");
        let failure = cli(&temp).arg("quality").env("FAIL", "clippy").output()?;
        assert_eq!(failure.status.code(), Some(37), "{failure:?}");
        let failed = fs::read_to_string(&trace)?;
        assert!(failed.starts_with("fmt --all -- --check\n"));
        let last = failed.lines().last().ok_or("缺少 Clippy 调用")?;
        let flags = last
            .strip_prefix("clippy ")
            .and_then(|args| args.strip_suffix(" -- -D warnings"))
            .ok_or_else(|| format!("Clippy 未按预期终止检查：{failed}"))?;
        let mut flags: Vec<_> = flags.split_whitespace().collect();
        flags.sort_unstable();
        assert_eq!(flags, ["--all-features", "--all-targets", "--workspace"]);
        fs::remove_file(&trace)?;
        let result = cli(&temp).arg("quality").output()?;
        assert!(result.status.success(), "{result:?}");
        let log = fs::read_to_string(trace)?;
        let mut tests = test_commands(&log);
        assert_eq!(tests.next(), Some("--workspace\0"));
        let mut feature_packages: Vec<_> = tests.map(feature_test_package).collect();
        feature_packages.sort_unstable();
        assert_eq!(feature_packages, ["aoidos-platform", "aoidos-xtask"]);
        assert!(log.contains("build --package xtask --bin kit-git-hook"));
        Ok(())
    }

    #[test]
    fn feature_selection_and_lint_subcommands_respect_scope() -> Result {
        let temp = fixture()?;
        for args in [
            "test-features aoidos-platform aoidos-media",
            "lint layering --check",
            "lint clippy --check",
            "hooks check",
            "format",
        ] {
            let output = cli(&temp).args(args.split_whitespace()).output()?;
            assert!(output.status.success(), "{args}: {output:?}");
        }
        let trace = fs::read_to_string(temp.path().join("trace"))?;
        let packages: Vec<_> = test_commands(&trace).map(feature_test_package).collect();
        assert_eq!(packages, ["aoidos-platform"]);
        assert_eq!(trace.matches("clippy --workspace").count(), 1);
        assert!(trace.contains("build --package xtask --bin kit-git-hook"));
        assert!(trace.ends_with("fmt --all\n"));
        Ok(())
    }

    #[test]
    fn unknown_selection_fails_before_running_any_tests() -> Result {
        let temp = fixture()?;
        let output = cli(&temp)
            .args(["test-features", "aoidos-platform", "typo"])
            .output()?;
        assert_eq!(output.status.code(), Some(1));
        assert!(String::from_utf8_lossy(&output.stderr).contains("未知 workspace 包：typo"));
        let log = fs::read_to_string(temp.path().join("trace"))?;
        assert!(test_commands(&log).next().is_none(), "{log}");
        Ok(())
    }

    #[test]
    fn planner_output_matches_incremental_execution() -> Result {
        let temp = fixture()?;
        let git = temp.path().join("git");
        fs::write(
            &git,
            r#"#!/bin/sh
case "$1" in
    rev-parse) test "$4" = 'base^{tree}' || exit 42; echo tree ;;
    diff) printf 'crates/aoidos-foundation/src/foundation.rs\0' ;;
    ls-files) printf 'README.md\0' ;;
    *) exit 41 ;;
esac
"#,
        )?;
        fs::set_permissions(git, fs::Permissions::from_mode(0o755))?;
        let output = cli(&temp).args(["test-plan", "--base", "base"]).output()?;
        assert!(output.status.success(), "{output:?}");
        assert_eq!(
            String::from_utf8(output.stdout)?,
            "changed_files=2\nfull_scope=false\ndocs_only=false\nhooks=false\npackages=aoidos-foundation\n"
        );
        let result = cli(&temp)
            .args(["verify-changed", "--base", "base"])
            .output()?;
        assert!(result.status.success(), "{result:?}");
        let log = fs::read_to_string(temp.path().join("trace"))?;
        assert!(
            log.contains("clippy -p aoidos-foundation --all-targets -- -D warnings"),
            "{log}"
        );
        assert!(log.ends_with("test\0-p\0aoidos-foundation\0\n"), "{log}");
        Ok(())
    }

    #[test]
    fn pre_push_uses_local_cache_unless_overridden_and_forwards_failure() -> Result {
        let temp = fixture()?;
        let dir = temp.path();
        let hook = dir.join("pre-push");
        fs::copy(HOOK, &hook)?;
        let cache = dir.join(".toolchain");
        fs::create_dir_all(cache.join("cargo"))?;
        fs::create_dir_all(cache.join("rustup"))?;
        fs::write(
            dir.join("cargo"),
            "#!/bin/sh\necho \"$*|$CARGO_HOME|$RUSTUP_HOME\"\nexit 13\n",
        )?;
        let mut cmd = Command::new(&hook);
        cmd.current_dir(dir)
            .env("PATH", dir)
            .env_remove("CARGO_HOME")
            .env_remove("RUSTUP_HOME");
        let local = cmd.output()?;
        assert_eq!(local.status.code(), Some(13));
        let cache = cache.canonicalize()?;
        assert_eq!(
            String::from_utf8(local.stdout)?.trim(),
            format!("format --check|{0}/cargo|{0}/rustup", cache.display())
        );
        let custom = cmd
            .env("CARGO_HOME", "custom")
            .env("RUSTUP_HOME", "other")
            .output()?;
        assert_eq!(
            String::from_utf8(custom.stdout)?.trim(),
            "format --check|custom|other"
        );
        fs::remove_file(dir.join("cargo"))?;
        let missing = cmd.output()?;
        assert_eq!(missing.status.code(), Some(1));
        assert!(
            String::from_utf8_lossy(&missing.stderr).contains("启动 cargo format --check 失败")
        );
        Ok(())
    }
}
