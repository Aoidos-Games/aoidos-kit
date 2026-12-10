//! 管理锁定开发工具的互斥锁、原子暂存与按需安装。

use std::fs::{self, File, OpenOptions};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use aoidos_platform::{HOST_ARCH, HOST_OS_NAME, executable_name};

use crate::paths::Project;
use crate::{Result, command};

/// 组织统一锁定的 nightly 工具链版本（供 Miri / ASan 等动态诊断使用）。
pub const NIGHTLY: &str = "nightly-2026-11-19";

/// 锁定的 `cargo-deny` 工具规格。
pub const CARGO_DENY: CargoTool = CargoTool {
    crate_name: "cargo-deny",
    binary_name: "cargo-deny",
    version: "0.22.3",
};

/// 锁定的 `cargo-llvm-cov` 工具规格。
pub const LLVM_COV: CargoTool = CargoTool {
    crate_name: "cargo-llvm-cov",
    binary_name: "cargo-llvm-cov",
    version: "0.9.1",
};

const LOCK_TIMEOUT: Duration = Duration::from_secs(120);
const INSTALL_TIMEOUT: Duration = Duration::from_secs(900);
static NEXT_STAGING_ID: AtomicU64 = AtomicU64::new(0);

/// 可通过 `cargo install --locked` 安装的锁定外部工具规格。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CargoTool {
    /// crates.io 上的 crate 名称。
    pub crate_name: &'static str,
    /// 安装后的可执行文件名（不含 `.exe` 后缀）。
    pub binary_name: &'static str,
    /// 锁定的精确版本号。
    pub version: &'static str,
}

impl CargoTool {
    /// 返回锁定工具的可执行文件路径；若缓存中尚未安装则原子安装至 `.toolchain/tools/`。
    ///
    /// # Errors
    /// 获取安装锁超时、安装失败或原子发布失败时返回错误。
    pub fn install(self, project: &Project) -> Result<PathBuf> {
        let dir = project
            .cache()
            .join("tools")
            .join(self.crate_name)
            .join(format!("{}-{HOST_OS_NAME}-{HOST_ARCH}", self.version));
        let binary = dir.join("bin").join(executable_name(self.binary_name));
        if binary.is_file() {
            return Ok(binary);
        }

        let _lock = install_lock(project, self.crate_name)?;
        if binary.is_file() {
            return Ok(binary);
        }

        let parent = dir.parent().ok_or("工具安装目录缺少父路径")?;
        fs::create_dir_all(parent)?;
        let staging = Staging::create(parent, self.crate_name)?;
        let mut cmd = project.cargo();
        cmd.args([
            "install",
            "--locked",
            "--version",
            &format!("={}", self.version),
            "--root",
        ])
        .arg(staging.path())
        .arg(self.crate_name);
        command::timed(&mut cmd, INSTALL_TIMEOUT)?;

        aoidos_platform::remove_dir_all_if_exists(&dir)?;
        fs::rename(staging.path(), &dir)?;
        Ok(binary)
    }
}

/// 进程间文件锁，防止并发安装或 Miri sysroot 初始化相互破坏。
pub struct InstallLock {
    path: PathBuf,
    _file: File,
}

impl Drop for InstallLock {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

/// 获取指定名称的仓库级安装互斥锁。
///
/// # Errors
/// 锁目录创建失败或等待锁超时时返回错误。
pub fn install_lock(project: &Project, name: &str) -> Result<InstallLock> {
    let locks_dir = project.cache().join("locks");
    fs::create_dir_all(&locks_dir)?;
    let path = locks_dir.join(format!("{name}.lock"));
    let started = Instant::now();
    loop {
        match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(file) => return Ok(InstallLock { path, _file: file }),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                if started.elapsed() >= LOCK_TIMEOUT {
                    return Err(format!(
                        "等待安装锁超时（{}）：若确认无并发安装进程，可手动清理该锁文件",
                        path.display()
                    )
                    .into());
                }
                std::thread::sleep(Duration::from_millis(200));
            }
            Err(error) => return Err(error.into()),
        }
    }
}

/// 原子发布用的临时暂存目录；`Drop` 时自动清理未发布的残留目录。
pub struct Staging {
    path: PathBuf,
}

impl Staging {
    /// 在 `parent` 下创建唯一暂存目录。
    ///
    /// # Errors
    /// 目录创建失败时返回底层 I/O 错误。
    pub fn create(parent: &Path, label: &str) -> io::Result<Self> {
        fs::create_dir_all(parent)?;
        loop {
            let serial = NEXT_STAGING_ID.fetch_add(1, Ordering::Relaxed);
            let path = parent.join(format!(".{label}.staging.{}-{serial}", std::process::id()));
            match fs::create_dir(&path) {
                Ok(()) => return Ok(Self { path }),
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(error),
            }
        }
    }

    /// 返回暂存目录路径。
    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for Staging {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}
