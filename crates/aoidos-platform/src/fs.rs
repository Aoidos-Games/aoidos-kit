//! 跨平台文件系统边界检查与规范路径比较。

use std::error::Error;
use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// 路径边界校验失败原因。
#[derive(Debug)]
pub enum ContainmentError {
    /// 底层文件系统错误。
    Io(io::Error),
    /// 目标不是目录。
    NotDirectory,
    /// 目标经规范化后越出允许的根目录。
    OutsideRoot,
}

impl fmt::Display for ContainmentError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(source) => source.fmt(formatter),
            Self::NotDirectory => formatter.write_str("expected a directory"),
            Self::OutsideRoot => formatter.write_str("path resolves outside its directory"),
        }
    }
}

impl Error for ContainmentError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Io(source) => Some(source),
            Self::NotDirectory | Self::OutsideRoot => None,
        }
    }
}

/// 规范化目录路径并验证其确实为目录。
///
/// # Errors
/// 路径不存在、无法访问或不是目录时返回错误。
pub fn canonical_directory(path: &Path) -> Result<PathBuf, ContainmentError> {
    let target = path.canonicalize().map_err(ContainmentError::Io)?;
    let metadata = fs::metadata(&target).map_err(ContainmentError::Io)?;
    if !metadata.is_dir() {
        return Err(ContainmentError::NotDirectory);
    }
    Ok(target)
}

/// 规范化 `path` 并验证其位于已规范化的 `canonical_root` 目录之内。
///
/// # Errors
/// 路径无法规范化或解析后越出 `canonical_root` 时返回错误。
pub fn contained_path(canonical_root: &Path, path: &Path) -> Result<PathBuf, ContainmentError> {
    let target = path.canonicalize().map_err(ContainmentError::Io)?;
    if !target.starts_with(canonical_root) {
        return Err(ContainmentError::OutsideRoot);
    }
    Ok(target)
}

/// 判断两个路径在规范化后是否指向同一位置。
///
/// 任意一侧无法规范化（例如不存在）时返回 `false`。
pub fn same_canonical_path(left: &Path, right: &Path) -> bool {
    left.canonicalize()
        .ok()
        .is_some_and(|lhs| right.canonicalize().is_ok_and(|rhs| lhs == rhs))
}

/// 不跟随符号链接地检查路径是否存在。
///
/// # Errors
/// 除 `NotFound` 外的底层 I/O 错误将原样返回。
pub fn exists_without_following(path: &Path) -> io::Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(_) => Ok(true),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error),
    }
}

/// 可用于比较文件替换前身份的设备号与 inode。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FileIdentity {
    device: u64,
    inode: u64,
}

/// 从元数据读取文件身份；Unix 返回设备号和 inode，其他平台返回 `None`。
pub fn file_identity(metadata: &fs::Metadata) -> Option<FileIdentity> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        Some(FileIdentity {
            device: metadata.dev(),
            inode: metadata.ino(),
        })
    }
    #[cfg(not(unix))]
    {
        let _ = metadata;
        None
    }
}

/// 设置 Unix 文件权限；非 Unix 平台不修改权限并返回成功。
///
/// # Errors
/// 路径不存在或权限修改失败时返回底层 I/O 错误。
pub fn set_unix_mode(path: &Path, mode: u32) -> io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut permissions = fs::metadata(path)?.permissions();
        permissions.set_mode(mode);
        fs::set_permissions(path, permissions)
    }
    #[cfg(not(unix))]
    {
        let _ = (path, mode);
        Ok(())
    }
}

/// 创建目录。Unix 在创建时应用 `mode`（受进程 umask 限制），其他平台使用默认目录权限。
///
/// # Errors
/// 目标已存在或创建失败时返回底层 I/O 错误。
pub fn create_dir_with_unix_mode(path: &Path, mode: u32) -> io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        fs::DirBuilder::new().mode(mode).create(path)
    }
    #[cfg(not(unix))]
    {
        let _ = mode;
        fs::create_dir(path)
    }
}

#[cfg(all(test, not(miri)))]
#[allow(clippy::expect_used)]
mod tests {
    use std::sync::atomic::{AtomicU64, Ordering};

    use super::*;

    struct Scratch(PathBuf);

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn new_scratch() -> Scratch {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        loop {
            let serial = NEXT.fetch_add(1, Ordering::Relaxed);
            let dir = std::env::temp_dir().join(format!(
                "aoidos-platform-fs-test-{}-{serial}",
                std::process::id()
            ));
            match fs::create_dir(&dir) {
                Ok(()) => return Scratch(dir),
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(error) => panic!("create scratch dir: {error}"),
            }
        }
    }

    #[test]
    fn validates_canonical_directory_containment_and_equality() {
        let scratch = new_scratch();
        let nested = scratch.0.join("nested");
        fs::create_dir(&nested).expect("create nested dir");
        let file = nested.join("data.txt");
        fs::write(&file, "ok").expect("write file");

        let root = canonical_directory(&scratch.0).expect("canonical root");
        assert!(matches!(
            canonical_directory(&file),
            Err(ContainmentError::NotDirectory)
        ));
        let contained = contained_path(&root, &file).expect("file inside root");
        assert!(same_canonical_path(&contained, &file));
        assert!(exists_without_following(&file).expect("exists"));
        assert!(!exists_without_following(&nested.join("missing.txt")).expect("missing"));
    }

    #[cfg(unix)]
    #[test]
    fn rejects_symlink_escaping_root() {
        use std::os::unix::fs::symlink;

        let root_scratch = new_scratch();
        let outside_scratch = new_scratch();
        let outside_file = outside_scratch.0.join("secret.txt");
        fs::write(&outside_file, "secret").expect("write outside file");
        let link = root_scratch.0.join("escape.txt");
        symlink(&outside_file, &link).expect("create symlink");

        let root = canonical_directory(&root_scratch.0).expect("canonical root");
        assert!(exists_without_following(&link).expect("symlink exists"));
        assert!(matches!(
            contained_path(&root, &link),
            Err(ContainmentError::OutsideRoot)
        ));
    }

    #[test]
    fn creates_directory_with_unix_mode_and_reads_file_identity() {
        let scratch = new_scratch();
        let private_dir = scratch.0.join("private");
        create_dir_with_unix_mode(&private_dir, 0o700).expect("create private dir");
        let file = private_dir.join("data.txt");
        fs::write(&file, "ok").expect("write file");
        set_unix_mode(&file, 0o600).expect("set file mode");

        let metadata = fs::metadata(&file).expect("read file metadata");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                fs::metadata(&private_dir)
                    .expect("dir metadata")
                    .permissions()
                    .mode()
                    & 0o077,
                0
            );
            assert_eq!(metadata.permissions().mode() & 0o077, 0);
            assert!(file_identity(&metadata).is_some());
        }
        #[cfg(not(unix))]
        {
            assert_eq!(file_identity(&metadata), None);
        }
    }
}
