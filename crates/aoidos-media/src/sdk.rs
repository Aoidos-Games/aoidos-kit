//! `aoidos-sdk` 版本锁定（`sdk-lock.toml`）解析、ABI 校验与原生动态库定位。

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use aoidos_platform::host::HostOs;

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
        Self::from_host_and_arch(
            aoidos_platform::host::HOST_OS,
            aoidos_platform::host::HOST_ARCH,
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
    pub media_artifacts: BTreeMap<SdkTarget, LockedArtifact>,
}

impl SdkLock {
    /// 解析并校验 `sdk-lock.toml` 文本内容（零外部 TOML crate 依赖）。
    ///
    /// 预期格式示例：
    /// ```toml
    /// sdk_version = "0.1.0"
    /// abi_major = 1
    ///
    /// [media.linux-x64]
    /// filename = "aoidos-sdk-media-linux-x64.tar.gz"
    /// sha256 = "0123..."
    /// ```
    pub fn parse(content: &str) -> Result<Self, MediaError> {
        #[derive(Clone, Copy)]
        enum Section {
            Root,
            Media(SdkTarget),
            Other,
        }

        let mut sdk_version: Option<String> = None;
        let mut abi_major: Option<u32> = None;
        let mut section = Section::Root;
        let mut raw_entries: BTreeMap<SdkTarget, (Option<String>, Option<String>)> =
            BTreeMap::new();

        for (idx, raw_line) in content.lines().enumerate() {
            let line_no = idx + 1;
            let line = strip_toml_comment(raw_line).trim();
            if line.is_empty() {
                continue;
            }

            if line.starts_with('[') && line.ends_with(']') {
                let header = line[1..line.len() - 1].trim();
                if let Some(target_str) = header.strip_prefix("media.") {
                    let target = SdkTarget::parse(target_str)?;
                    section = Section::Media(target);
                    raw_entries.entry(target).or_insert((None, None));
                } else {
                    section = Section::Other;
                }
                continue;
            }

            let Some((key_raw, val_raw)) = line.split_once('=') else {
                return Err(MediaError::InvalidSdkLock(format!(
                    "第 {line_no} 行不是合法的 key = value 赋值"
                )));
            };
            let key = key_raw.trim();
            let val = val_raw.trim();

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
                (Section::Media(target), "filename") => {
                    let name = parse_toml_string(val, line_no)?;
                    if name.is_empty() {
                        return Err(MediaError::InvalidSdkLock(format!(
                            "第 {line_no} 行 filename 不能为空"
                        )));
                    }
                    let entry = raw_entries.entry(target).or_insert((None, None));
                    entry.0 = Some(name);
                }
                (Section::Media(target), "sha256") => {
                    let digest = parse_toml_string(val, line_no)?;
                    if digest.len() != 64 || !digest.bytes().all(|b| b.is_ascii_hexdigit()) {
                        return Err(MediaError::InvalidSdkLock(format!(
                            "第 {line_no} 行 sha256 必须为 64 位十六进制摘要"
                        )));
                    }
                    let entry = raw_entries.entry(target).or_insert((None, None));
                    entry.1 = Some(digest.to_ascii_lowercase());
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

        let mut media_artifacts = BTreeMap::new();
        for (target, (filename, sha256)) in raw_entries {
            let filename = filename.ok_or_else(|| {
                MediaError::InvalidSdkLock(format!("[media.{}] 缺少 filename", target.as_str()))
            })?;
            let sha256 = sha256.ok_or_else(|| {
                MediaError::InvalidSdkLock(format!("[media.{}] 缺少 sha256", target.as_str()))
            })?;
            media_artifacts.insert(target, LockedArtifact { filename, sha256 });
        }

        Ok(Self {
            sdk_version,
            abi_major,
            media_artifacts,
        })
    }

    /// 获取指定目标平台的锁定媒体产物条目。
    #[must_use]
    pub fn media_for(&self, target: SdkTarget) -> Option<&LockedArtifact> {
        self.media_artifacts.get(&target)
    }
}

/// 定位已解压的 `aoidos-sdk-media-<target>` 动态库目录布局。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SdkRuntimeLayout {
    sdk_root: PathBuf,
    host: HostOs,
}

impl SdkRuntimeLayout {
    /// 基于给定 SDK 根目录与宿主平台构造布局描述。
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
    #[must_use]
    pub fn shared_library_filename(&self, base_name: &str) -> String {
        match self.host {
            HostOs::Windows => format!("{base_name}.dll"),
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

fn strip_toml_comment(line: &str) -> &str {
    let mut in_quotes = false;
    for (idx, ch) in line.char_indices() {
        match ch {
            '"' => in_quotes = !in_quotes,
            '#' if !in_quotes => return &line[..idx],
            _ => {}
        }
    }
    line
}

fn parse_toml_string(raw: &str, line_no: usize) -> Result<String, MediaError> {
    if raw.len() >= 2 && raw.starts_with('"') && raw.ends_with('"') {
        Ok(raw[1..raw.len() - 1].to_owned())
    } else {
        Err(MediaError::InvalidSdkLock(format!(
            "第 {line_no} 行需要双引号字符串值"
        )))
    }
}
