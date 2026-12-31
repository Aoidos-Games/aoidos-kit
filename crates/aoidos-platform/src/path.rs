//! 跨平台可移植相对路径。
//!
//! 逻辑相对路径（如剧本包内的脚本或资源路径）始终使用 `/` 作为分隔符，
//! 不允许反斜杠、盘符冒号、控制字符、绝对路径或父目录跳转（`..`）。

use std::error::Error;
use std::fmt;
use std::path::{Component, Path, PathBuf};
use std::str::FromStr;

/// 始终使用 `/` 分隔、且限定在相对根目录内的逻辑路径。
#[derive(Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct PortablePath(String);

/// 解析或构造 [`PortablePath`] 失败时的错误。
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PortablePathError {
    detail: String,
}

impl fmt::Display for PortablePathError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.detail)
    }
}

impl Error for PortablePathError {}

fn validate_segment(segment: &str) -> Result<(), PortablePathError> {
    if segment
        .chars()
        .any(|ch| matches!(ch, '\\' | ':') || ch.is_control())
    {
        return Err(PortablePathError {
            detail: format!("path must be a portable relative path: {segment:?}"),
        });
    }
    Ok(())
}

impl PortablePath {
    /// 解析逻辑相对路径字符串，折叠 `.` 并规范化为 `/` 分隔。
    ///
    /// # Errors
    /// 路径包含 `\`、`:`、控制字符、绝对前缀、`..` 或不含普通路径段时返回错误。
    pub fn parse(raw: &str) -> Result<Self, PortablePathError> {
        validate_segment(raw)?;
        // 已拒绝盘符、反斜杠和控制字符。规范路径只需复制一次。
        if raw.split('/').all(|part| !matches!(part, "" | "." | "..")) {
            return Ok(Self(raw.to_owned()));
        }
        Self::from_relative_path_inner(Path::new(raw), false)
    }

    /// 从宿主机相对路径转换为规范的 `/` 分隔可移植路径。
    ///
    /// 在 Windows 上会自动把反斜杠分隔的相对路径折叠为 `/`；若路径非 UTF-8、
    /// 普通路径段包含 `\` / `:` / 控制字符、包含绝对前缀、`..` 或为空则返回错误。
    ///
    /// # Errors
    /// 路径包含非 UTF-8 段、非法字符、绝对前缀、`..` 或为空时返回错误。
    pub fn from_relative_path(path: &Path) -> Result<Self, PortablePathError> {
        Self::from_relative_path_inner(path, true)
    }

    fn from_relative_path_inner(
        path: &Path,
        check_segments: bool,
    ) -> Result<Self, PortablePathError> {
        let mut normalized = String::with_capacity(path.as_os_str().len());
        for component in path.components() {
            match component {
                Component::Normal(part) => {
                    let text = part.to_str().ok_or_else(|| PortablePathError {
                        detail: "path must be valid UTF-8".to_owned(),
                    })?;
                    if check_segments {
                        validate_segment(text)?;
                    }
                    if !normalized.is_empty() {
                        normalized.push('/');
                    }
                    normalized.push_str(text);
                }
                Component::CurDir => {}
                Component::Prefix(_) | Component::RootDir | Component::ParentDir => {
                    return Err(PortablePathError {
                        detail: format!(
                            "path must stay relative without parent traversal: {}",
                            path.display()
                        ),
                    });
                }
            }
        }
        if normalized.is_empty() {
            return Err(PortablePathError {
                detail: "path must not be empty".to_owned(),
            });
        }
        Ok(Self(normalized))
    }

    /// 返回规范化后的 `/` 分隔字符串。
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// 返回最后一段路径的文件名。
    pub fn file_name(&self) -> &str {
        self.0.rsplit('/').next().unwrap_or(&self.0)
    }

    /// 返回父目录的可移植路径；若仅有一段路径则返回 `None`。
    pub fn parent(&self) -> Option<Self> {
        let (parent, _) = self.0.rsplit_once('/')?;
        Some(Self(parent.to_owned()))
    }

    /// 判断任意路径段是否命中 Windows 保留设备名。
    pub fn has_windows_device_name(&self) -> bool {
        self.0.split('/').any(is_windows_device_name)
    }

    /// 返回最后一段路径的扩展名（不含 `.`）。
    pub fn extension(&self) -> Option<&str> {
        let (stem, ext) = self.file_name().rsplit_once('.')?;
        if stem.is_empty() || ext.is_empty() {
            return None;
        }
        Some(ext)
    }

    /// 按路径段边界判断是否位于 `prefix` 目录内（或与其相等）。
    pub fn starts_with_dir(&self, prefix: &Self) -> bool {
        self.0 == prefix.0
            || self
                .0
                .strip_prefix(&prefix.0)
                .is_some_and(|rest| rest.starts_with('/'))
    }

    /// 拼接另一段可移植相对路径。
    pub fn join(&self, child: &Self) -> Self {
        let mut joined = String::with_capacity(self.0.len() + 1 + child.0.len());
        joined.push_str(&self.0);
        joined.push('/');
        joined.push_str(&child.0);
        Self(joined)
    }

    /// 转为宿主机原生分隔符的相对 [`PathBuf`]。
    pub fn to_host_path(&self) -> PathBuf {
        self.join_to(Path::new(""))
    }

    /// 拼接到宿主机根目录，返回宿主机 [`PathBuf`]。
    pub fn join_to(&self, root: &Path) -> PathBuf {
        if std::path::MAIN_SEPARATOR == '/' {
            return root.join(&self.0);
        }
        let mut target = PathBuf::with_capacity(root.as_os_str().len() + 1 + self.0.len());
        target.push(root);
        for segment in self.0.split('/') {
            target.push(segment);
        }
        target
    }
}

impl AsRef<str> for PortablePath {
    fn as_ref(&self) -> &str {
        self.as_str()
    }
}

impl fmt::Display for PortablePath {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl FromStr for PortablePath {
    type Err = PortablePathError;

    fn from_str(raw: &str) -> Result<Self, Self::Err> {
        Self::parse(raw)
    }
}

/// 将任意 [`Path`] 格式化为 `/` 分隔字符串，供诊断与清单序列化统一使用。
///
/// 相对路径会折叠 `.` 并保留 `..`；含绝对根或盘符前缀的路径保留原前缀并将 `\` 转为 `/`。
pub fn display_portable_path(path: &Path) -> String {
    let mut formatted = String::new();
    for component in path.components() {
        match component {
            Component::CurDir => continue,
            Component::Prefix(_) | Component::RootDir => break,
            Component::Normal(_) | Component::ParentDir => {}
        }
        if formatted.is_empty() {
            formatted.reserve(path.as_os_str().len());
        } else {
            formatted.push('/');
        }
        formatted.push_str(&component.as_os_str().to_string_lossy());
    }
    if formatted.is_empty() {
        let cow = path.to_string_lossy();
        if cow.contains('\\') {
            cow.replace('\\', "/")
        } else {
            cow.into_owned()
        }
    } else {
        formatted
    }
}

pub use yuki_platform::{is_dos_device_name, is_windows_device_name};

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_normalizes_portable_relative_paths() {
        let parsed: PortablePath = "./scenes/story//rules/./main.luau"
            .parse()
            .expect("valid portable path");
        assert_eq!(parsed.as_str(), "scenes/story/rules/main.luau");
        assert_eq!(parsed.to_string(), "scenes/story/rules/main.luau");
        assert_eq!(parsed.file_name(), "main.luau");
        assert_eq!(
            parsed.parent().as_ref().map(PortablePath::as_str),
            Some("scenes/story/rules")
        );
        assert!(!parsed.has_windows_device_name());
        assert_eq!(parsed.extension(), Some("luau"));
        assert_eq!(
            PortablePath::parse("single").expect("single").parent(),
            None
        );
        assert!(
            PortablePath::parse("nested/CON.txt")
                .expect("device name path")
                .has_windows_device_name()
        );

        let dir = PortablePath::parse("scenes/story").expect("dir");
        let sibling = PortablePath::parse("scenes/sto").expect("sibling");
        assert!(parsed.starts_with_dir(&dir));
        assert!(!parsed.starts_with_dir(&sibling));

        let joined = dir.join(&PortablePath::parse("main.luau").expect("file"));
        assert_eq!(joined.as_str(), "scenes/story/main.luau");
        assert_eq!(
            joined.to_host_path(),
            Path::new("scenes").join("story").join("main.luau")
        );
        let root = Path::new("pkg-root");
        assert_eq!(
            joined.join_to(root),
            root.join("scenes").join("story").join("main.luau")
        );
    }

    #[test]
    fn rejects_platform_specific_or_escaping_paths() {
        for (invalid, expected_fragment) in [
            ("", "must not be empty"),
            (".", "must not be empty"),
            ("./", "must not be empty"),
            ("/etc/passwd", "without parent traversal"),
            ("../secret.luau", "without parent traversal"),
            ("scenes/../secret.luau", "without parent traversal"),
            (r"scenes\story\main.luau", "portable relative path"),
            ("C:main.luau", "portable relative path"),
            ("scenes/story/main\0.luau", "portable relative path"),
            ("scenes/story/main\n.luau", "portable relative path"),
            ("scenes/\u{85}main.luau", "portable relative path"),
        ] {
            let error = PortablePath::parse(invalid)
                .expect_err(&format!("expected rejection for {invalid:?}"));
            assert!(
                error.to_string().contains(expected_fragment),
                "unexpected error for {invalid:?}: {error}"
            );
        }
    }

    #[test]
    fn normalized_and_redundant_separators_agree_with_host_paths() {
        for name in ["v1", "多字节/故事/.../场景.toml", "a/.name/b..c", "a/🗺/x."] {
            let redundant = format!("./{}//", name.replace('/', "//./"));
            let path = PortablePath::parse(name).expect("valid path");
            assert_eq!(path.as_str(), name);
            assert_eq!(PortablePath::parse(&redundant).expect("normalize"), path);
            let host = path.to_host_path();
            assert_eq!(
                host.as_os_str(),
                name.replace('/', std::path::MAIN_SEPARATOR_STR).as_str()
            );
            assert_eq!(
                PortablePath::from_relative_path(&host).expect("host path"),
                path
            );
            assert_eq!(display_portable_path(&host), name);
        }
    }

    #[test]
    fn converts_and_validates_host_relative_paths() {
        let host = Path::new("scenes")
            .join("story")
            .join("rules")
            .join("main.luau");
        let portable = PortablePath::from_relative_path(&host).expect("host relative");
        assert_eq!(portable.as_str(), "scenes/story/rules/main.luau");

        for (invalid, expected_fragment) in [
            (Path::new(""), "must not be empty"),
            (Path::new("."), "must not be empty"),
            (Path::new("../secret.luau"), "without parent traversal"),
            (Path::new("/abs/main.luau"), "without parent traversal"),
            (
                Path::new("scenes/main.luau:stream"),
                "portable relative path",
            ),
            (Path::new("scenes/bad\n.luau"), "portable relative path"),
        ] {
            let error = PortablePath::from_relative_path(invalid)
                .expect_err(&format!("expected rejection for {}", invalid.display()));
            assert!(
                error.to_string().contains(expected_fragment),
                "unexpected error for {}: {error}",
                invalid.display()
            );
        }
    }

    #[cfg(unix)]
    #[test]
    fn from_relative_path_rejects_backslash_and_non_utf8_on_unix() {
        use std::ffi::OsStr;
        use std::os::unix::ffi::OsStrExt;

        let backslash = PortablePath::from_relative_path(Path::new(r"scenes\story\main.luau"))
            .expect_err("backslash in unix segment must fail");
        assert!(
            backslash.to_string().contains("portable relative path"),
            "{backslash}"
        );

        let non_utf8 = Path::new(OsStr::from_bytes(b"scenes/\xff/main.luau"));
        let utf8_err =
            PortablePath::from_relative_path(non_utf8).expect_err("non-utf8 segment must fail");
        assert!(utf8_err.to_string().contains("valid UTF-8"), "{utf8_err}");
    }

    #[test]
    fn display_portable_path_preserves_parent_and_root_components() {
        let nested = Path::new("scenes")
            .join("story")
            .join("rules")
            .join("main.luau");
        assert_eq!(
            display_portable_path(&nested),
            "scenes/story/rules/main.luau"
        );
        assert_eq!(display_portable_path(Path::new("./a/b")), "a/b");
        assert_eq!(
            display_portable_path(Path::new("../secret/main.luau")),
            "../secret/main.luau"
        );
        assert_eq!(display_portable_path(Path::new("..")), "..");
        assert_eq!(
            display_portable_path(Path::new("/abs/main.luau")),
            "/abs/main.luau"
        );
    }

    #[test]
    fn preserves_distinct_windows_device_name_contracts() {
        assert!(is_dos_device_name("con"));
        assert!(!is_dos_device_name("CON "));
        assert!(!is_dos_device_name("COM¹"));
        assert!(is_windows_device_name("CON .txt"));
        assert!(is_windows_device_name("COM¹.txt"));
        assert!(is_windows_device_name("CONIN$.txt"));
        assert!(!is_windows_device_name("COM10.txt"));
    }
}
