//! 跨平台标准用户目录解析（Windows / macOS / Linux）。

use std::env;
use std::path::PathBuf;

fn env_path(name: &str) -> Option<PathBuf> {
    env::var_os(name).map(PathBuf::from)
}

/// 返回当前系统的应用配置目录（如 `<config_base>/<app_name>`）。
///
/// 环境变量缺失、非绝对路径或当前系统不受支持时返回 `None`。
pub fn config_dir(app_name: &str) -> Option<PathBuf> {
    config_dir_for(env::consts::OS, app_name, env_path)
}

/// 返回当前系统的应用数据目录（如 `<data_base>/<app_name>`）。
///
/// 环境变量缺失、非绝对路径或当前系统不受支持时返回 `None`。
pub fn data_dir(app_name: &str) -> Option<PathBuf> {
    data_dir_for(env::consts::OS, app_name, env_path)
}

/// 返回当前系统的应用缓存目录（如 `<cache_base>/<app_name>`）。
///
/// 环境变量缺失、非绝对路径或当前系统不受支持时返回 `None`。
pub fn cache_dir(app_name: &str) -> Option<PathBuf> {
    cache_dir_for(env::consts::OS, app_name, env_path)
}

/// 按指定操作系统与环境变量查询函数解析应用配置目录。
///
/// - Windows：`%APPDATA%\<app_name>`
/// - macOS：`$HOME/Library/Application Support/<app_name>`
/// - Linux：`$XDG_CONFIG_HOME/<app_name>` 或 `$HOME/.config/<app_name>`
pub fn config_dir_for(
    os: &str,
    app_name: &str,
    lookup: impl Fn(&str) -> Option<PathBuf>,
) -> Option<PathBuf> {
    let absolute = |name| lookup(name).filter(|path| path.is_absolute());
    let mut base = match os {
        "windows" => absolute("APPDATA")?,
        "macos" => {
            let mut path = absolute("HOME")?;
            path.push("Library");
            path.push("Application Support");
            path
        }
        "linux" => absolute("XDG_CONFIG_HOME").or_else(|| {
            let mut home = absolute("HOME")?;
            home.push(".config");
            Some(home)
        })?,
        _ => return None,
    };
    base.push(app_name);
    Some(base)
}

/// 按指定操作系统与环境变量查询函数解析应用数据目录。
///
/// - Windows：`%LOCALAPPDATA%\<app_name>`
/// - macOS：`$HOME/Library/Application Support/<app_name>`
/// - Linux：`$XDG_DATA_HOME/<app_name>` 或 `$HOME/.local/share/<app_name>`
pub fn data_dir_for(
    os: &str,
    app_name: &str,
    lookup: impl Fn(&str) -> Option<PathBuf>,
) -> Option<PathBuf> {
    let absolute = |name| lookup(name).filter(|path| path.is_absolute());
    let mut base = match os {
        "windows" => absolute("LOCALAPPDATA")?,
        "macos" => {
            let mut path = absolute("HOME")?;
            path.push("Library");
            path.push("Application Support");
            path
        }
        "linux" => absolute("XDG_DATA_HOME").or_else(|| {
            let mut home = absolute("HOME")?;
            home.push(".local");
            home.push("share");
            Some(home)
        })?,
        _ => return None,
    };
    base.push(app_name);
    Some(base)
}

/// 按指定操作系统与环境变量查询函数解析应用缓存目录。
///
/// - Windows：`%LOCALAPPDATA%\<app_name>\Cache`
/// - macOS：`$HOME/Library/Caches/<app_name>`
/// - Linux：`$XDG_CACHE_HOME/<app_name>` 或 `$HOME/.cache/<app_name>`
pub fn cache_dir_for(
    os: &str,
    app_name: &str,
    lookup: impl Fn(&str) -> Option<PathBuf>,
) -> Option<PathBuf> {
    let absolute = |name| lookup(name).filter(|path| path.is_absolute());
    match os {
        "windows" => {
            let mut path = absolute("LOCALAPPDATA")?;
            path.push(app_name);
            path.push("Cache");
            Some(path)
        }
        "macos" => {
            let mut path = absolute("HOME")?;
            path.push("Library");
            path.push("Caches");
            path.push(app_name);
            Some(path)
        }
        "linux" => {
            let mut base = absolute("XDG_CACHE_HOME").or_else(|| {
                let mut home = absolute("HOME")?;
                home.push(".cache");
                Some(home)
            })?;
            base.push(app_name);
            Some(base)
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn absolute_fixture(name: &str) -> PathBuf {
        #[cfg(windows)]
        let base = PathBuf::from(r"C:\aoidos-test");
        #[cfg(not(windows))]
        let base = PathBuf::from("/aoidos-test");
        base.join(name)
    }

    #[test]
    fn resolves_config_and_data_directories_for_all_platforms() {
        let home = absolute_fixture("aoidos-home");
        let appdata = absolute_fixture("aoidos-roaming");
        let local_appdata = absolute_fixture("aoidos-local");
        let xdg_config = absolute_fixture("aoidos-xdg-config");
        let xdg_data = absolute_fixture("aoidos-xdg-data");

        let lookup = |key: &str| match key {
            "HOME" => Some(home.clone()),
            "APPDATA" => Some(appdata.clone()),
            "LOCALAPPDATA" => Some(local_appdata.clone()),
            "XDG_CONFIG_HOME" => Some(xdg_config.clone()),
            "XDG_DATA_HOME" => Some(xdg_data.clone()),
            _ => None,
        };

        assert_eq!(
            config_dir_for("windows", "aoidos-historia", lookup),
            Some(appdata.join("aoidos-historia"))
        );
        assert_eq!(
            data_dir_for("windows", "aoidos-historia", lookup),
            Some(local_appdata.join("aoidos-historia"))
        );
        assert_eq!(
            config_dir_for("macos", "aoidos-historia", lookup),
            Some(
                home.join("Library")
                    .join("Application Support")
                    .join("aoidos-historia")
            )
        );
        assert_eq!(
            data_dir_for("macos", "aoidos-historia", lookup),
            Some(
                home.join("Library")
                    .join("Application Support")
                    .join("aoidos-historia")
            )
        );
        assert_eq!(
            config_dir_for("linux", "aoidos-historia", lookup),
            Some(xdg_config.join("aoidos-historia"))
        );
        assert_eq!(
            data_dir_for("linux", "aoidos-historia", lookup),
            Some(xdg_data.join("aoidos-historia"))
        );
        assert_eq!(config_dir_for("freebsd", "aoidos-historia", lookup), None);
        assert_eq!(data_dir_for("freebsd", "aoidos-historia", lookup), None);
    }

    #[test]
    fn linux_falls_back_to_home_when_xdg_is_missing_or_relative() {
        let home = absolute_fixture("aoidos-home-fallback");
        let relative = PathBuf::from("relative/xdg");

        assert_eq!(
            config_dir_for("linux", "aoidos-historia", |key| match key {
                "XDG_CONFIG_HOME" => Some(relative.clone()),
                "HOME" => Some(home.clone()),
                _ => None,
            }),
            Some(home.join(".config").join("aoidos-historia"))
        );
        assert_eq!(
            data_dir_for("linux", "aoidos-historia", |key| match key {
                "XDG_DATA_HOME" => Some(relative.clone()),
                "HOME" => Some(home.clone()),
                _ => None,
            }),
            Some(home.join(".local").join("share").join("aoidos-historia"))
        );
        assert_eq!(
            cache_dir_for("linux", "aoidos-echo", |key| match key {
                "XDG_CACHE_HOME" => Some(relative.clone()),
                "HOME" => Some(home.clone()),
                _ => None,
            }),
            Some(home.join(".cache").join("aoidos-echo"))
        );
    }

    #[test]
    fn resolves_cache_directory_for_all_platforms() {
        let home = absolute_fixture("aoidos-home");
        let local_appdata = absolute_fixture("aoidos-local");
        let xdg_cache = absolute_fixture("aoidos-xdg-cache");

        let lookup = |key: &str| match key {
            "HOME" => Some(home.clone()),
            "LOCALAPPDATA" => Some(local_appdata.clone()),
            "XDG_CACHE_HOME" => Some(xdg_cache.clone()),
            _ => None,
        };

        assert_eq!(
            cache_dir_for("windows", "aoidos-echo", lookup),
            Some(local_appdata.join("aoidos-echo").join("Cache"))
        );
        assert_eq!(
            cache_dir_for("macos", "aoidos-echo", lookup),
            Some(home.join("Library").join("Caches").join("aoidos-echo"))
        );
        assert_eq!(
            cache_dir_for("linux", "aoidos-echo", lookup),
            Some(xdg_cache.join("aoidos-echo"))
        );
        assert_eq!(cache_dir_for("freebsd", "aoidos-echo", lookup), None);
    }

    #[test]
    fn rejects_missing_relative_and_unsupported_directory_bases() {
        let missing = |_name: &str| None;
        assert_eq!(config_dir_for("linux", "app", missing), None);
        assert_eq!(data_dir_for("windows", "app", missing), None);
        assert_eq!(cache_dir_for("macos", "app", missing), None);

        let relative = |name: &str| match name {
            "XDG_CONFIG_HOME" | "XDG_DATA_HOME" | "XDG_CACHE_HOME" | "HOME" => {
                Some(PathBuf::from("relative/base"))
            }
            _ => None,
        };
        assert_eq!(config_dir_for("linux", "app", relative), None);
        assert_eq!(data_dir_for("linux", "app", relative), None);
        assert_eq!(cache_dir_for("linux", "app", relative), None);
        assert_eq!(config_dir_for("plan9", "app", relative), None);
        assert_eq!(data_dir_for("plan9", "app", relative), None);
        assert_eq!(cache_dir_for("plan9", "app", relative), None);
    }

    #[test]
    fn windows_config_and_cache_require_their_specific_variables() {
        let only_local = |name: &str| match name {
            "LOCALAPPDATA" => Some(absolute_fixture("local-only")),
            _ => None,
        };
        assert_eq!(config_dir_for("windows", "app", only_local), None);
        assert_eq!(
            data_dir_for("windows", "app", only_local),
            Some(absolute_fixture("local-only").join("app"))
        );
        assert_eq!(
            cache_dir_for("windows", "app", only_local),
            Some(absolute_fixture("local-only").join("app").join("Cache"))
        );
    }
}
