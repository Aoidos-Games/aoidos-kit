//! 进程级崩溃记录（可选 `crash-reporting` feature）：
//! 先向 stderr 与预打开的日志文件写出信号或 Windows SEH 异常码及 PID，
//! 再尝试 POSIX 回溯；随后恢复默认处置保留系统崩溃报告与原始退出语义。
//!
//! 手写 `unsafe` 仅限于本模块的系统 FFI；调用方通过安全 API 安装。

#![allow(unsafe_code)]

#[cfg(unix)]
use std::os::fd::AsRawFd;
#[cfg(windows)]
use std::os::windows::io::AsRawHandle;
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicPtr, Ordering};

struct CrashLog {
    file: std::fs::File,
    path: PathBuf,
    log_line: std::ffi::CString,
    prefix: std::ffi::CString,
}

static CRASH_LOG: AtomicPtr<CrashLog> = AtomicPtr::new(std::ptr::null_mut());
static INSTALL_LOCK: Mutex<()> = Mutex::new(());

#[cfg(unix)]
const CRASH_SIGNALS: [libc::c_int; 6] = [
    libc::SIGSEGV,
    libc::SIGBUS,
    libc::SIGFPE,
    libc::SIGILL,
    libc::SIGABRT,
    libc::SIGTRAP,
];

#[cfg(unix)]
unsafe extern "C" {
    fn backtrace(buffer: *mut *mut libc::c_void, size: libc::c_int) -> libc::c_int;
    fn backtrace_symbols_fd(buffer: *const *mut libc::c_void, size: libc::c_int, fd: libc::c_int);
}

#[cfg(unix)]
fn write_all(fd: i32, data: &[u8]) {
    let mut pointer = data.as_ptr();
    let mut remaining = data.len();
    // SAFETY: pointer/remaining 始终指向调用方缓冲区内部，循环由 remaining 收敛；
    // libc::write 为 async-signal-safe。
    unsafe {
        while remaining > 0 {
            let written = libc::write(fd, pointer.cast(), remaining);
            if written <= 0 {
                return;
            }
            let written = written as usize;
            pointer = pointer.add(written);
            remaining -= written;
        }
    }
}

#[cfg(unix)]
fn write_text(fd: i32, text: &str) {
    write_all(fd, text.as_bytes());
}

#[cfg(unix)]
fn write_number(fd: i32, mut value: u64) {
    let mut buffer = [0u8; 24];
    let mut at = buffer.len();
    loop {
        at -= 1;
        buffer[at] = b'0' + (value % 10) as u8;
        value /= 10;
        if value == 0 {
            break;
        }
    }
    write_all(fd, &buffer[at..]);
}

#[cfg(unix)]
fn signal_name(signal: libc::c_int) -> &'static str {
    match signal {
        libc::SIGSEGV => "SIGSEGV",
        libc::SIGBUS => "SIGBUS",
        libc::SIGFPE => "SIGFPE",
        libc::SIGILL => "SIGILL",
        libc::SIGABRT => "SIGABRT",
        libc::SIGTRAP => "SIGTRAP",
        _ => "UNKNOWN",
    }
}

#[cfg(unix)]
fn record_crash(signal: libc::c_int) {
    let snapshot = CRASH_LOG.load(Ordering::Acquire);
    record_crash_snapshot(snapshot, signal, true);
}

#[cfg(unix)]
fn record_crash_snapshot(snapshot: *mut CrashLog, signal: libc::c_int, include_backtrace: bool) {
    let log = if snapshot.is_null() {
        None
    } else {
        // SAFETY: 仅发布已完整构造并泄露的不可变快照，进程退出前不释放。
        Some(unsafe { &*snapshot })
    };
    let log_fd = log.map_or(-1, |log| log.file.as_raw_fd());
    if let Some(log) = log {
        write_all(log_fd, log.prefix.as_bytes());
        write_text(log_fd, signal_name(signal));
        write_text(log_fd, " pid=");
        write_number(log_fd, u64::from(std::process::id()));
        write_text(log_fd, "\n");
    }
    if let Some(log) = log {
        write_all(libc::STDERR_FILENO, log.prefix.as_bytes());
    }
    write_text(libc::STDERR_FILENO, signal_name(signal));
    write_text(libc::STDERR_FILENO, " pid=");
    write_number(libc::STDERR_FILENO, u64::from(std::process::id()));
    if let Some(log) = log {
        write_all(libc::STDERR_FILENO, log.log_line.as_bytes());
    }
    if include_backtrace && log_fd >= 0 {
        write_backtrace(log_fd);
    }
    if include_backtrace {
        write_backtrace(libc::STDERR_FILENO);
    }
}

#[cfg(unix)]
extern "C" fn crash_handler(signal: libc::c_int) {
    record_crash(signal);
    // SAFETY: 恢复默认处置并重发同一信号，保留系统崩溃报告与退出语义。
    unsafe {
        libc::signal(signal, libc::SIG_DFL);
        libc::raise(signal);
    }
}

#[cfg(unix)]
fn write_backtrace(fd: i32) {
    // SAFETY: buffer 为本栈帧定长数组，fd 为预打开日志或 stderr。
    unsafe {
        let mut buffer = [std::ptr::null_mut::<libc::c_void>(); 64];
        let count = backtrace(buffer.as_mut_ptr(), 64);
        if count > 0 {
            write_text(fd, "backtrace(unsymbolized):\n");
            backtrace_symbols_fd(buffer.as_ptr(), count, fd);
        }
    }
}

/// 安装进程级崩溃处理器并预创建日志文件；`log_dir` 为空时使用系统临时目录。
///
/// `application` 仅允许 ASCII 字母、数字、连字符和下划线。
///
/// # Errors
/// 应用标识非法、目录创建失败或日志文件无法打开时返回 I/O 错误。
#[cfg(unix)]
pub fn install_crash_handler(log_dir: &str, application: &str) -> std::io::Result<PathBuf> {
    let _install = INSTALL_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    validate_application(application)?;
    let dir = if log_dir.is_empty() {
        std::env::temp_dir()
    } else {
        PathBuf::from(log_dir)
    };
    std::fs::create_dir_all(&dir)?;
    let path = dir.join(format!("{application}-crash-{}.log", std::process::id()));
    let file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)?;
    let log_line = std::ffi::CString::new(format!(" log={}\n", path.display()))
        .map_err(|_| std::io::Error::new(std::io::ErrorKind::InvalidInput, "日志路径包含 NUL"))?;
    let prefix = std::ffi::CString::new(format!("{application} crash: "))
        .map_err(|_| std::io::Error::new(std::io::ErrorKind::InvalidInput, "无效应用标识"))?;
    let snapshot = Box::into_raw(Box::new(CrashLog {
        file,
        path: path.clone(),
        log_line,
        prefix,
    }));
    CRASH_LOG.store(snapshot, Ordering::Release);
    for signal in CRASH_SIGNALS {
        // SAFETY: 注册进程级崩溃处理器，处理器内恢复默认处置并重发信号。
        unsafe {
            libc::signal(
                signal,
                crash_handler as extern "C" fn(libc::c_int) as usize as libc::sighandler_t,
            );
        }
    }
    Ok(path)
}

#[cfg(windows)]
const STD_ERROR_HANDLE: u32 = 0xffff_fff4;

#[cfg(windows)]
#[repr(C)]
struct ExceptionRecord {
    code: u32,
    flags: u32,
    record: *const ExceptionRecord,
    address: *const std::ffi::c_void,
    parameter_count: u32,
    information: [usize; 15],
}

#[cfg(windows)]
#[repr(C)]
struct ExceptionPointers {
    record: *const ExceptionRecord,
    context: *const std::ffi::c_void,
}

#[cfg(windows)]
unsafe extern "system" {
    fn GetStdHandle(which: u32) -> *mut std::ffi::c_void;
    fn SetUnhandledExceptionFilter(
        filter: Option<unsafe extern "system" fn(*const ExceptionPointers) -> i32>,
    ) -> Option<unsafe extern "system" fn(*const ExceptionPointers) -> i32>;
    fn WriteFile(
        handle: *mut std::ffi::c_void,
        buffer: *const std::ffi::c_void,
        bytes_to_write: u32,
        bytes_written: *mut u32,
        overlapped: *mut std::ffi::c_void,
    ) -> i32;
}

#[cfg(windows)]
fn write_all_windows(handle: *mut std::ffi::c_void, mut data: &[u8]) {
    if handle.is_null() {
        return;
    }
    while !data.is_empty() {
        let chunk_len = data.len().min(u32::MAX as usize) as u32;
        let mut written = 0u32;
        // SAFETY: handle 来自常驻文件句柄或标准错误句柄；data 为有效切片。
        let success = unsafe {
            WriteFile(
                handle,
                data.as_ptr().cast(),
                chunk_len,
                &mut written,
                std::ptr::null_mut(),
            )
        };
        if success == 0 || written == 0 {
            return;
        }
        data = &data[written as usize..];
    }
}

#[cfg(windows)]
fn write_number_windows(handle: *mut std::ffi::c_void, mut value: u64) {
    let mut buffer = [0u8; 24];
    let mut at = buffer.len();
    loop {
        at -= 1;
        buffer[at] = b'0' + (value % 10) as u8;
        value /= 10;
        if value == 0 {
            break;
        }
    }
    write_all_windows(handle, &buffer[at..]);
}

#[cfg(windows)]
fn write_exception_code_windows(handle: *mut std::ffi::c_void, mut code: u32) {
    let mut buffer = *b"0x00000000";
    for at in (2..buffer.len()).rev() {
        buffer[at] = b"0123456789ABCDEF"[(code & 0xf) as usize];
        code >>= 4;
    }
    write_all_windows(handle, &buffer);
}

#[cfg(windows)]
fn write_windows_header(handle: *mut std::ffi::c_void, code: Option<u32>) {
    write_all_windows(handle, b"Windows SEH code=");
    if let Some(code) = code {
        write_exception_code_windows(handle, code);
    } else {
        write_all_windows(handle, b"UNKNOWN");
    }
    write_all_windows(handle, b" pid=");
    write_number_windows(handle, u64::from(std::process::id()));
}

#[cfg(windows)]
unsafe extern "system" fn windows_exception_handler(exception: *const ExceptionPointers) -> i32 {
    // SAFETY: Windows 回调提供异常指针；空指针走防御分支。
    let code = unsafe {
        exception
            .as_ref()
            .and_then(|p| p.record.as_ref())
            .map(|r| r.code)
    };
    let snapshot = CRASH_LOG.load(Ordering::Acquire);
    let log = if snapshot.is_null() {
        None
    } else {
        // SAFETY: 快照发布后不可变且不释放。
        Some(unsafe { &*snapshot })
    };
    if let Some(log) = log {
        let handle = log.file.as_raw_handle().cast();
        write_all_windows(handle, log.prefix.as_bytes());
        write_windows_header(handle, code);
        write_all_windows(handle, b"\n");
    }
    // SAFETY: Windows 未处理异常回调期间提供标准错误句柄。
    let stderr = unsafe { GetStdHandle(STD_ERROR_HANDLE) };
    if let Some(log) = log {
        write_all_windows(stderr, log.prefix.as_bytes());
        write_windows_header(stderr, code);
        write_all_windows(stderr, log.log_line.as_bytes());
    } else {
        write_windows_header(stderr, code);
    }
    0
}

/// 安装 Windows SEH 顶层异常记录器并预创建日志文件；`log_dir` 为空时使用系统临时目录。
///
/// # Errors
/// 应用标识非法、目录创建失败或日志文件无法打开时返回 I/O 错误。
#[cfg(windows)]
pub fn install_crash_handler(log_dir: &str, application: &str) -> std::io::Result<PathBuf> {
    let _install = INSTALL_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    validate_application(application)?;
    let dir = if log_dir.is_empty() {
        std::env::temp_dir()
    } else {
        PathBuf::from(log_dir)
    };
    std::fs::create_dir_all(&dir)?;
    let path = dir.join(format!("{application}-crash-{}.log", std::process::id()));
    let file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)?;
    let log_line = std::ffi::CString::new(format!(" log={}\n", path.display()))
        .map_err(|_| std::io::Error::new(std::io::ErrorKind::InvalidInput, "日志路径包含 NUL"))?;
    let prefix = std::ffi::CString::new(format!("{application} crash: "))
        .map_err(|_| std::io::Error::new(std::io::ErrorKind::InvalidInput, "无效应用标识"))?;
    let snapshot = Box::into_raw(Box::new(CrashLog {
        file,
        path: path.clone(),
        log_line,
        prefix,
    }));
    CRASH_LOG.store(snapshot, Ordering::Release);
    // SAFETY: 注册顶层过滤器；返回 0 保留默认 WER 处置。
    unsafe {
        SetUnhandledExceptionFilter(Some(windows_exception_handler));
    }
    Ok(path)
}

/// 返回当前已安装的崩溃日志路径；未安装时返回 `None`。
#[must_use]
pub fn crash_log_path() -> Option<PathBuf> {
    let snapshot = CRASH_LOG.load(Ordering::Acquire);
    if snapshot.is_null() {
        return None;
    }
    // SAFETY: 已发布快照进程生命周期内不释放。
    Some(unsafe { &*snapshot }.path.clone())
}

fn validate_application(application: &str) -> std::io::Result<()> {
    if application.is_empty()
        || !application
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
    {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "应用标识只能包含 ASCII 字母、数字、连字符和下划线",
        ));
    }
    Ok(())
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod validation_tests {
    use super::*;
    #[test]
    fn rejects_invalid_application_identifiers() {
        for invalid in ["", "../bad", "bad name", "a/b"] {
            let error = validate_application(invalid).expect_err("invalid app name must fail");
            assert_eq!(error.kind(), std::io::ErrorKind::InvalidInput);
        }
        assert!(validate_application("aoidos-echo_worker1").is_ok());
    }
}

#[cfg(all(test, not(miri)))]
#[allow(clippy::expect_used)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    struct Scratch(PathBuf);

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn new_scratch() -> Scratch {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        loop {
            let serial = NEXT.fetch_add(1, Ordering::Relaxed);
            let dir = std::env::temp_dir().join(format!(
                "aoidos-platform-crash-test-{}-{serial}",
                std::process::id()
            ));
            match std::fs::create_dir(&dir) {
                Ok(()) => return Scratch(dir),
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(error) => panic!("create scratch dir: {error}"),
            }
        }
    }

    #[test]
    fn install_rejects_invalid_identifier_and_uncreatable_directory() {
        for invalid in ["", "../bad", "bad name", "a/b"] {
            let error = install_crash_handler("", invalid)
                .expect_err("invalid app name must fail during installation");
            assert_eq!(error.kind(), std::io::ErrorKind::InvalidInput);
        }

        let scratch = new_scratch();
        let file = scratch.0.join("not-a-directory");
        std::fs::write(&file, b"file").expect("create non-directory parent");
        let error = install_crash_handler(file.to_str().expect("UTF-8 temp path"), "valid-app")
            .expect_err("a file cannot be used as the log directory");
        assert!(matches!(
            error.kind(),
            std::io::ErrorKind::NotADirectory | std::io::ErrorKind::AlreadyExists
        ));
    }

    #[cfg(windows)]
    fn exercise_windows_filter() {
        // 仅在独立子进程取回已安装的过滤器，避免触发系统崩溃对话框。
        // SAFETY: Windows 允许传入空过滤器，返回先前注册的函数指针。
        let installed = unsafe { SetUnhandledExceptionFilter(None) }.expect("registered filter");
        let expected: unsafe extern "system" fn(*const ExceptionPointers) -> i32 =
            windows_exception_handler;
        assert!(std::ptr::fn_addr_eq(installed, expected));
        let record = ExceptionRecord {
            code: 0xE042_ABCD,
            flags: 0,
            record: std::ptr::null(),
            address: std::ptr::null(),
            parameter_count: 0,
            information: [0; 15],
        };
        let pointers = ExceptionPointers {
            record: &record,
            context: std::ptr::null(),
        };
        // SAFETY: 只调用本模块的过滤器。记录在调用期间有效，过滤器不读取线程上下文。
        let disposition = unsafe { windows_exception_handler(&pointers) };
        assert_eq!(disposition, 0, "保留 Windows 默认异常处置");
    }

    #[test]
    fn installs_and_publishes_crash_log() {
        // 安装会改写进程级信号处理器，只有子进程实际安装。
        if let Ok(log_dir) = std::env::var("AOIDOS_CRASH_TEST_LOG_DIR") {
            assert_eq!(crash_log_path(), None);
            let path = install_crash_handler(&log_dir, "child-app").expect("install handler");
            assert_eq!(crash_log_path().as_ref(), Some(&path));
            assert!(path.is_file());
            #[cfg(windows)]
            exercise_windows_filter();
            #[cfg(unix)]
            if std::env::var_os("AOIDOS_CRASH_TEST_ABORT").is_some() {
                std::process::abort();
            }
            return;
        }

        let scratch = new_scratch();
        let mut child = std::process::Command::new(std::env::current_exe().expect("test binary"));
        child
            .args([
                "--exact",
                "crash::tests::installs_and_publishes_crash_log",
                "--nocapture",
            ])
            .env("AOIDOS_CRASH_TEST_LOG_DIR", &scratch.0)
            .env_remove("AOIDOS_CRASH_TEST_ABORT");
        let process = child
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .expect("run installation test");
        #[cfg(windows)]
        let pid = process.id();
        let installed = process.wait_with_output().expect("wait for installation");
        assert!(installed.status.success(), "{installed:?}");
        assert_eq!(std::fs::read_dir(&scratch.0).expect("list logs").count(), 1);

        #[cfg(windows)]
        {
            let path = scratch.0.join(format!("child-app-crash-{pid}.log"));
            let header = format!("child-app crash: Windows SEH code=0xE042ABCD pid={pid}");
            let contents = std::fs::read_to_string(&path).expect("read SEH log");
            assert_eq!(contents, format!("{header}\n"));
            let stderr = String::from_utf8_lossy(&installed.stderr);
            assert!(
                stderr.contains(&format!("{header} log={}", path.display())),
                "{stderr}"
            );
        }

        #[cfg(unix)]
        {
            use std::os::unix::process::ExitStatusExt;
            use std::process::Stdio;

            let process = child
                .env("AOIDOS_CRASH_TEST_ABORT", "1")
                .stderr(Stdio::piped())
                .stdout(Stdio::null())
                .spawn()
                .expect("run abort test");
            let pid = process.id();
            let aborted = process.wait_with_output().expect("wait for abort");
            assert_eq!(aborted.status.signal(), Some(libc::SIGABRT));
            let path = scratch.0.join(format!("child-app-crash-{pid}.log"));
            let contents = std::fs::read_to_string(&path).expect("read crash log");
            let header = format!("child-app crash: SIGABRT pid={pid}");
            assert!(contents.contains(&header));
            assert!(contents.contains("backtrace(unsymbolized):"));
            let stderr = String::from_utf8_lossy(&aborted.stderr);
            assert!(stderr.contains(&header));
            assert!(stderr.contains(path.to_str().expect("UTF-8 crash path")));
        }
    }
}
