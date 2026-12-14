//! Launch-at-startup integration, mirroring
//! `ConfigHandler::setStartupLaunch` per platform:
//! - Linux: `~/.config/autostart/Flameshot.desktop` (XDG config dir);
//! - Windows: `HKCU\...\CurrentVersion\Run` value `Flameshot` plus the
//!   `App Paths\flameshot.exe` working-directory entry;
//! - macOS: login item via `osascript` / System Events (same approach
//!   as the original, whose comment acknowledges a more official API
//!   was not found).
//!
//! The content builders are pure and tested on every platform; only the
//! side-effecting impls are cfg-gated.

use crate::{Autostart, PlatformError};
use std::path::{Path, PathBuf};

/// Windows registry key holding the autostart value.
pub const RUN_KEY: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Run";
/// Name of the Windows autostart registry value.
pub const RUN_VALUE_NAME: &str = "Flameshot";
/// Windows `App Paths` subkey used by the original to pin the workdir.
pub const APP_PATHS_KEY: &str =
    r"SOFTWARE\Microsoft\Windows\CurrentVersion\App Paths\flameshot.exe";

/// Exact `.desktop` content the original writes to the autostart dir.
#[must_use]
pub fn autostart_desktop_entry() -> String {
    "[Desktop Entry]\nName=flameshot\nIcon=flameshot\nExec=flameshot\nTerminal=false\nType=Application\nX-GNOME-Autostart-enabled=true\n"
        .to_string()
}

/// Path of the Linux autostart file under a config dir.
#[must_use]
pub fn autostart_file_path(config_dir: &Path) -> PathBuf {
    config_dir.join("autostart").join("Flameshot.desktop")
}

/// `osascript` argv (including program name) to add/remove the macOS
/// login item, mirroring the original exactly.
#[must_use]
pub fn macos_login_item_args(enabled: bool) -> Vec<String> {
    let script = if enabled {
        "tell application \"System Events\" to make login item at end with properties {name: \"Flameshot\",path:\"/Applications/flameshot.app\", hidden:false}"
    } else {
        "tell application \"System Events\" to delete login item \"Flameshot\""
    };
    vec![
        "osascript".to_string(),
        "-e".to_string(),
        script.to_string(),
    ]
}

// Used only by the Linux impl below (cfg-gated); allow dead_code elsewhere.
#[allow(dead_code)]
fn config_home() -> PathBuf {
    config_home_from(
        std::env::var("XDG_CONFIG_HOME").ok().as_deref(),
        std::env::var("HOME").ok().as_deref(),
    )
}

/// XDG config home resolution: only absolute paths are honoured (per the
/// XDG basedir spec, relative values are ignored); with neither variable
/// set, falls back to a temp-dir location instead of a cwd-relative path.
#[allow(dead_code)]
fn config_home_from(xdg_config_home: Option<&str>, home: Option<&str>) -> PathBuf {
    if let Some(x) = xdg_config_home {
        let p = Path::new(x);
        if p.is_absolute() {
            return p.to_path_buf();
        }
    }
    if let Some(h) = home {
        let p = Path::new(h);
        if p.is_absolute() {
            return p.join(".config");
        }
    }
    std::env::temp_dir()
}

#[cfg(test)]
mod tests {
    use super::config_home_from;
    use std::path::PathBuf;

    #[test]
    fn absolute_xdg_wins() {
        #[cfg(windows)]
        let xdg = r"C:\xdg";
        #[cfg(not(windows))]
        let xdg = "/xdg";
        #[cfg(windows)]
        let home = r"C:\Users\u";
        #[cfg(not(windows))]
        let home = "/home/u";
        let got = config_home_from(Some(xdg), Some(home));
        assert_eq!(got, PathBuf::from(xdg));
    }

    #[test]
    fn relative_xdg_is_ignored() {
        #[cfg(windows)]
        let home = r"C:\Users\u";
        #[cfg(not(windows))]
        let home = "/home/u";
        let got = config_home_from(Some("relative/path"), Some(home));
        assert_eq!(got, PathBuf::from(home).join(".config"));
    }

    #[test]
    fn no_env_falls_back_to_temp_not_cwd() {
        let got = config_home_from(None, None);
        assert!(got.is_absolute());
    }
}

/// Platform autostart service.
#[derive(Debug, Default)]
pub struct PlatformAutostart;

impl Autostart for PlatformAutostart {
    #[cfg(target_os = "linux")]
    fn set_enabled(&self, enabled: bool) -> Result<(), PlatformError> {
        let path = autostart_file_path(&config_home());
        if enabled {
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent).map_err(|e| PlatformError::Io(e.to_string()))?;
            }
            std::fs::write(&path, autostart_desktop_entry())
                .map_err(|e| PlatformError::Io(e.to_string()))
        } else if path.exists() {
            std::fs::remove_file(&path).map_err(|e| PlatformError::Io(e.to_string()))
        } else {
            Ok(())
        }
    }

    #[cfg(target_os = "linux")]
    fn is_enabled(&self) -> Result<bool, PlatformError> {
        Ok(autostart_file_path(&config_home()).exists())
    }

    #[cfg(windows)]
    fn set_enabled(&self, enabled: bool) -> Result<(), PlatformError> {
        use winreg::enums::{HKEY_CURRENT_USER, KEY_SET_VALUE};
        let hkcu = winreg::RegKey::predef(HKEY_CURRENT_USER);
        if enabled {
            let exe = std::env::current_exe().map_err(|e| PlatformError::Io(e.to_string()))?;
            let run = hkcu
                .create_subkey(RUN_KEY)
                .map_err(|e| PlatformError::Io(e.to_string()))?;
            run.0
                .set_value(RUN_VALUE_NAME, &exe.to_string_lossy().as_ref())
                .map_err(|e| PlatformError::Io(e.to_string()))?;
            let app_paths = hkcu
                .create_subkey(APP_PATHS_KEY)
                .map_err(|e| PlatformError::Io(e.to_string()))?;
            let workdir = exe
                .parent()
                .map(|p| p.to_string_lossy().into_owned())
                .unwrap_or_default();
            app_paths
                .0
                .set_value("Path", &workdir.as_str())
                .map_err(|e| PlatformError::Io(e.to_string()))?;
            Ok(())
        } else {
            let run = hkcu
                .create_subkey(RUN_KEY)
                .map_err(|e| PlatformError::Io(e.to_string()))?;
            let _ = run.0.delete_value(RUN_VALUE_NAME);
            if let Ok(app_paths) = hkcu.open_subkey_with_flags(APP_PATHS_KEY, KEY_SET_VALUE) {
                let _ = app_paths.delete_value("Path");
            }
            Ok(())
        }
    }

    #[cfg(windows)]
    fn is_enabled(&self) -> Result<bool, PlatformError> {
        use winreg::enums::HKEY_CURRENT_USER;
        let hkcu = winreg::RegKey::predef(HKEY_CURRENT_USER);
        Ok(match hkcu.open_subkey(RUN_KEY) {
            Ok(run) => run.get_value::<String, _>(RUN_VALUE_NAME).is_ok(),
            Err(_) => false,
        })
    }

    #[cfg(target_os = "macos")]
    fn set_enabled(&self, enabled: bool) -> Result<(), PlatformError> {
        let args = macos_login_item_args(enabled);
        let status = std::process::Command::new(&args[0])
            .args(&args[1..])
            .status()
            .map_err(|e| PlatformError::Io(e.to_string()))?;
        if status.success() {
            Ok(())
        } else {
            Err(PlatformError::Io(format!("osascript exited with {status}")))
        }
    }

    #[cfg(target_os = "macos")]
    fn is_enabled(&self) -> Result<bool, PlatformError> {
        let output = std::process::Command::new("osascript")
            .args([
                "-e",
                "tell application \"System Events\" to get name of login items",
            ])
            .output()
            .map_err(|e| PlatformError::Io(e.to_string()))?;
        let text = String::from_utf8_lossy(&output.stdout);
        Ok(text.contains("Flameshot"))
    }

    #[cfg(not(any(target_os = "linux", windows, target_os = "macos")))]
    fn set_enabled(&self, _enabled: bool) -> Result<(), PlatformError> {
        Err(PlatformError::Unsupported)
    }

    #[cfg(not(any(target_os = "linux", windows, target_os = "macos")))]
    fn is_enabled(&self) -> Result<bool, PlatformError> {
        Err(PlatformError::Unsupported)
    }
}
