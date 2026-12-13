//! 跨平台文件系统边界检查、规范路径比较与文件锁。

use std::error::Error;
use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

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

/// 删除已存在的单个文件；若目标不存在则视为空操作。
///
/// # Errors
/// 除 `NotFound` 外的底层 I/O 错误将原样返回。
pub fn remove_file_if_exists(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error),
    }
}

/// 递归删除已存在的目录树；若目标不存在则视为空操作。
///
/// # Errors
/// 除 `NotFound` 外的底层 I/O 错误将原样返回。
pub fn remove_dir_all_if_exists(path: &Path) -> io::Result<()> {
    match fs::remove_dir_all(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error),
    }
}

/// 进程间独占文件锁。销毁时显式解锁，锁文件保留供之后使用。
#[derive(Debug)]
pub struct FileLock {
    file: fs::File,
}

impl FileLock {
    /// 打开或创建锁文件，在给定时间内获取独占锁。超时为零时仅尝试一次。
    ///
    /// 调用方应使用相同的标记路径，并在协作进程可能使用时避免替换或删除该文件。
    ///
    /// # Errors
    /// 锁被占用且等待超时返回 `TimedOut`，打开文件或获取锁的其他错误原样返回。
    pub fn acquire(path: &Path, timeout: Duration) -> io::Result<Self> {
        let started = Instant::now();
        let file = fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(path)?;

        loop {
            match file.try_lock() {
                Ok(()) => return Ok(Self { file }),
                Err(fs::TryLockError::WouldBlock) => {}
                Err(fs::TryLockError::Error(error)) => return Err(error),
            }
            let remaining = timeout.saturating_sub(started.elapsed());
            if remaining.is_zero() {
                break;
            }
            std::thread::sleep(remaining.min(Duration::from_millis(50)));
        }
        Err(io::Error::new(
            io::ErrorKind::TimedOut,
            format!("等待文件锁超时：{}", path.display()),
        ))
    }
}

impl Drop for FileLock {
    fn drop(&mut self) {
        // 并发启动的子进程可能暂时继承同一文件描述符；显式解锁确保句柄副本不会延长锁生命周期。
        // 若解锁失败，操作系统仍可在最后一个共享句柄关闭时释放锁。
        let _ = self.file.unlock();
    }
}

/// 在同目录写入唯一临时文件并重命名覆盖目标，降低半写入风险。
///
/// 若写入或重命名失败，临时文件会被自动清理，已有目标内容保持不变。
///
/// # Errors
/// 目标缺少父目录、临时文件创建/写入失败或重命名失败时返回底层 I/O 错误。
pub fn write_atomic_replace(target: &Path, contents: impl AsRef<[u8]>) -> io::Result<()> {
    use std::io::Write as _;
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT_TEMP: AtomicU64 = AtomicU64::new(0);

    let parent = target.parent().ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            "atomic write target has no parent directory",
        )
    })?;
    let file_name = target
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("file");

    let (temp_path, mut file) = loop {
        let serial = NEXT_TEMP.fetch_add(1, Ordering::Relaxed);
        let candidate = parent.join(format!(".{file_name}.tmp.{}-{serial}", std::process::id()));
        match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&candidate)
        {
            Ok(file) => break (candidate, file),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        }
    };

    struct TempGuard(Option<PathBuf>);
    impl Drop for TempGuard {
        fn drop(&mut self) {
            if let Some(path) = self.0.take() {
                let _ = fs::remove_file(path);
            }
        }
    }

    let mut guard = TempGuard(Some(temp_path.clone()));
    file.write_all(contents.as_ref())?;
    file.sync_all()?;
    drop(file);
    fs::rename(&temp_path, target)?;
    guard.0 = None;
    Ok(())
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

    #[test]
    fn file_lock_waits_for_owners_and_keeps_its_marker() {
        let scratch = new_scratch();
        let path = scratch.0.join("tool.lock");
        fs::write(&path, b"existing marker").expect("create lock marker");
        let lock = FileLock::acquire(&path, Duration::ZERO).expect("lock existing marker");
        let timeout = FileLock::acquire(&path, Duration::from_millis(5))
            .expect_err("second owner must time out");
        assert_eq!(timeout.kind(), io::ErrorKind::TimedOut);
        let _other = FileLock::acquire(&scratch.0.join("other.lock"), Duration::ZERO)
            .expect("different marker remains available");
        drop(lock);
        assert_eq!(fs::read(&path).expect("marker remains"), b"existing marker");
        let _released = FileLock::acquire(&path, Duration::ZERO).expect("reacquire marker");
    }

    #[cfg(unix)]
    #[test]
    fn file_lock_drop_unlocks_while_a_cloned_descriptor_remains_open() {
        let scratch = new_scratch();
        let path = scratch.0.join("cloned.lock");
        let lock = FileLock::acquire(&path, Duration::ZERO).expect("acquire lock");
        let duplicate = lock.file.try_clone().expect("clone lock descriptor");

        drop(lock);

        let _released = FileLock::acquire(&path, Duration::ZERO)
            .expect("explicit unlock releases lock while duplicate remains open");
        drop(duplicate);
    }

    #[test]
    fn writes_atomically_and_removes_if_exists() {
        let scratch = new_scratch();
        let target = scratch.0.join("state.json");
        write_atomic_replace(&target, b"v1").expect("write v1");
        assert_eq!(fs::read(&target).expect("read v1"), b"v1");
        write_atomic_replace(&target, b"v2").expect("replace v2");
        assert_eq!(fs::read(&target).expect("read v2"), b"v2");

        remove_file_if_exists(&target).expect("remove existing file");
        remove_file_if_exists(&target).expect("remove missing file is noop");
        assert!(!target.exists());

        let dir = scratch.0.join("sub");
        fs::create_dir(&dir).expect("create sub");
        remove_dir_all_if_exists(&dir).expect("remove existing dir");
        remove_dir_all_if_exists(&dir).expect("remove missing dir is noop");
        assert!(!dir.exists());
    }

    #[test]
    fn cleans_temporary_file_when_replace_rename_fails() {
        let scratch = new_scratch();
        let target = scratch.0.join("state.json");
        fs::create_dir(&target).expect("create directory at target path");
        let marker = target.join("keep.txt");
        fs::write(&marker, b"original target contents").expect("write target contents");

        write_atomic_replace(&target, b"replacement")
            .expect_err("renaming a file over a directory must fail");

        assert_eq!(
            fs::read(&marker).expect("read original contents"),
            b"original target contents"
        );
        let entries = fs::read_dir(&scratch.0)
            .expect("list scratch directory")
            .map(|entry| entry.expect("read directory entry").path())
            .collect::<Vec<_>>();
        assert_eq!(
            entries,
            [target],
            "temporary file left after rename failure"
        );
    }
}
