//! 执行子进程并保留退出状态与诊断输出。

use std::fmt;
use std::process::{Command, ExitStatus, Output};

use crate::Result;

#[derive(Debug)]
pub(crate) struct Failure {
    pub(crate) status: ExitStatus,
    command: String,
    diagnostic: String,
}

impl fmt::Display for Failure {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "{} failed ({}){}",
            self.command, self.status, self.diagnostic
        )
    }
}

impl std::error::Error for Failure {}

fn description(command: &Command) -> String {
    let arguments = command.get_args().collect::<Vec<_>>();
    format!("{:?} {arguments:?}", command.get_program())
}

fn require_success(command: &Command, status: ExitStatus, diagnostic: String) -> Result {
    if status.success() {
        return Ok(());
    }
    Err(Box::new(Failure {
        status,
        command: description(command),
        diagnostic,
    }))
}

pub(crate) fn run(command: &mut Command) -> Result {
    let status = command
        .status()
        .map_err(|error| format!("Could not start {}: {error}", description(command)))?;
    require_success(command, status, String::new())
}

pub(crate) fn output(command: &mut Command) -> Result<Output> {
    let output = command
        .output()
        .map_err(|error| format!("Could not start {}: {error}", description(command)))?;
    if !output.status.success() {
        require_success(
            command,
            output.status,
            format!(
                "\n{}{}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            ),
        )?;
    }
    Ok(output)
}
