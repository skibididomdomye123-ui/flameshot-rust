//! Application enumeration for the launcher tool, mirroring
//! `DesktopFileParser` (`src/utils/desktopfileparse.{h,cpp}`) on Linux.
//! The parser is pure text-in/value-out; directory scanning is a thin
//! filesystem wrapper used by the binary on Linux.

use std::path::Path;

/// One launchable application entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DesktopApp {
    /// Display name (localised when a locale was requested).
    pub name: String,
    /// Exec line (may contain `%` field codes, as in the original).
    pub exec: String,
    /// Icon name or path.
    pub icon: String,
    /// Categories from the `Categories` key (`;`-separated).
    pub categories: Vec<String>,
    /// Runs in a terminal (`Terminal=true`).
    pub terminal: bool,
    /// Hidden from menus (`NoDisplay=true`).
    pub no_display: bool,
}

/// Parse a `.desktop` file's text (system locale).
#[must_use]
pub fn parse_desktop_entry(text: &str) -> Option<DesktopApp> {
    parse_desktop_entry_with_locale(text, "")
}

/// Parse a `.desktop` file preferring `Name[<locale>]` when present
/// (original `DesktopFileParser` selects the locale name the same way).
#[must_use]
pub fn parse_desktop_entry_with_locale(text: &str, locale: &str) -> Option<DesktopApp> {
    let mut in_entry = false;
    let mut name: Option<String> = None;
    let mut localized: Option<String> = None;
    let mut exec: Option<String> = None;
    let mut icon = String::new();
    let mut categories: Vec<String> = Vec::new();
    let mut terminal = false;
    let mut no_display = false;
    for raw in text.lines() {
        let line = raw.trim();
        if line.starts_with('[') && line.ends_with(']') {
            in_entry = line == "[Desktop Entry]";
            continue;
        }
        if !in_entry {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let key = key.trim();
        let value = value.trim();
        match key {
            "Name" => name = Some(value.to_string()),
            "Exec" => exec = Some(value.to_string()),
            "Icon" => icon = value.to_string(),
            "Terminal" => terminal = value.eq_ignore_ascii_case("true"),
            "NoDisplay" => no_display = value.eq_ignore_ascii_case("true"),
            "Categories" => {
                categories = value
                    .split(';')
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .collect();
            }
            other => {
                if let Some((loc, _)) = other
                    .strip_prefix("Name[")
                    .and_then(|rest| rest.split_once(']'))
                {
                    if loc == locale && !locale.is_empty() {
                        localized = Some(value.to_string());
                    }
                }
            }
        }
    }
    Some(DesktopApp {
        name: localized.or(name)?,
        exec: exec?,
        icon,
        categories,
        terminal,
        no_display,
    })
}

/// Scan `dirs` for `.desktop` files and parse them (the binary calls
/// this with the XDG applications directories on Linux).
#[must_use]
pub fn list_desktop_apps(dirs: &[&Path], locale: &str) -> Vec<DesktopApp> {
    let mut apps = Vec::new();
    for dir in dirs {
        let Ok(entries) = std::fs::read_dir(dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().map(|e| e == "desktop") != Some(true) {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(&path) else {
                continue;
            };
            if let Some(app) = parse_desktop_entry_with_locale(&text, locale) {
                if !app.no_display {
                    apps.push(app);
                }
            }
        }
    }
    apps.sort_by_key(|a| a.name.to_lowercase());
    apps.dedup_by(|a, b| a.name == b.name && a.exec == b.exec);
    apps
}

/// Split a command line on whitespace honouring single/double quotes.
/// Inside double quotes a backslash escapes only `\"` and `\\`, so
/// Windows paths in quotes keep their backslashes; elsewhere a
/// backslash escapes the next character (POSIX Exec-line behaviour).
#[must_use]
pub fn split_command_line(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut current = String::new();
    let mut chars = s.chars().peekable();
    let mut in_single = false;
    let mut in_double = false;
    while let Some(c) = chars.next() {
        match c {
            '\\' if !in_single => {
                let next_is_special = matches!(chars.peek(), Some('"' | '\\'));
                if !in_double || next_is_special {
                    if let Some(next) = chars.next() {
                        current.push(next);
                        continue;
                    }
                }
                current.push(c);
            }
            '\'' if !in_double => in_single = !in_single,
            '"' if !in_single => in_double = !in_double,
            c if c.is_whitespace() && !in_single && !in_double => {
                if !current.is_empty() {
                    out.push(std::mem::take(&mut current));
                }
            }
            c => current.push(c),
        }
    }
    if !current.is_empty() {
        out.push(current);
    }
    out
}
