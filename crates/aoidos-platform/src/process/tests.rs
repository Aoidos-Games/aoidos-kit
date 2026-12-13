use super::*;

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
