//! 工作区路径与子进程环境解析。

use std::env;
use std::ffi::OsStr;
use std::path::{Component, Path, PathBuf};
use std::process::Command;

use crate::Result;

/// 纳入 `cargo ub-check`（Miri）检查的纯 Rust 工作区包。
pub(crate) const MIRI_PACKAGES: [&str; 3] = ["aoidos-platform", "aoidos-foundation", "xtask"];

/// 折叠路径中的 `.` 与 `..` 片段而不访问文件系统。
pub(crate) fn normalize_path(path: &Path) -> PathBuf {
    let mut normalized = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                if !normalized.pop() && !path.is_absolute() {
                    normalized.push(component.as_os_str());
                }
            }
            component => normalized.push(component.as_os_str()),
        }
    }
    normalized
}

pub(crate) struct Project {
    root: PathBuf,
    cache: PathBuf,
}

impl Project {
    pub(crate) fn load() -> Result<Self> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .ancestors()
            .nth(2)
            .ok_or("xtask must be located at crates/xtask under the workspace")?
            .to_path_buf();
        let cache = root.join(".toolchain");
        Ok(Self { root, cache })
    }

    pub(crate) fn root(&self) -> &Path {
        &self.root
    }

    pub(crate) fn cache(&self) -> &Path {
        &self.cache
    }

    pub(crate) fn command(&self, program: impl AsRef<OsStr>) -> Command {
        let mut command = Command::new(program);
        command.current_dir(&self.root);
        // 若调用方已显式配置 CARGO_HOME / RUSTUP_HOME 则直接继承；
        // 仅当本地存在 `.toolchain/cargo` 或 `.toolchain/rustup` 时补齐。
        if env::var_os("CARGO_HOME").is_none() && self.cache.join("cargo").is_dir() {
            command.env("CARGO_HOME", self.cache.join("cargo"));
        }
        if env::var_os("RUSTUP_HOME").is_none() && self.cache.join("rustup").is_dir() {
            command.env("RUSTUP_HOME", self.cache.join("rustup"));
        }
        command
    }

    pub(crate) fn cargo(&self) -> Command {
        self.command("cargo")
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::normalize_path;

    #[test]
    fn normalize_path_collapses_dot_and_parent_components() {
        assert_eq!(
            normalize_path(Path::new(
                "/repo/crates/xtask/../aoidos-platform/./Cargo.toml"
            )),
            Path::new("/repo/crates/aoidos-platform/Cargo.toml")
        );
        assert_eq!(
            normalize_path(Path::new("../crates/./xtask")),
            Path::new("../crates/xtask")
        );
    }
}
