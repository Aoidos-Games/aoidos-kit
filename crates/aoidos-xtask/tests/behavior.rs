#![cfg(not(miri))]

//! 对命令、路径、工具缓存和 Git hooks 的隔离行为验证。

#[cfg(unix)]
use std::env;
use std::fs;
#[cfg(unix)]
use std::process::Command;
#[cfg(unix)]
use std::time::Duration;

use aoidos_platform::{HOST_ARCH, HOST_OS_NAME, executable_name};
use aoidos_xtask::{Result, paths::Project, tools};
#[cfg(unix)]
use aoidos_xtask::{command, hooks};

#[cfg(unix)]
fn isolated_hooks(name: &str, body: impl FnOnce(&Project) -> Result) -> Result {
    // 子进程带上独占目录，防止意外继承标记时修改调用方的仓库。
    if let Some(root) = env::var_os("KIT_HOOK_CHILD") {
        let dir = env::current_dir()?;
        assert_eq!(dir, std::path::PathBuf::from(root));
        assert!(dir.join("empty-gitconfig").is_file());
        body(&Project::from_root(dir))?;
        fs::write("checked", name)?;
        return Ok(());
    }

    let fixture = tools::Staging::create(&env::temp_dir(), "hooks-child")?;
    let empty_config = fixture.path().join("empty-gitconfig");
    fs::write(&empty_config, "")?;
    let current_exe = env::current_exe()?;
    let path = env::var_os("PATH").ok_or("PATH is not set")?;
    let mut child = Command::new(current_exe);
    child
        .args(["--exact", name, "--nocapture"])
        .current_dir(fixture.path())
        .env_clear()
        .env("KIT_HOOK_CHILD", fixture.path().canonicalize()?)
        .env("PATH", path)
        .env("GIT_CONFIG_GLOBAL", empty_config)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("CARGO_TARGET_DIR", fixture.path().join("target"));
    for variable in [
        "HOME",
        "CARGO_HOME",
        "RUSTUP_HOME",
        "RUSTUP_TOOLCHAIN",
        "LLVM_PROFILE_FILE",
    ] {
        if let Some(value) = env::var_os(variable) {
            child.env(variable, value);
        }
    }
    let output = child.output()?;
    if !output.status.success() {
        return Err(format!(
            "隔离 hooks 子测试 {name} 失败：{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        )
        .into());
    }
    assert_eq!(fs::read_to_string(fixture.path().join("checked"))?, name);
    Ok(())
}

#[cfg(unix)]
#[test]
fn command_captures_success_and_failure_diagnostics() -> Result {
    let success = command::output(Command::new("sh").args(["-c", "printf out; printf err >&2"]))?;
    assert_eq!(success.stdout, b"out");
    assert_eq!(success.stderr, b"err");

    let error = match command::output(
        Command::new("sh").args(["-c", "printf useful-out; printf useful-err >&2; exit 7"]),
    ) {
        Err(error) => error,
        Ok(_) => return Err("expected command failure".into()),
    };
    let failure = error
        .downcast_ref::<command::Failure>()
        .ok_or("command failure should retain its structured error")?;
    assert_eq!(failure.status.code(), Some(7));
    let rendered = failure.to_string();
    assert!(rendered.contains("useful-out"));
    assert!(rendered.contains("useful-err"));

    let start_error = match command::run(&mut Command::new("/definitely/missing/aoidos-command")) {
        Err(error) => error.to_string(),
        Ok(()) => return Err("expected a command start error".into()),
    };
    assert!(start_error.contains("Could not start"));
    Ok(())
}

#[cfg(unix)]
#[test]
fn command_reports_nonzero_and_timeout() -> Result {
    let mut failed = Command::new("sh");
    failed.args(["-c", "exit 9"]);
    let error = match command::run(&mut failed) {
        Err(error) => error,
        Ok(()) => return Err("expected nonzero command status".into()),
    };
    assert_eq!(
        error
            .downcast_ref::<command::Failure>()
            .ok_or("command failure should retain its structured error")?
            .status
            .code(),
        Some(9)
    );

    let mut slow = Command::new("sh");
    slow.args(["-c", "sleep 3"]);
    let error = match command::timed(&mut slow, Duration::from_millis(100)) {
        Err(error) => error.to_string(),
        Ok(()) => return Err("expected command timeout".into()),
    };
    assert!(error.contains("timed out") || error.contains("timeout"));
    Ok(())
}

#[test]
fn project_commands_use_fixture_root_and_reject_mismatched_local_cache() -> Result {
    let fixture = tools::Staging::create(&std::env::temp_dir(), "paths")?;
    let project = Project::from_root(fixture.path().to_path_buf());
    assert_eq!(project.root(), fixture.path());
    assert_eq!(project.cache(), fixture.path().join(".toolchain"));
    assert_eq!(
        project.command("sh").get_current_dir(),
        Some(fixture.path())
    );

    let error = match project.require_local_toolchain() {
        Err(error) => error.to_string(),
        Ok(_) => return Err("fixture cache unexpectedly matched the local toolchain".into()),
    };
    assert!(error.contains("Set CARGO_HOME=") || error.contains("Set RUSTUP_HOME="));
    Ok(())
}

#[test]
fn staging_cleans_up_and_install_lock_can_be_reacquired() -> Result {
    let fixture = tools::Staging::create(&std::env::temp_dir(), "tools")?;
    let project = Project::from_root(fixture.path().to_path_buf());
    let parent = fixture.path().join("stage");
    let path = {
        let staging = tools::Staging::create(&parent, "unit")?;
        assert!(staging.path().is_dir());
        staging.path().to_path_buf()
    };
    assert!(!path.exists(), "dropping staging removes its directory");

    let lock_path = fixture.path().join(".toolchain/locks/example.lock");
    {
        let _lock = tools::install_lock(&project, "example")?;
        assert!(lock_path.is_file());
    }
    drop(tools::install_lock(&project, "example")?);
    Ok(())
}

#[test]
fn staging_isolates_concurrent_attempts_and_cleans_interrupted_staging() -> Result {
    let root = tools::Staging::create(&std::env::temp_dir(), "aoidos interrupted install")?;
    let earlier = tools::Staging::create(root.path(), "same-tool")?;
    let earlier_path = earlier.path().to_path_buf();
    fs::write(earlier.path().join("in-progress"), b"partial")?;

    let retry = tools::Staging::create(root.path(), "same-tool")?;
    let retry_path = retry.path().to_path_buf();
    assert_ne!(earlier_path, retry_path);

    let installed = root.path().join("same-tool");
    fs::write(retry.path().join(".complete"), b"verified")?;
    fs::rename(retry.path(), &installed)?;
    drop(retry);

    assert_eq!(fs::read(earlier.path().join("in-progress"))?, b"partial");
    assert_eq!(fs::read(installed.join(".complete"))?, b"verified");
    assert!(!retry_path.exists());

    drop(earlier);
    assert!(!earlier_path.exists());
    assert_eq!(fs::read(installed.join(".complete"))?, b"verified");
    Ok(())
}

#[test]
fn staging_failure_preserves_previous_install_and_cleans_up_before_retry() -> Result {
    let root = tools::Staging::create(&std::env::temp_dir(), "aoidos 工具")?;
    let installed = root.path().join("install");
    fs::create_dir_all(&installed)?;
    fs::write(installed.join("previous"), "old installation")?;

    let staging = tools::Staging::create(root.path(), "install")?;
    let staging_path = staging.path().to_path_buf();
    let error = staging
        .publish(&installed, |directory| {
            fs::write(directory.join("partial.zip"), b"incomplete download")?;
            Err("simulated preparation failure".into())
        })
        .err()
        .ok_or("failed preparation was unexpectedly accepted")?;
    assert!(
        error.to_string().contains("simulated preparation failure"),
        "actual error: {error}"
    );
    assert_eq!(
        fs::read_to_string(installed.join("previous"))?,
        "old installation"
    );
    assert!(!staging_path.exists());

    let retry = tools::Staging::create(root.path(), "install")?;
    let retry_path = retry.path().to_path_buf();
    retry.publish(&installed, |directory| {
        fs::write(directory.join(".complete"), b"hi")?;
        Ok(())
    })?;
    assert_eq!(fs::read(installed.join(".complete"))?, b"hi");
    assert!(!installed.join("previous").exists());
    assert!(!retry_path.exists());
    Ok(())
}

#[test]
fn tool_install_reuses_an_existing_cached_executable() -> Result {
    let fixture = tools::Staging::create(&std::env::temp_dir(), "tool-cache")?;
    let project = Project::from_root(fixture.path().to_path_buf());
    let tool = tools::CargoTool {
        crate_name: "fixture-tool",
        binary_name: "fixture-tool",
        version: "1.2.3",
    };
    let cached = project
        .cache()
        .join("tools/fixture-tool")
        .join(format!("1.2.3-{HOST_OS_NAME}-{HOST_ARCH}"))
        .join("bin")
        .join(executable_name("fixture-tool"));
    fs::create_dir_all(cached.parent().ok_or("cache path has no parent")?)?;
    fs::write(&cached, b"cached executable")?;

    assert_eq!(tool.install(&project)?, cached);
    assert_eq!(fs::read(cached)?, b"cached executable");
    Ok(())
}

#[cfg(unix)]
#[test]
fn hooks_build_and_install_only_into_a_temporary_git_repository() -> Result {
    isolated_hooks(
        "hooks_build_and_install_only_into_a_temporary_git_repository",
        |project| {
            fs::write(
                project.root().join("Cargo.toml"),
                "[package]\nname = \"hook-fixture\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
            )?;
            fs::create_dir_all(project.root().join("src/bin"))?;
            fs::write(
                project.root().join("src/bin/hook-fixture.rs"),
                "fn main() {}\n",
            )?;
            let git_init = project.command("git").args(["init", "--quiet"]).status()?;
            assert!(git_init.success());

            hooks::check_build(project, "hook-fixture", "hook-fixture", false)?;
            hooks::install(project, "hook-fixture", "hook-fixture", false)?;

            assert!(project.root().join(".githooks/pre-commit").is_file());
            assert!(project.root().join(".githooks/pre-push").is_file());
            let configured = project
                .command("git")
                .args(["config", "--local", "--get", "core.hooksPath"])
                .output()?;
            assert!(configured.status.success());
            assert_eq!(configured.stdout, b".githooks\n");
            hooks::install(project, "hook-fixture", "hook-fixture", true)?;
            Ok(())
        },
    )
}

#[cfg(unix)]
#[test]
fn hooks_refuse_a_custom_path_in_fixture_configuration() -> Result {
    isolated_hooks(
        "hooks_refuse_a_custom_path_in_fixture_configuration",
        |project| {
            let init = project.command("git").args(["init", "--quiet"]).status()?;
            assert!(init.success());
            let set_path = project
                .command("git")
                .args(["config", "--local", "core.hooksPath", "custom-hooks"])
                .status()?;
            assert!(set_path.success());

            let error = match hooks::install(project, "unused-package", "unused-binary", false) {
                Err(error) => error.to_string(),
                Ok(()) => return Err("expected custom hooks path to be rejected".into()),
            };
            assert!(error.contains("已配置其他 Git hooksPath"));
            assert!(!project.root().join(".githooks").exists());
            Ok(())
        },
    )
}
