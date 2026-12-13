//! 工作区路径与项目本地 `.toolchain/` 子进程环境解析。

use std::env;
use std::ffi::OsStr;
use std::path::{Component, Path, PathBuf};
use std::process::Command;

use aoidos_platform::same_canonical_path;

use crate::{Result, command};

/// 折叠路径中的 `.` 与 `..` 片段而不访问文件系统。
pub fn normalize_path(path: &Path) -> PathBuf {
    let mut normalized = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                // 仅普通文件名可以抵消 ..，不能弹出上一个 .. 或 Windows 盘符。
                if normalized.file_name().is_some() {
                    normalized.pop();
                } else if !normalized.has_root() {
                    normalized.push(component.as_os_str());
                }
            }
            component => normalized.push(component.as_os_str()),
        }
    }
    normalized
}

/// 工作区根路径与本地工具缓存目录上下文。
#[derive(Debug, Clone)]
pub struct Project {
    root: PathBuf,
    cache: PathBuf,
    force_local_toolchain: bool,
}

impl Project {
    /// 由 `xtask` 自身的 `CARGO_MANIFEST_DIR`（位于 `<root>/crates/xtask`）自动定位工作区根。
    ///
    /// 若已设置 `CARGO_HOME` / `RUSTUP_HOME` 则直接继承；未设置且本地存在 `.toolchain/` 子目录时自动补齐。
    ///
    /// # Errors
    /// `manifest_dir` 无法向上回溯两级目录时返回错误。
    pub fn from_xtask_manifest(manifest_dir: impl AsRef<Path>) -> Result<Self> {
        let root = manifest_dir
            .as_ref()
            .ancestors()
            .nth(2)
            .ok_or("xtask must be located at crates/xtask under the workspace")?
            .to_path_buf();
        Ok(Self::from_root(root))
    }

    /// 由显式工作区根目录构造 [`Project`]。
    pub fn from_root(root: PathBuf) -> Self {
        let cache = root.join(".toolchain");
        Self {
            root,
            cache,
            force_local_toolchain: false,
        }
    }

    /// 要求外部调用方在启动 Cargo 前已将 `CARGO_HOME` 与 `RUSTUP_HOME` 设为仓库本地 `.toolchain/`。
    ///
    /// 适用于强制隔离本机全局缓存的产品仓库。
    ///
    /// # Errors
    /// 环境变量缺失或未指向仓库 `.toolchain/` 对应路径时返回错误。
    pub fn require_local_toolchain(mut self) -> Result<Self> {
        for (variable, subdir) in [("CARGO_HOME", "cargo"), ("RUSTUP_HOME", "rustup")] {
            let expected = self.cache.join(subdir);
            let configured = env::var_os(variable).map(PathBuf::from);
            if !configured.is_some_and(|value| same_absolute_path(&value, &expected)) {
                return Err(format!(
                    "Set {variable}={} before starting Cargo.",
                    expected.display()
                )
                .into());
            }
        }
        self.force_local_toolchain = true;
        Ok(self)
    }

    /// 返回工作区根目录。
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// 返回仓库本地 `.toolchain/` 目录。
    pub fn cache(&self) -> &Path {
        &self.cache
    }

    /// 构造以工作区根目录为 cwd 的子进程 [`Command`]。
    pub fn command(&self, program: impl AsRef<OsStr>) -> Command {
        let mut command = Command::new(program);
        command.current_dir(&self.root);
        if self.force_local_toolchain {
            command
                .env("CARGO_HOME", self.cache.join("cargo"))
                .env("RUSTUP_HOME", self.cache.join("rustup"));
        } else {
            if env::var_os("CARGO_HOME").is_none() && self.cache.join("cargo").is_dir() {
                command.env("CARGO_HOME", self.cache.join("cargo"));
            }
            if env::var_os("RUSTUP_HOME").is_none() && self.cache.join("rustup").is_dir() {
                command.env("RUSTUP_HOME", self.cache.join("rustup"));
            }
        }
        command
    }

    /// 构造运行于工作区根目录的 `cargo` 命令。
    pub fn cargo(&self) -> Command {
        self.command("cargo")
    }

    /// 查询当前工作区生效的 Rust 工具链名称（通过 `rustup show active-toolchain`）。
    ///
    /// # Errors
    /// `rustup` 执行失败或输出为空时返回错误。
    pub fn active_rust_toolchain(&self) -> Result<String> {
        let output = command::output(
            self.command("rustup")
                .env_remove("RUSTUP_TOOLCHAIN")
                .args(["show", "active-toolchain"]),
        )?;
        String::from_utf8(output.stdout)?
            .split_whitespace()
            .next()
            .map(str::to_owned)
            .ok_or_else(|| "找不到当前工作区的 Rust 工具链".into())
    }
}

fn same_absolute_path(configured: &Path, expected: &Path) -> bool {
    configured.is_absolute()
        && (configured == expected || same_canonical_path(configured, expected))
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
        assert_eq!(
            normalize_path(Path::new("../../crates/./xtask")),
            Path::new("../../crates/xtask")
        );
    }
}
