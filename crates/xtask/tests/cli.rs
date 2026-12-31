//! 通过 Cargo 构建的两个真实二进制验证退出状态、诊断与调度行为。
#![cfg(not(miri))]

use std::env;
use std::fs;
use std::process::Command;

use yuki_platform::staging::Staging;
use yuki_xtask::Result;

const XTASK: &str = env!("CARGO_BIN_EXE_xtask");
const HOOK: &str = env!("CARGO_BIN_EXE_kit-git-hook");

#[test]
fn rejects_invalid_commands_before_starting_tools() -> Result {
    for (args, message) in [
        ("", "用法"),
        ("format --write", "未知 format 参数"),
        ("lint unknown --check", "未知 lint 参数"),
        ("lint clippy --package", "未知 lint 参数"),
        ("lint clippy --package aoidos-platform", "未知 lint 参数"),
        ("hooks", "用法"),
        ("hooks reset", "未知 hooks 参数"),
        ("test-plan --base", "未知参数"),
        ("test-plan --base -bad", "未知参数"),
        ("test-plan --force-full", "未知参数"),
        ("test-plan --ci --unknown", "未知参数"),
        ("test-rust", "未知 test-rust 参数"),
        ("test-rust missing-pkg", "未知 workspace 包：missing-pkg"),
        (
            "lint clippy --package missing-pkg --check",
            "未知 workspace 包：missing-pkg",
        ),
        (
            "test-features aoidos-platform typo",
            "未知 workspace 包：typo",
        ),
        ("test-rust --workspace extra", "未知 test-rust 参数"),
        ("verify-changed --all", "未知参数"),
        ("quality extra", "不接受额外参数"),
        ("coverage extra", "不接受额外参数"),
        ("ub-check extra", "未知或重复 ub-check 参数"),
        ("ub-check --packages=", "Miri 包名不能为空"),
        ("ub-check --packages=aoidos-media,", "Miri 包名不能为空"),
        (
            "ub-check --packages=aoidos-media,unknown",
            "未知 Miri 包：unknown",
        ),
        ("ub-check --packages=xtask,xtask", "重复的 Miri 包：xtask"),
        (
            "ub-check --packages=xtask --packages=aoidos-media",
            "未知或重复 ub-check 参数",
        ),
        ("ub-check --quick --quick", "未知或重复 ub-check 参数"),
        ("ub-check --isolated --isolated", "未知或重复 ub-check 参数"),
        ("provision --unknown", "未知或重复 provision 参数"),
        (
            "provision --cache-info --cache-info",
            "重复的 provision 参数",
        ),
        ("provision --quality --quality", "重复的 provision 参数"),
        (
            "provision --cache-info",
            "--cache-info 需要且仅接受一个工具",
        ),
        (
            "provision --cache-info --quality --miri",
            "--cache-info 需要且仅接受一个工具",
        ),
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

#[test]
fn cache_info_exposes_repo_relative_paths_without_provisioning() -> Result {
    for (flag, prefix, directory) in [
        ("--miri", "miri-", ".toolchain/miri"),
        ("--quality", "cargo-", ".toolchain/tools/cargo-deny"),
    ] {
        let output = Command::new(XTASK)
            .args(["provision", flag, "--cache-info"])
            .env("PATH", "")
            .output()?;
        assert!(output.status.success(), "{output:?}");
        let stdout = String::from_utf8(output.stdout)?;
        let mut lines = stdout.lines();
        let key = lines
            .next()
            .and_then(|s| s.strip_prefix("key="))
            .ok_or("缺少缓存键")?;
        let path = lines
            .next()
            .and_then(|s| s.strip_prefix("path="))
            .ok_or("缺少缓存目录")?;
        assert!(key.starts_with(prefix), "{key}");
        assert!(std::path::Path::new(path).starts_with(directory), "{path}");
        assert_eq!(lines.next(), None);
    }
    Ok(())
}

#[test]
fn ci_test_plan_emits_l1_l2_json_and_miri_flag() -> Result {
    use std::io::Write;
    use std::process::Stdio;

    // 使用真实锁定的工作区，在所有宿主上核对命令行、标准输入与输出的交接。
    let plan = |args: &[&str], paths: &[u8]| -> Result<String> {
        let mut child = Command::new(XTASK)
            .args(["test-plan", "--ci"])
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;
        child.stdin.take().ok_or("缺少标准输入")?.write_all(paths)?;
        let output = child.wait_with_output()?;
        assert!(output.status.success(), "{output:?}");
        Ok(String::from_utf8(output.stdout)?)
    };
    let package = plan(&[], b"crates/aoidos-platform/src/path.rs\n")?;
    for line in [
        "full_scope=false",
        "packages=[\"aoidos-platform\"]",
        "packages_l1=[\"aoidos-platform\"]",
        "packages_l2=[]",
        "miri=true",
    ] {
        assert!(package.lines().any(|item| item == line), "{package}");
    }

    let assert_full = |output: &str| {
        for expected in [
            "full_scope=true",
            r#"packages=["aoidos-foundation","aoidos-media","aoidos-platform","xtask"]"#,
            "packages_l1=[]",
            r#"packages_l2=["aoidos-foundation","aoidos-media","aoidos-platform","xtask"]"#,
            "miri=true",
        ] {
            assert!(
                output.lines().any(|line| line == expected),
                "缺少 {expected}，实际计划为 {output}"
            );
        }
    };
    for args in [&["--force-full"][..], &[]] {
        assert_full(&plan(args, b"")?);
    }
    let tools = plan(&[], b"crates/xtask/src/policy.rs\n")?;
    for line in ["packages=[\"xtask\"]", "miri=true"] {
        assert!(tools.lines().any(|item| item == line), "{tools}");
    }
    let docs = plan(&[], b"README.md\nLICENSE\n")?;
    for line in ["docs_only=true", "packages=[]", "miri=false"] {
        assert!(docs.lines().any(|item| item == line), "{docs}");
    }
    for path in [
        ".github/actions/linux-apt-install/action.yml",
        ".github/scripts/media-linux-x64.sha256",
        ".github/scripts/media-macos-arm64.sha256",
    ] {
        assert_full(&plan(&[], path.as_bytes())?);
    }
    Ok(())
}

#[cfg(unix)]
mod unix {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    // 只替换子进程 PATH 中的工具，并缓存 cargo metadata 输出避免每个测试重复启动 Cargo。
    fn fixture() -> Result<Staging> {
        use std::sync::OnceLock;
        static METADATA: OnceLock<Vec<u8>> = OnceLock::new();

        let temp = Staging::create(&env::temp_dir(), "kit-cli")?;
        let dir = temp.path();
        let metadata = match METADATA.get() {
            Some(bytes) => bytes.as_slice(),
            None => {
                let output = Command::new(env!("CARGO"))
                    .args(["metadata", "--locked", "--format-version", "1"])
                    .output()?;
                assert!(output.status.success(), "{output:?}");
                METADATA.get_or_init(|| output.stdout).as_slice()
            }
        };
        fs::write(dir.join("metadata"), metadata)?;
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
    fmt|clippy|test|check|format) [ "$1" != "$FAIL" ] || exit 37 ;;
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
            .env_remove("FAIL")
            .env_remove("CHANGED");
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
        assert_eq!(
            flags,
            ["--all-features", "--all-targets", "--locked", "--workspace"]
        );
        fs::remove_file(&trace)?;
        let result = cli(&temp).arg("quality").output()?;
        assert!(result.status.success(), "{result:?}");
        let log = fs::read_to_string(trace)?;
        let mut tests = test_commands(&log);
        assert_eq!(tests.next(), Some("--locked\0--workspace\0"));
        let mut feature_packages: Vec<_> = tests.map(feature_test_package).collect();
        feature_packages.sort_unstable();
        assert_eq!(feature_packages, ["aoidos-platform"]);
        assert!(log.contains("build --locked --package xtask --bin kit-git-hook"));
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
        assert_eq!(trace.matches("clippy --locked --workspace").count(), 1);
        assert!(trace.contains("build --locked --package xtask --bin kit-git-hook"));
        assert!(trace.ends_with("fmt --all\n"));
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
    diff|ls-files) if [ "${CHANGED:-}" = clean ]; then exit 0; fi
        if [ "$1" = diff ]; then
            printf '%s\0' "${CHANGED:-crates/aoidos-foundation/src/foundation.rs}"
        else
            printf 'README.md\0'
        fi ;;
    *) exit 41 ;;
esac
"#,
        )?;
        fs::set_permissions(git, fs::Permissions::from_mode(0o755))?;
        let clean = cli(&temp)
            .args(["verify-changed", "--base", "base"])
            .env("CHANGED", "clean")
            .output()?;
        assert!(clean.status.success(), "{clean:?}");
        assert!(
            !temp.path().join("trace").exists(),
            "干净工作树不应调用 Cargo"
        );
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
            log.contains(
                "clippy --locked -p aoidos-foundation --all-features --all-targets -- -D warnings"
            ),
            "{log}"
        );
        assert!(
            log.ends_with("test\0--locked\0-p\0aoidos-foundation\0\n"),
            "{log}"
        );

        // 全量回退也只给可移植包追加全 feature 链接，并且分层与规划只读一次元数据。
        let trace = temp.path().join("trace");
        fs::remove_file(&trace)?;
        let full = cli(&temp)
            .args(["verify-changed", "--base", "base"])
            .env("CHANGED", "Cargo.lock")
            .output()?;
        assert!(full.status.success(), "{full:?}");
        let log = fs::read_to_string(&trace)?;
        assert_eq!(log.matches("metadata ").count(), 1, "{log}");
        let mut tests = test_commands(&log);
        assert_eq!(tests.next(), Some("--locked\0--workspace\0"));
        assert_eq!(
            tests.map(feature_test_package).collect::<Vec<_>>(),
            ["aoidos-platform"]
        );

        fs::remove_file(&trace)?;
        let failed = cli(&temp)
            .args(["verify-changed", "--base", "base"])
            .env("CHANGED", "crates/aoidos-media/src/types/pcm.rs")
            .env("FAIL", "clippy")
            .output()?;
        assert_eq!(failed.status.code(), Some(37));
        let log = fs::read_to_string(&trace)?;
        assert!(log.contains("clippy --locked -p aoidos-media --all-features"));
        assert!(test_commands(&log).next().is_none());
        Ok(())
    }

    #[test]
    fn locked_clippy_and_test_rust_respect_package_and_portable_features() -> Result {
        let temp = fixture()?;
        for args in [
            "lint clippy --package aoidos-platform --check",
            "lint clippy --package aoidos-media --check",
            "test-rust aoidos-platform",
            "test-rust aoidos-media",
            "test-rust aoidos-platform aoidos-foundation",
            "test-rust --workspace",
        ] {
            let output = cli(&temp).args(args.split_whitespace()).output()?;
            assert!(output.status.success(), "{args}: {output:?}");
        }
        let trace = fs::read_to_string(temp.path().join("trace"))?;
        assert!(
            trace.contains("clippy --locked -p aoidos-platform --all-targets -- -D warnings"),
            "{trace}"
        );
        assert!(
            trace.contains(
                "clippy --locked -p aoidos-platform --all-features --all-targets -- -D warnings"
            ),
            "{trace}"
        );
        assert!(
            trace.contains("clippy --locked -p aoidos-media --all-targets -- -D warnings"),
            "{trace}"
        );
        assert!(
            !trace.contains("clippy --locked -p aoidos-media --all-features"),
            "{trace}"
        );
        assert!(
            trace.contains("check --locked --benches -p aoidos-platform"),
            "{trace}"
        );
        assert!(
            trace.contains("test\0--locked\0-p\0aoidos-platform\0\n"),
            "{trace}"
        );
        assert!(
            trace.contains("test\0--locked\0-p\0aoidos-platform\0--all-features\0\n"),
            "{trace}"
        );
        assert!(
            !trace.contains("test\0--locked\0-p\0aoidos-media\0--all-features\0\n"),
            "{trace}"
        );
        assert!(
            trace.contains("check --locked --benches -p aoidos-platform -p aoidos-foundation"),
            "{trace}"
        );
        assert!(
            trace.contains("check --locked --benches --workspace"),
            "{trace}"
        );
        assert!(trace.contains("test\0--locked\0--workspace\0\n"), "{trace}");

        Ok(())
    }

    #[test]
    fn pre_push_uses_local_cache_unless_overridden_and_forwards_failure() -> Result {
        let temp = Staging::create(&env::temp_dir(), "kit-cli")?;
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
        fs::set_permissions(dir.join("cargo"), fs::Permissions::from_mode(0o755))?;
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
