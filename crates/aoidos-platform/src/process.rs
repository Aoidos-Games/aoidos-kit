//! 宿主平台的进程执行与退出状态转换。

use std::io;
use std::process::{Child, Command, ExitCode, ExitStatus, Stdio};
use std::thread;
use std::time::{Duration, Instant};

/// 启动由调用方负责停止和回收的后台子进程。Windows 下不创建控制台窗口。
///
/// # Errors
/// 子进程无法启动时返回底层 I/O 错误。
pub fn spawn_background(command: &mut Command) -> io::Result<Child> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command.spawn()
}

/// 将子进程状态转换为当前进程的退出码。
///
/// 普通退出码保留低 8 位；Unix 信号退出转换为 `128 + signal` 并饱和到 255；
/// 其他无法表示的状态使用调用方提供的回退码。
pub fn forwarded_exit_code(status: &ExitStatus, fallback: ExitCode) -> ExitCode {
    if let Some(code) = status.code() {
        return ExitCode::from((code & 0xff) as u8);
    }

    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt;
        if let Some(signal) = status.signal() {
            return ExitCode::from(128u16.saturating_add(signal.max(0) as u16).min(255) as u8);
        }
    }

    fallback
}

/// 在 Unix 上以当前进程替换方式执行命令，在其他平台等待命令结束。
///
/// Unix 替换成功后不会返回；替换失败时返回操作系统错误。其他平台返回子进程状态。
///
/// # Errors
/// 命令无法执行时返回底层 I/O 错误。
pub fn exec_or_wait(command: &mut Command) -> io::Result<ExitStatus> {
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        Err(command.exec())
    }
    #[cfg(not(unix))]
    {
        command.status()
    }
}

/// 在给定超时内运行子进程。首次到达截止时间的轮询会查询进程状态；
/// 已观察到退出时返回其状态，仍运行时终止进程树并返回 `TimedOut`。
///
/// Unix 下会将子进程放入独立进程组以便整树清理；Windows 下调用 `taskkill.exe /F /T /PID`。
///
/// # Errors
/// 子进程启动失败、状态查询失败或执行超时时返回底层 I/O 错误。
pub fn run_with_timeout(command: &mut Command, timeout: Duration) -> io::Result<ExitStatus> {
    let started = Instant::now();
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    let mut child = command.stdin(Stdio::null()).spawn()?;
    wait_for_child(&mut child, started, timeout)
}

fn wait_for_child(
    child: &mut Child,
    started: Instant,
    timeout: Duration,
) -> io::Result<ExitStatus> {
    const POLL_INTERVAL: Duration = Duration::from_millis(10);

    loop {
        let at_deadline = started.elapsed() >= timeout;
        match child.try_wait() {
            Ok(Some(status)) => return Ok(status),
            Ok(None) if at_deadline => {
                return Err(abort_child(
                    child,
                    io::Error::new(
                        io::ErrorKind::TimedOut,
                        format!("process timed out after {timeout:?}"),
                    ),
                ));
            }
            Ok(None) => {}
            Err(error) => return Err(abort_child(child, error)),
        }

        // 确保在截止时间查询一次状态，即使上一次查询恰好跨过截止时间。
        thread::sleep(POLL_INTERVAL.min(timeout.saturating_sub(started.elapsed())));
    }
}

fn abort_child(child: &mut Child, error: io::Error) -> io::Error {
    match stop_process_tree(child) {
        Ok(()) => error,
        Err(cleanup) => io::Error::new(
            error.kind(),
            format!("{error}; process cleanup failed: {cleanup}"),
        ),
    }
}

fn stop_process_tree(child: &mut Child) -> io::Result<()> {
    let pid = child.id();
    let (program, output) = if cfg!(windows) {
        (
            "taskkill.exe",
            Command::new("taskkill.exe")
                .args(["/F", "/T", "/PID", &pid.to_string()])
                .output(),
        )
    } else {
        (
            "/bin/kill",
            Command::new("/bin/kill")
                .args(["-KILL", "--", &format!("-{pid}")])
                .output(),
        )
    };
    let tree_error = match output {
        Ok(output) if output.status.success() => return child.wait().map(|_| ()),
        Ok(output) => format!(
            "{program} could not stop process tree {pid} ({}): {}",
            output.status,
            String::from_utf8_lossy(&output.stderr).trim_end()
        ),
        Err(error) => format!("could not start {program} for process tree {pid}: {error}"),
    };

    // 整树清理失败后仍尝试回收直接子进程，并保留完整的诊断。
    let fallback = match child.kill() {
        Ok(()) => child.wait().map(|_| ()),
        Err(kill_error) => match child.try_wait() {
            Ok(Some(_)) => Ok(()),
            Ok(None) => Err(kill_error),
            Err(wait_error) => Err(io::Error::other(format!("{kill_error}; {wait_error}"))),
        },
    };
    match fallback {
        Ok(()) => Err(io::Error::other(tree_error)),
        Err(error) => Err(io::Error::other(format!(
            "{tree_error}; could not reap process {pid}: {error}"
        ))),
    }
}

#[cfg(all(test, any(unix, windows)))]
mod tests {
    use super::*;

    #[cfg(not(miri))]
    #[test]
    fn running_child_is_terminated_after_timeout() {
        #[cfg(unix)]
        let mut command = {
            let mut command = Command::new("/bin/sh");
            command.args(["-c", "sleep 5"]);
            command
        };
        #[cfg(windows)]
        let mut command = {
            let mut command = Command::new("cmd.exe");
            command.args(["/D", "/C", "ping -n 20 127.0.0.1 >NUL"]);
            command
        };
        let error = run_with_timeout(&mut command, Duration::from_millis(250))
            .err()
            .map(|error| (error.kind(), error.to_string()));
        assert_eq!(
            error,
            Some((
                io::ErrorKind::TimedOut,
                "process timed out after 250ms".to_owned()
            )),
            "running process must time out and be cleaned up"
        );
    }

    #[cfg(not(miri))]
    #[test]
    fn final_poll_preserves_an_already_exited_child_status() -> io::Result<()> {
        #[cfg(unix)]
        let mut child = Command::new("/bin/sh").args(["-c", "exit 17"]).spawn()?;
        #[cfg(windows)]
        let mut child = Command::new("cmd.exe")
            .args(["/D", "/C", "exit 17"])
            .spawn()?;
        assert_eq!(child.wait()?.code(), Some(17));

        let status = wait_for_child(&mut child, Instant::now(), Duration::ZERO)?;
        assert_eq!(status.code(), Some(17));
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn forwards_a_regular_exit_status() {
        use std::os::unix::process::ExitStatusExt;
        let status = ExitStatus::from_raw(259 << 8);
        assert_eq!(
            forwarded_exit_code(&status, ExitCode::from(9)),
            ExitCode::from(3)
        );
    }

    #[cfg(windows)]
    #[test]
    fn forwards_the_low_byte_of_a_windows_exit_status() {
        use std::os::windows::process::ExitStatusExt;
        assert_eq!(
            forwarded_exit_code(&ExitStatus::from_raw(259), ExitCode::from(9)),
            ExitCode::from(3)
        );
    }

    #[cfg(unix)]
    #[test]
    fn converts_signal_status_to_shell_convention() {
        use std::os::unix::process::ExitStatusExt;
        let status = ExitStatus::from_raw(15);
        assert_eq!(
            forwarded_exit_code(&status, ExitCode::from(9)),
            ExitCode::from(143)
        );
    }
}

#[cfg(all(test, not(miri), any(unix, windows)))]
#[path = "process/tests.rs"]
mod more_tests;
