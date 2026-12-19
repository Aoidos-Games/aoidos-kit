//! `aoidos-sdk` 版本锁定（`sdk-lock.toml`）解析、ABI 校验与原生动态库定位。

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use yuki_platform::host::HostOs;

use crate::types::MediaError;

/// 当前 `aoidos-media` 兼容的 `aoidos-sdk` ABI 主版本号。
pub const SUPPORTED_SDK_ABI_MAJOR: u32 = 1;

/// `aoidos-sdk` 支持的三平台目标标识（不包含 `macos-x64`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SdkTarget {
    WinX64,
    LinuxX64,
    MacOsArm64,
}

impl SdkTarget {
    /// 返回与 `aoidos-sdk` 产物包命名一致的目标字符串。
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::WinX64 => "win-x64",
            Self::LinuxX64 => "linux-x64",
            Self::MacOsArm64 => "macos-arm64",
        }
    }

    /// 从目标字符串解析（拒绝 `macos-x64` 等未支持目标）。
    pub fn parse(raw: &str) -> Result<Self, MediaError> {
        match raw.trim() {
            "win-x64" => Ok(Self::WinX64),
            "linux-x64" => Ok(Self::LinuxX64),
            "macos-arm64" => Ok(Self::MacOsArm64),
            other => Err(MediaError::UnsupportedTarget(other.to_owned())),
        }
    }

    /// 从 [`HostOs`] 与目标架构名称（如 `"x86_64"`、`"aarch64"`）推导 SDK 目标标识。
    #[must_use]
    pub fn from_host_and_arch(host: HostOs, arch: &str) -> Option<Self> {
        match (host, arch) {
            (HostOs::Windows, "x86_64") => Some(Self::WinX64),
            (HostOs::Linux, "x86_64") => Some(Self::LinuxX64),
            (HostOs::Macos, "aarch64") => Some(Self::MacOsArm64),
            _ => None,
        }
    }

    /// 推导当前编译单元对应的 SDK 目标标识（不支持 `macos-x64` 等未收录组合）。
    #[must_use]
    pub fn current() -> Option<Self> {
        Self::from_host_and_arch(yuki_platform::host::HOST_OS, yuki_platform::host::HOST_ARCH)
    }
}

/// `aoidos-sdk` v1.0.0 起按组件发布的媒体运行时包。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SdkPackage {
    /// 精简 LGPL FFmpeg 动态库（已静态集成 dav1d）。
    Ffmpeg,
    /// Aoidos C99 媒体桥，运行时依赖 `ffmpeg`。
    MediaBridge,
    /// ISC `libass` 字幕渲染库。
    LibAss,
    /// `libass` 的 MIT 文本塑形依赖。
    HarfBuzz,
    /// `libass` 的 FTL 字形光栅化依赖。
    FreeType,
    /// `libass` 的 LGPL 双向文本排版依赖。
    FriBidi,
}

impl SdkPackage {
    /// 返回与 `aoidos-sdk` 发布清单一致的包名。
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Ffmpeg => "ffmpeg",
            Self::MediaBridge => "media-bridge",
            Self::LibAss => "libass",
            Self::HarfBuzz => "harfbuzz",
            Self::FreeType => "freetype",
            Self::FriBidi => "fribidi",
        }
    }

    /// 从发布清单中的包名解析。
    pub fn parse(raw: &str) -> Result<Self, MediaError> {
        match raw.trim() {
            "ffmpeg" => Ok(Self::Ffmpeg),
            "media-bridge" => Ok(Self::MediaBridge),
            "libass" => Ok(Self::LibAss),
            "harfbuzz" => Ok(Self::HarfBuzz),
            "freetype" => Ok(Self::FreeType),
            "fribidi" => Ok(Self::FriBidi),
            other => Err(MediaError::UnsupportedPackage(other.to_owned())),
        }
    }

    /// 返回指定目标平台的预期归档文件名。
    #[must_use]
    pub fn archive_filename(self, target: SdkTarget) -> String {
        let extension = match target {
            SdkTarget::WinX64 => "zip",
            SdkTarget::LinuxX64 | SdkTarget::MacOsArm64 => "tar.gz",
        };
        format!(
            "aoidos-sdk-{}-{}.{}",
            self.as_str(),
            target.as_str(),
            extension
        )
    }
}

/// 单个目标平台在 `sdk-lock.toml` 中的产物校验条目。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LockedArtifact {
    pub filename: String,
    pub sha256: String,
}

/// 解析后的 `sdk-lock.toml` 强绑定清单。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SdkLock {
    pub sdk_version: String,
    pub abi_major: u32,
    /// 按目标平台与组件包索引的产物校验条目。
    pub media_artifacts: BTreeMap<SdkTarget, BTreeMap<SdkPackage, LockedArtifact>>,
}

impl SdkLock {
    /// 解析并校验 `sdk-lock.toml` 文本内容（零外部 TOML crate 依赖）。
    ///
    /// 仅支持裸键、点分裸键表头与单行赋值。拒绝数组表、重复表和重复键。
    ///
    /// 预期格式示例：
    /// ```toml
    /// sdk_version = "1.0.0"
    /// abi_major = 1
    ///
    /// [media.linux-x64.ffmpeg]
    /// filename = "aoidos-sdk-ffmpeg-linux-x64.tar.gz"
    /// sha256 = "0123..."
    ///
    /// [media.linux-x64.media-bridge]
    /// filename = "aoidos-sdk-media-bridge-linux-x64.tar.gz"
    /// sha256 = "4567..."
    /// ```
    pub fn parse(content: &str) -> Result<Self, MediaError> {
        #[derive(Clone, Copy)]
        enum Section {
            Root,
            Media(SdkTarget, SdkPackage),
            Other,
        }

        let mut sdk_version: Option<String> = None;
        let mut abi_major: Option<u32> = None;
        let mut section = Section::Root;
        let mut names = LockNames::default();
        let mut raw_entries: BTreeMap<(SdkTarget, SdkPackage), (Option<String>, Option<String>)> =
            BTreeMap::new();

        for (idx, raw_line) in content.lines().enumerate() {
            let line_no = idx + 1;
            let line = strip_toml_comment(raw_line).trim();
            if line.is_empty() {
                continue;
            }

            if line.starts_with('[') {
                names.enter_table(line, line_no)?;
                let mut parts = names.table.iter().copied();
                section = if parts.next() == Some("media") {
                    let (Some(target), Some(package), None) =
                        (parts.next(), parts.next(), parts.next())
                    else {
                        return Err(MediaError::InvalidSdkLock(format!(
                            "第 {line_no} 行 media 表头必须为 [media.<target>.<package>]"
                        )));
                    };
                    let target = SdkTarget::parse(target)?;
                    let package = SdkPackage::parse(package)?;
                    raw_entries.entry((target, package)).or_default();
                    Section::Media(target, package)
                } else {
                    Section::Other
                };
                continue;
            }

            let Some((key_raw, val_raw)) = line.split_once('=') else {
                return Err(MediaError::InvalidSdkLock(format!(
                    "第 {line_no} 行不是合法的 key = value 赋值"
                )));
            };
            let key = key_raw.trim();
            let val = val_raw.trim();
            if !is_bare_key(key) || (matches!(section, Section::Root) && key == "media") {
                return Err(MediaError::InvalidSdkLock(format!(
                    "第 {line_no} 行键格式无效：{key}"
                )));
            }
            names.insert_key(key, line_no)?;

            match (section, key) {
                (Section::Root, "sdk_version") => {
                    sdk_version = Some(parse_toml_string(val, line_no)?);
                }
                (Section::Root, "abi_major") => {
                    let parsed = val.parse::<u32>().map_err(|_| {
                        MediaError::InvalidSdkLock(format!(
                            "第 {line_no} 行 abi_major 必须为正整数"
                        ))
                    })?;
                    abi_major = Some(parsed);
                }
                (Section::Media(target, package), "filename") => {
                    let name = parse_toml_string(val, line_no)?;
                    if name.is_empty() {
                        return Err(MediaError::InvalidSdkLock(format!(
                            "第 {line_no} 行 filename 不能为空"
                        )));
                    }
                    let expected = package.archive_filename(target);
                    if name != expected {
                        return Err(MediaError::InvalidSdkLock(format!(
                            "第 {line_no} 行 filename 应为 {expected}，实际为 {name}"
                        )));
                    }
                    if let Some(entry) = raw_entries.get_mut(&(target, package)) {
                        entry.0 = Some(name);
                    }
                }
                (Section::Media(target, package), "sha256") => {
                    let digest = parse_toml_string(val, line_no)?;
                    if digest.len() != 64 || !digest.bytes().all(|b| b.is_ascii_hexdigit()) {
                        return Err(MediaError::InvalidSdkLock(format!(
                            "第 {line_no} 行 sha256 必须为 64 位十六进制摘要"
                        )));
                    }
                    if let Some(entry) = raw_entries.get_mut(&(target, package)) {
                        entry.1 = Some(digest.to_ascii_lowercase());
                    }
                }
                _ => {}
            }
        }

        let sdk_version = sdk_version
            .filter(|s| !s.is_empty())
            .ok_or_else(|| MediaError::InvalidSdkLock("缺少 sdk_version 字段".into()))?;
        let abi_major =
            abi_major.ok_or_else(|| MediaError::InvalidSdkLock("缺少 abi_major 字段".into()))?;
        if abi_major != SUPPORTED_SDK_ABI_MAJOR {
            return Err(MediaError::AbiMismatch {
                expected: SUPPORTED_SDK_ABI_MAJOR,
                found: abi_major,
            });
        }

        let mut media_artifacts: BTreeMap<SdkTarget, BTreeMap<SdkPackage, LockedArtifact>> =
            BTreeMap::new();
        for ((target, package), (filename, sha256)) in raw_entries {
            let filename = filename.ok_or_else(|| {
                MediaError::InvalidSdkLock(format!(
                    "[media.{}.{}] 缺少 filename",
                    target.as_str(),
                    package.as_str()
                ))
            })?;
            let sha256 = sha256.ok_or_else(|| {
                MediaError::InvalidSdkLock(format!(
                    "[media.{}.{}] 缺少 sha256",
                    target.as_str(),
                    package.as_str()
                ))
            })?;
            media_artifacts
                .entry(target)
                .or_default()
                .insert(package, LockedArtifact { filename, sha256 });
        }

        Ok(Self {
            sdk_version,
            abi_major,
            media_artifacts,
        })
    }

    /// 获取指定目标平台与组件包的锁定产物条目。
    #[must_use]
    pub fn artifact_for(&self, target: SdkTarget, package: SdkPackage) -> Option<&LockedArtifact> {
        self.media_artifacts.get(&target)?.get(&package)
    }

    /// 返回指定目标平台已锁定的媒体组件与产物条目。
    pub fn artifacts_for(
        &self,
        target: SdkTarget,
    ) -> impl Iterator<Item = (SdkPackage, &LockedArtifact)> {
        self.media_artifacts
            .get(&target)
            .into_iter()
            .flat_map(|artifacts| artifacts.iter())
            .map(|(&package, artifact)| (package, artifact))
    }
}

/// 定位由 v1.0.0 起独立组件归档组装后的 SDK 媒体前缀。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SdkRuntimeLayout {
    sdk_root: PathBuf,
    host: HostOs,
}

impl SdkRuntimeLayout {
    /// 基于给定 SDK 根目录与宿主平台构造布局描述。
    ///
    /// `sdk_root` 应指向将 `ffmpeg`、`media-bridge`、`libass` 及其依赖包
    /// 解压合并后的公共前缀，而非单个组件归档。
    #[must_use]
    pub fn new(sdk_root: impl Into<PathBuf>, host: HostOs) -> Self {
        Self {
            sdk_root: sdk_root.into(),
            host,
        }
    }

    /// 返回包含动态库的目录（Windows 优先 `bin/`，Unix 为 `lib/`）。
    #[must_use]
    pub fn library_dir(&self) -> PathBuf {
        match self.host {
            HostOs::Windows => {
                let bin = self.sdk_root.join("bin");
                if bin.is_dir() {
                    bin
                } else {
                    self.sdk_root.join("lib")
                }
            }
            HostOs::Linux | HostOs::Macos | HostOs::Other => self.sdk_root.join("lib"),
        }
    }

    /// 返回 C 头文件目录（供工具或离线绑定核验使用）。
    #[must_use]
    pub fn include_dir(&self) -> PathBuf {
        self.sdk_root.join("include")
    }

    /// 按平台动态库命名惯例返回指定库名（如 `"avcodec"`、`"ass"`）的预期文件名。
    ///
    /// Windows 的 FFmpeg、`libass` 与 FriBidi DLL 带主版本号，映射与 SDK v1.0.0
    /// 发布产物一致；未知库名回退为无版本文件名。
    #[must_use]
    pub fn shared_library_filename(&self, base_name: &str) -> String {
        match self.host {
            HostOs::Windows => match base_name {
                "avcodec" => "avcodec-61.dll".to_owned(),
                "avformat" => "avformat-61.dll".to_owned(),
                "avutil" => "avutil-59.dll".to_owned(),
                "avfilter" => "avfilter-10.dll".to_owned(),
                "swresample" => "swresample-5.dll".to_owned(),
                "swscale" => "swscale-8.dll".to_owned(),
                "ass" => "ass-9.dll".to_owned(),
                "fribidi" => "fribidi-0.dll".to_owned(),
                _ => format!("{base_name}.dll"),
            },
            HostOs::Linux | HostOs::Other => format!("lib{base_name}.so"),
            HostOs::Macos => format!("lib{base_name}.dylib"),
        }
    }

    /// 返回 SDK 根目录路径。
    #[must_use]
    pub fn sdk_root(&self) -> &Path {
        &self.sdk_root
    }
}

// 表的父路径可在子表之后显式声明，但不能再作为标量键赋值。
#[derive(Default)]
struct LockNames<'a> {
    table: Vec<&'a str>,
    tables: BTreeSet<Vec<&'a str>>,
    keys: BTreeSet<Vec<&'a str>>,
}

impl<'a> LockNames<'a> {
    fn enter_table(&mut self, line: &'a str, line_no: usize) -> Result<(), MediaError> {
        let parts = line
            .strip_prefix('[')
            .and_then(|s| s.strip_suffix(']'))
            .map(|s| s.split('.').map(str::trim).collect::<Vec<_>>())
            .filter(|parts| parts.iter().all(|part| is_bare_key(part)))
            .ok_or_else(|| MediaError::InvalidSdkLock(format!("第 {line_no} 行表头格式无效")))?;
        if (1..=parts.len()).any(|end| self.keys.contains(&parts[..end])) {
            return Err(MediaError::InvalidSdkLock(format!(
                "第 {line_no} 行表与已有键冲突：{line}"
            )));
        }
        if !self.tables.insert(parts.clone()) {
            return Err(MediaError::InvalidSdkLock(format!(
                "第 {line_no} 行重复定义表 {line}"
            )));
        }
        self.table = parts;
        Ok(())
    }

    fn insert_key(&mut self, key: &'a str, line_no: usize) -> Result<(), MediaError> {
        let mut path = self.table.clone();
        path.push(key);
        // 字典序下第一个不小于 path 的表即可判断是否有同名表或子表。
        if self
            .tables
            .range::<[&str], _>((
                std::ops::Bound::Included(path.as_slice()),
                std::ops::Bound::Unbounded,
            ))
            .next()
            .is_some_and(|table| table.starts_with(&path))
        {
            return Err(MediaError::InvalidSdkLock(format!(
                "第 {line_no} 行键与已有表冲突：{key}"
            )));
        }
        if !self.keys.insert(path) {
            return Err(MediaError::InvalidSdkLock(format!(
                "第 {line_no} 行重复定义键 {key}"
            )));
        }
        Ok(())
    }
}

// 锁文件只支持裸键，避免引号、转义或点分赋值改变表和键的身份。
fn is_bare_key(key: &str) -> bool {
    !key.is_empty()
        && key
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
}

fn strip_toml_comment(line: &str) -> &str {
    let mut in_quotes = false;
    for (idx, &byte) in line.as_bytes().iter().enumerate() {
        match byte {
            b'"' => in_quotes = !in_quotes,
            b'#' if !in_quotes => return &line[..idx],
            _ => {}
        }
    }
    line
}

fn parse_toml_string(raw: &str, line_no: usize) -> Result<String, MediaError> {
    raw.strip_prefix('"')
        .and_then(|value| value.strip_suffix('"'))
        .filter(|value| !value.contains(['"', '\\']) && !value.chars().any(char::is_control))
        .map(str::to_owned)
        .ok_or_else(|| {
            MediaError::InvalidSdkLock(format!("第 {line_no} 行需要单个不含转义的双引号字符串值"))
        })
}

#[cfg(test)]
#[path = "sdk/tests.rs"]
mod tests;
