//! 原生文件无覆盖发布原语（可选 `file-publication` feature）。

#![allow(unsafe_code)]

use std::path::Path;

/// 将同目录完整临时文件发布到目标，且不替换已存在目标。
///
/// 原子性依赖源与目标位于同一文件系统且平台原语可用；Linux/macOS
/// 在不支持原子无覆盖重命名时退回硬链接。成功后源文件可能仍存在，
/// 调用方负责清理；失败时源文件保持不变。Windows 路径含嵌入 NUL 时
/// 返回 `InvalidInput`，因为该路径不能通过 Win32 UTF-16 接口表达。
///
/// # Errors
/// 目标已存在、路径非法或底层文件系统操作失败时返回 I/O 错误。
pub fn publish_without_replace(source: &Path, target: &Path) -> std::io::Result<()> {
    platform::publish_without_replace(source, target)
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
mod platform {
    use std::path::Path;

    pub(super) fn publish_without_replace(source: &Path, target: &Path) -> std::io::Result<()> {
        use rustix::fs::{CWD, RenameFlags, renameat_with};
        use std::fs;
        match renameat_with(CWD, source, CWD, target, RenameFlags::NOREPLACE) {
            Ok(()) => Ok(()),
            Err(
                rustix::io::Errno::NOSYS | rustix::io::Errno::NOTSUP | rustix::io::Errno::INVAL,
            ) => fs::hard_link(source, target),
            Err(error) => Err(error.into()),
        }
    }
}

#[cfg(windows)]
mod platform {
    use std::os::windows::ffi::OsStrExt;
    use std::path::Path;
    use windows_sys::Win32::Storage::FileSystem::MoveFileExW;

    fn wide(path: &Path) -> std::io::Result<Vec<u16>> {
        let mut units = path.as_os_str().encode_wide().collect::<Vec<_>>();
        if units.contains(&0) {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "path contains NUL",
            ));
        }
        units.push(0);
        Ok(units)
    }

    pub(super) fn publish_without_replace(source: &Path, target: &Path) -> std::io::Result<()> {
        let source = wide(source)?;
        let target = wide(target)?;
        // SAFETY: 缓冲区是有效的 NUL 结尾 UTF-16 路径，并在调用期间存活；零标志禁止覆盖。
        if unsafe { MoveFileExW(source.as_ptr(), target.as_ptr(), 0) } == 0 {
            Err(std::io::Error::last_os_error())
        } else {
            Ok(())
        }
    }
}

#[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
mod platform {
    use std::path::Path;

    pub(super) fn publish_without_replace(source: &Path, target: &Path) -> std::io::Result<()> {
        std::fs::hard_link(source, target)
    }
}

#[cfg(all(test, not(miri)))]
#[allow(clippy::expect_used)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    struct Scratch(std::path::PathBuf);
    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn new_scratch() -> std::io::Result<Scratch> {
        static NEXT_ID: AtomicU64 = AtomicU64::new(0);
        let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "aoidos-platform-publish-{}-{id}",
            std::process::id()
        ));
        std::fs::create_dir(&path)?;
        Ok(Scratch(path))
    }

    #[test]
    fn publishes_without_replacing_existing_target() -> std::io::Result<()> {
        let dir = new_scratch()?;
        let source = dir.0.join("source");
        let target = dir.0.join("target");
        std::fs::write(&source, b"new")?;
        publish_without_replace(&source, &target)?;
        assert_eq!(std::fs::read(&target)?, b"new");
        let source2 = dir.0.join("source2");
        std::fs::write(&source2, b"replacement")?;
        let error = publish_without_replace(&source2, &target)
            .expect_err("existing target must not be overwritten");
        assert_eq!(error.kind(), std::io::ErrorKind::AlreadyExists);
        assert_eq!(std::fs::read(&target)?, b"new");
        assert_eq!(std::fs::read(&source2)?, b"replacement");
        Ok(())
    }

    #[cfg(windows)]
    #[test]
    fn rejects_embedded_nul_in_source_and_target() -> std::io::Result<()> {
        use std::os::windows::ffi::OsStringExt;

        let dir = new_scratch()?;
        let source = dir.0.join("source");
        let target = dir.0.join("target");
        std::fs::write(&source, b"new")?;
        let nul_os = std::ffi::OsString::from_wide(&[u16::from(b'n'), 0, u16::from(b'u')]);
        let nul = Path::new(&nul_os);
        assert_eq!(
            publish_without_replace(nul, &target)
                .expect_err("embedded NUL in source must fail")
                .kind(),
            std::io::ErrorKind::InvalidInput
        );
        assert_eq!(
            publish_without_replace(&source, nul)
                .expect_err("embedded NUL in target must fail")
                .kind(),
            std::io::ErrorKind::InvalidInput
        );
        assert_eq!(std::fs::read(&source)?, b"new");
        Ok(())
    }
}
