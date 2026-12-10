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

/// 在给定超时内运行子进程；超时时终止整个进程树并返回 `TimedOut` 错误。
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
    loop {
        match child.try_wait()? {
            Some(status) => return Ok(status),
            None if started.elapsed() < timeout => thread::sleep(Duration::from_millis(50)),
            None => {
                let _ = stop_process_tree(&mut child);
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    format!("process timed out after {timeout:?}"),
                ));
            }
        }
    }
}

fn stop_process_tree(child: &mut Child) -> io::Result<ExitStatus> {
    let pid = child.id();
    let tree = if cfg!(windows) {
        Command::new("taskkill.exe")
            .args(["/F", "/T", "/PID", &pid.to_string()])
            .output()
    } else {
        Command::new("/bin/kill")
            .args(["-KILL", "--", &format!("-{pid}")])
            .output()
    };
    match tree {
        Ok(output) if output.status.success() => child.wait(),
        _ => {
            if let Some(status) = child.try_wait()? {
                return Ok(status);
            }
            let _ = child.kill();
            child.wait()
        }
    }
}

#[cfg(all(test, any(unix, windows)))]
mod tests {
    use super::*;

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
