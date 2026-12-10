//! 管理锁定开发工具的互斥锁、原子暂存与按需安装。

use std::fs::{self, File, OpenOptions};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use aoidos_platform::{HOST_ARCH, HOST_OS_NAME, executable_name};

use crate::paths::Project;
use crate::{Result, command};

pub(crate) const NIGHTLY: &str = "nightly-2026-11-19";
const CARGO_DENY_VERSION: &str = "0.22.3";
const LLVM_COV_VERSION: &str = "0.9.1";
const LOCK_TIMEOUT: Duration = Duration::from_secs(120);

static NEXT_STAGING_ID: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Tool {
    CargoDeny,
    LlvmCov,
}

impl Tool {
    fn crate_name(self) -> &'static str {
        match self {
            Self::CargoDeny => "cargo-deny",
            Self::LlvmCov => "cargo-llvm-cov",
        }
    }

    fn version(self) -> &'static str {
        match self {
            Self::CargoDeny => CARGO_DENY_VERSION,
            Self::LlvmCov => LLVM_COV_VERSION,
        }
    }

    /// 返回锁定工具的可执行文件路径；若缓存中尚未安装则原子安装至 `.toolchain/tools/`。
    pub(crate) fn install(self, project: &Project) -> Result<PathBuf> {
        let dir = project
            .cache()
            .join("tools")
            .join(self.crate_name())
            .join(format!("{}-{HOST_OS_NAME}-{HOST_ARCH}", self.version()));
        let binary = dir.join("bin").join(executable_name(self.crate_name()));
        if binary.is_file() {
            return Ok(binary);
        }

        let _lock = install_lock(project, self.crate_name())?;
        if binary.is_file() {
            return Ok(binary);
        }

        let parent = dir
            .parent()
            .ok_or("工具安装目录缺少父路径")?;
        fs::create_dir_all(parent)?;
        let staging = Staging::create(parent, self.crate_name())?;
        command::run(
            project
                .cargo()
                .args([
                    "install",
                    "--locked",
                    "--version",
                    &format!("={}", self.version()),
                    "--root",
                ])
                .arg(staging.path())
                .arg(self.crate_name()),
        )?;

        if dir.exists() {
            fs::remove_dir_all(&dir)?;
        }
        fs::rename(staging.path(), &dir)?;
        Ok(binary)
    }
}

/// 进程间文件锁，防止并发安装或 Miri sysroot 初始化相互破坏。
pub(crate) struct InstallLock {
    path: PathBuf,
    _file: File,
}

impl Drop for InstallLock {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

pub(crate) fn install_lock(project: &Project, name: &str) -> Result<InstallLock> {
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

/// 原子发布用的临时暂存目录；Drop 时自动清理未发布的残留目录。
pub(crate) struct Staging {
    path: PathBuf,
}

impl Staging {
    pub(crate) fn create(parent: &Path, label: &str) -> io::Result<Self> {
        fs::create_dir_all(parent)?;
        loop {
            let serial = NEXT_STAGING_ID.fetch_add(1, Ordering::Relaxed);
            let path = parent.join(format!(
                ".{label}.staging.{}-{serial}",
                std::process::id()
            ));
            match fs::create_dir(&path) {
                Ok(()) => return Ok(Self { path }),
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(error),
            }
        }
    }

    pub(crate) fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for Staging {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}
