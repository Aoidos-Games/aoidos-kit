use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use super::*;

static NEXT_TEMP_DIR_ID: AtomicU64 = AtomicU64::new(0);

/// 带唯一计数器的临时测试目录，离开作用域时自动清理。
struct TempDir(PathBuf);

impl TempDir {
    fn create() -> io::Result<Self> {
        loop {
            let id = NEXT_TEMP_DIR_ID.fetch_add(1, Ordering::Relaxed);
            let path = env::temp_dir().join(format!("aoidos 进程 {}-{id}", std::process::id()));
            match fs::create_dir(&path) {
                Ok(()) => return Ok(Self(path)),
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
                Err(error) => return Err(error),
            }
        }
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn short_command(exit_code: &str) -> Command {
    #[cfg(unix)]
    let command = {
        let mut command = Command::new("/bin/sh");
        command.args(["-c", &format!("exit {exit_code}")]);
        command
    };
    #[cfg(windows)]
    let command = {
        let mut command = Command::new("cmd.exe");
        command.args(["/D", "/C", "exit", exit_code]);
        command
    };
    command
}

#[test]
fn background_and_timeout_runner_reap_successful_commands() -> io::Result<()> {
    let mut background = short_command("0");
    let status = spawn_background(&mut background)?.wait()?;
    assert_eq!(status.code(), Some(0));

    let mut timed = short_command("23");
    let status = run_with_timeout(&mut timed, Duration::from_secs(2))?;
    assert_eq!(status.code(), Some(23));
    Ok(())
}

#[test]
fn command_start_errors_are_returned_without_fabricated_status() {
    let missing = std::env::temp_dir()
        .join(format!("aoidos-missing-{}", std::process::id()))
        .join("no-binary");
    for kind in [
        spawn_background(&mut Command::new(&missing))
            .err()
            .map(|e| e.kind()),
        run_with_timeout(&mut Command::new(&missing), Duration::from_secs(1))
            .err()
            .map(|e| e.kind()),
        exec_or_wait(&mut Command::new(&missing))
            .err()
            .map(|e| e.kind()),
    ] {
        assert_eq!(kind, Some(io::ErrorKind::NotFound));
    }
}

#[cfg(unix)]
#[test]
fn forwarded_exit_code_distinguishes_signals_from_stopped_processes() {
    use std::os::unix::process::ExitStatusExt;

    assert_eq!(
        forwarded_exit_code(&ExitStatus::from_raw(64), ExitCode::from(4)),
        ExitCode::from(192)
    );
    assert_eq!(
        forwarded_exit_code(&ExitStatus::from_raw(0x7f), ExitCode::from(4)),
        ExitCode::from(4)
    );
}

#[test]
fn process_fixture() -> io::Result<()> {
    match env::var("AOIDOS_TEST_CHILD").as_deref() {
        Ok("stall") => {
            let directory = env::var_os("AOIDOS_TEST_PROCESS_DIRECTORY")
                .ok_or_else(|| io::Error::other("missing test directory"))?;
            let mut grandchild = child("grandchild")?.current_dir(directory).spawn()?;
            grandchild.wait()?;
        }
        Ok("grandchild") => {
            let lock = fs::File::create("active.lock")?;
            lock.lock()?;
            fs::write("ready", "")?;
            thread::sleep(Duration::from_secs(30));
        }
        _ => {}
    }
    Ok(())
}

#[test]
fn timed_commands_terminate_the_stalled_process_tree() -> io::Result<()> {
    // 常规环境下 2 秒足够子/孙进程就绪；若高负载导致启动未完成，则放大超时重试一次，避免 2 秒启动竞争。
    let mut last_diagnostic = String::new();
    for timeout in [Duration::from_secs(2), Duration::from_secs(6)] {
        let directory = TempDir::create()?;
        let mut process = child("stall")?;
        process.env("AOIDOS_TEST_PROCESS_DIRECTORY", directory.path());
        let error = run_with_timeout(&mut process, timeout)
            .err()
            .ok_or_else(|| io::Error::other("child should time out"))?;
        assert_eq!(error.kind(), io::ErrorKind::TimedOut);
        let diagnostic = error.to_string();
        assert!(diagnostic.contains("timed out"), "{diagnostic}");

        if !directory.path().join("ready").is_file() {
            last_diagnostic = diagnostic;
            continue;
        }
        assert!(
            wait_for_lock_release(
                &directory.path().join("active.lock"),
                Duration::from_secs(5),
            )?,
            "the grandchild must release its lock ({diagnostic})"
        );
        return Ok(());
    }
    Err(io::Error::other(format!(
        "grandchild did not become ready before timeout: {last_diagnostic}"
    )))
}

fn wait_for_lock_release(lock_path: &Path, wait: Duration) -> io::Result<bool> {
    let lock = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(lock_path)?;
    let started = Instant::now();
    loop {
        if lock.try_lock().is_ok() {
            return Ok(true);
        }
        if started.elapsed() >= wait {
            return Ok(false);
        }
        thread::sleep(Duration::from_millis(10));
    }
}

fn child(mode: &str) -> io::Result<Command> {
    let mut child = Command::new(env::current_exe()?);
    child
        .args([
            "--exact",
            "process::more_tests::process_fixture",
            "--nocapture",
        ])
        .env("AOIDOS_TEST_CHILD", mode);
    Ok(child)
}
