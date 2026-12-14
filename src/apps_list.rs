//! Launcher application enumeration and launching, mirroring
//! `DesktopFileParser` (Linux) and `WinLnkFileParser` (Windows) usage in
//! the original App Launcher tool, plus its terminal-app preference list
//! (`terminallauncher.cpp`).
//!
//! Simplifications vs. the original (documented in `docs/PARITY.md`):
//! Windows lists every Start Menu `.lnk` (the original filters to
//! graphics categories via shortcut target parsing); launching splits
//! the Exec line on whitespace with simple quote handling.

use flameshot_gui::LauncherAppEntry;
use flameshot_platform::{list_desktop_apps, split_command_line};
use std::path::{Path, PathBuf};

/// An enumerable app plus whether it must run inside a terminal.
#[derive(Debug, Clone)]
pub struct AppChoice {
    /// Display entry for the launcher window.
    pub entry: LauncherAppEntry,
    /// Runs in a terminal emulator.
    pub terminal: bool,
}

/// Terminal preference list from the original `terminallauncher.cpp`.
const TERMINAL_APPS: &[(&str, &str)] = &[
    ("x-terminal-emulator", "-e"),
    ("xfce4-terminal", "-x"),
    ("konsole", "-e"),
    ("gnome-terminal", "--"),
    ("terminator", "-e"),
    ("terminology", "-e"),
    ("tilix", "-e"),
    ("xterm", "-e"),
    ("aterm", "-e"),
    ("Eterm", "-e"),
    ("rxvt", "-e"),
    ("urxvt", "-e"),
    ("ptyxis", "--"),
    ("kgx", "-e"),
    ("mate-terminal", "-x"),
    ("qterminal", "-e"),
    ("lxterminal", "-e"),
    ("ghostty", "-e"),
    ("kitty", "-e"),
    ("alacritty", "-e"),
    ("foot", "-e"),
    ("wezterm", "-e"),
    ("st", "-e"),
];

fn find_executable(name: &str) -> Option<PathBuf> {
    std::env::var_os("PATH").and_then(|paths| {
        std::env::split_paths(&paths).find_map(|dir| {
            let candidate = dir.join(name);
            candidate.is_file().then_some(candidate)
        })
    })
}

/// Preferred terminal `(program, arg)` from the original list.
pub fn preferred_terminal() -> Option<(&'static str, &'static str)> {
    TERMINAL_APPS
        .iter()
        .find(|(name, _)| find_executable(name).is_some())
        .copied()
}

// split_command_line lives in flameshot-platform (shared with tests).

/// Enumerate launchable apps for this platform.
pub fn enumerate_apps() -> Vec<AppChoice> {
    if cfg!(target_os = "linux") {
        let locale = std::env::var("LANG").unwrap_or_default();
        let locale = locale.split('.').next().unwrap_or("").to_string();
        let home = std::env::var("HOME").unwrap_or_default();
        let data_home = std::env::var("XDG_DATA_HOME")
            .ok()
            .filter(|s| !s.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(&home).join(".local/share"));
        let mut dirs: Vec<PathBuf> = vec![
            PathBuf::from("/usr/share/applications"),
            data_home.join("applications"),
        ];
        if let Ok(xdg) = std::env::var("XDG_DATA_DIRS") {
            for d in std::env::split_paths(&xdg) {
                dirs.push(d.join("applications"));
            }
        }
        let dir_refs: Vec<&Path> = dirs.iter().map(PathBuf::as_path).collect();
        return list_desktop_apps(&dir_refs, &locale)
            .into_iter()
            .map(|app| AppChoice {
                terminal: app.terminal,
                entry: LauncherAppEntry {
                    name: app.name,
                    exec: app.exec,
                    terminal: app.terminal,
                },
            })
            .collect();
    }
    if cfg!(windows) {
        let mut roots: Vec<PathBuf> = Vec::new();
        if let Ok(appdata) = std::env::var("APPDATA") {
            roots.push(PathBuf::from(appdata).join(r"Microsoft\Windows\Start Menu\Programs"));
        }
        if let Ok(programdata) = std::env::var("ProgramData") {
            roots.push(PathBuf::from(programdata).join(r"Microsoft\Windows\Start Menu\Programs"));
        }
        let mut out = Vec::new();
        for root in roots {
            collect_lnk(&root, &mut out);
        }
        out.sort_by(|a, b| {
            a.entry
                .name
                .to_lowercase()
                .cmp(&b.entry.name.to_lowercase())
        });
        return out;
    }
    if cfg!(target_os = "macos") {
        let mut out = Vec::new();
        if let Ok(rd) = std::fs::read_dir("/Applications") {
            for entry in rd.flatten() {
                let path = entry.path();
                if path.extension().map(|e| e == "app") == Some(true) {
                    out.push(AppChoice {
                        terminal: false,
                        entry: LauncherAppEntry {
                            name: path
                                .file_stem()
                                .and_then(|s| s.to_str())
                                .unwrap_or("")
                                .to_string(),
                            exec: path.to_string_lossy().into_owned(),
                            terminal: false,
                        },
                    });
                }
            }
        }
        out.sort_by(|a, b| {
            a.entry
                .name
                .to_lowercase()
                .cmp(&b.entry.name.to_lowercase())
        });
        return out;
    }
    Vec::new()
}

#[cfg_attr(not(windows), allow(dead_code))]
fn collect_lnk(dir: &Path, out: &mut Vec<AppChoice>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_lnk(&path, out);
        } else if path.extension().map(|e| e == "lnk") == Some(true) {
            out.push(AppChoice {
                terminal: false,
                entry: LauncherAppEntry {
                    name: path
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .unwrap_or("")
                        .to_string(),
                    exec: path.to_string_lossy().into_owned(),
                    terminal: false,
                },
            });
        }
    }
}

/// Launch `exec` detached. `image_path`, when set, replaces `%F/%f`
/// tokens or is appended as the final argument (launcher flow).
pub fn launch_exec(exec: &str, terminal: bool, image_path: Option<&str>) -> Result<(), String> {
    // A whole existing file path (.lnk, .exe) must never be split on
    // whitespace — Start Menu paths always contain spaces/backslashes.
    let exec_path = Path::new(exec);
    if cfg!(target_os = "macos") && exec.ends_with(".app") && exec_path.exists() {
        let mut cmd = std::process::Command::new("open");
        cmd.arg(exec);
        if let Some(img) = image_path {
            cmd.arg(img);
        }
        return cmd
            .spawn()
            .map(|_| ())
            .map_err(|e| format!("open failed: {e}"));
    }
    if exec_path.is_file() {
        let mut cmd = std::process::Command::new(exec);
        if let Some(img) = image_path {
            cmd.arg(img);
        }
        return cmd
            .spawn()
            .map(|_| ())
            .map_err(|e| format!("launch failed ({exec}): {e}"));
    }
    let mut parts = split_command_line(exec);
    if parts.is_empty() {
        return Err("empty command".into());
    }
    if let Some(img) = image_path {
        let mut replaced = false;
        for p in &mut parts {
            if p.contains("%F") || p.contains("%f") {
                *p = p.replace("%F", img).replace("%f", img);
                replaced = true;
            }
        }
        if !replaced {
            parts.push(img.to_string());
        }
    }
    // Drop freedesktop field codes that were not substituted.
    parts.retain(|p| !matches!(p.as_str(), "%U" | "%u" | "%F" | "%f" | "%i" | "%c" | "%k"));
    if parts.is_empty() {
        return Err("empty command after removing field codes".into());
    }

    if cfg!(target_os = "macos") && parts[0].ends_with(".app") {
        let mut cmd = std::process::Command::new("open");
        cmd.arg(&parts[0]).args(&parts[1..]);
        return cmd
            .spawn()
            .map(|_| ())
            .map_err(|e| format!("open failed: {e}"));
    }

    if terminal {
        let Some((term, flag)) = preferred_terminal() else {
            return Err("no terminal emulator found".into());
        };
        let mut cmd = std::process::Command::new(term);
        cmd.arg(flag).args(&parts);
        return cmd
            .spawn()
            .map(|_| ())
            .map_err(|e| format!("terminal launch failed: {e}"));
    }

    std::process::Command::new(&parts[0])
        .args(&parts[1..])
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("launch failed ({}) : {e}", parts[0]))
}
