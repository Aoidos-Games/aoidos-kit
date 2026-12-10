//! 实际平台原生 SDK 发现入口（可选 `sdk-discovery` feature）。

use std::ffi::OsString;
use std::path::PathBuf;

/// 查找 MSVC Build Tools 环境变量，供原生构建脚本定位 Windows SDK 与 CRT。
///
/// # Errors
/// 非 Windows 宿主或未找到 MSVC Build Tools 时返回可读错误说明。
pub fn msvc_environment(target: &str) -> Result<Vec<(OsString, OsString)>, String> {
    if !target.contains("windows-msvc") {
        return Ok(Vec::new());
    }

    #[cfg(windows)]
    {
        cc::windows_registry::find_tool(target, "cl.exe")
            .map(|tool| {
                tool.get_envs()
                    .map(|(key, value)| (key.to_os_string(), value.to_os_string()))
                    .collect()
            })
            .ok_or_else(|| {
                "未找到 MSVC Build Tools / Windows SDK；请安装平台 SDK 后重试".to_owned()
            })
    }
    #[cfg(not(windows))]
    {
        Err("未找到 MSVC Build Tools / Windows SDK；请安装平台 SDK 后重试".to_owned())
    }
}

/// 通过 `xcrun` 定位 Apple macOS SDK；非 macOS 平台返回 `Ok(None)`。
///
/// # Errors
/// macOS 上调用 `xcrun` 失败或返回的 SDK 目录不存在时返回诊断信息。
pub fn macos_sdk_path() -> Result<Option<PathBuf>, String> {
    if !cfg!(target_os = "macos") {
        return Ok(None);
    }
    let output = std::process::Command::new("xcrun")
        .args(["--sdk", "macosx", "--show-sdk-path"])
        .output()
        .map_err(|error| format!("无法定位 Apple SDK：{error}"))?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).into_owned());
    }
    let path = PathBuf::from(String::from_utf8_lossy(&output.stdout).trim());
    if !path.is_dir() {
        return Err(format!("Apple SDK 不存在：{}", path.display()));
    }
    Ok(Some(path))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn non_msvc_target_returns_empty_environment() {
        assert_eq!(msvc_environment("x86_64-unknown-linux-gnu"), Ok(Vec::new()));
    }

    #[cfg(not(target_os = "macos"))]
    #[test]
    fn non_macos_host_returns_none_for_macos_sdk() {
        assert_eq!(macos_sdk_path(), Ok(None));
    }
}
