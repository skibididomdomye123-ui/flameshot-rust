//! Screenshot filename generation, mirroring `FileNameHandler`
//! (`src/utils/filenamehandler.cpp`) and `strfparse`:
//! - the configured pattern is expanded with `strftime`-style specifiers;
//! - `/` becomes U+2044 (fraction slash) and `:` becomes `-` so the result
//!   is a valid filename on every filesystem;
//! - a directory destination gets a generated name, a file destination
//!   keeps its base name and gets the configured format suffix (or its
//!   own suffix, or `.png`);
//! - existing files are de-duplicated with `_1`, `_2`, ... suffixes.
//!
//! The original uses the C library `strftime` with the system locale and
//! local time. This module expands a documented subset of specifiers from
//! explicit [`DateTimeParts`] (UTC when derived from [`DateTimeParts::now`]),
//! which keeps the logic deterministic and testable.

use crate::config::DEFAULT_FILENAME_PATTERN;
use std::time::{SystemTime, UNIX_EPOCH};

/// Broken-down calendar date/time used for pattern expansion.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DateTimeParts {
    /// Full year (e.g. 2026).
    pub year: i32,
    /// Month 1..=12.
    pub month: u32,
    /// Day of month 1..=31.
    pub day: u32,
    /// Hour 0..=23.
    pub hour: u32,
    /// Minute 0..=59.
    pub minute: u32,
    /// Second 0..=59.
    pub second: u32,
    /// Weekday 0=Sunday .. 6=Saturday.
    pub weekday: u32,
}

impl DateTimeParts {
    /// Construct from a civil date/time, computing the weekday
    /// (Sakamoto's algorithm).
    #[must_use]
    pub fn from_civil(
        year: i32,
        month: u32,
        day: u32,
        hour: u32,
        minute: u32,
        second: u32,
    ) -> Self {
        let y = if month < 3 { year - 1 } else { year };
        let offsets = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
        let weekday = (y + y / 4 - y / 100
            + y / 400
            + offsets[(month as usize).saturating_sub(1).min(11)]
            + day as i32)
            .rem_euclid(7) as u32;
        Self {
            year,
            month,
            day,
            hour,
            minute,
            second,
            weekday,
        }
    }

    /// Current UTC time (the original uses local time via `strftime`;
    /// local-time conversion is documented as pending in `docs/PARITY.md`).
    #[must_use]
    pub fn now() -> Self {
        let secs = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_secs() as i64);
        Self::from_unix_utc(secs)
    }

    /// Convert seconds since the Unix epoch (UTC) to civil parts.
    #[must_use]
    pub fn from_unix_utc(secs: i64) -> Self {
        let days = secs.div_euclid(86_400);
        let rem = secs.rem_euclid(86_400);
        let (year, month, day) = civil_from_days(days);
        // 1970-01-01 was a Thursday (weekday 4 with Sunday=0).
        let weekday = (days + 4).rem_euclid(7) as u32;
        Self {
            year,
            month,
            day,
            hour: (rem / 3600) as u32,
            minute: ((rem % 3600) / 60) as u32,
            second: (rem % 60) as u32,
            weekday,
        }
    }

    fn day_of_year(&self) -> u32 {
        const DAYS: [u32; 12] = [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
        let leap = (self.year % 4 == 0 && self.year % 100 != 0) || self.year % 400 == 0;
        let mut total = self.day;
        for (i, d) in DAYS.iter().enumerate() {
            if (i as u32) + 1 < self.month {
                total += *d;
                if i == 1 && leap {
                    total += 1;
                }
            }
        }
        total
    }
}

/// Howard Hinnant's civil-from-days algorithm (public domain).
fn civil_from_days(z: i64) -> (i32, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u32;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = i64::from(yoe) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    ((if m <= 2 { y + 1 } else { y }) as i32, m, d)
}

const WEEKDAY_SHORT: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
const WEEKDAY_LONG: [&str; 7] = [
    "Sunday",
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
];
const MONTH_SHORT: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];
const MONTH_LONG: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

/// Expand a filename pattern at `when`, then sanitise `/` and `:` for the
/// filesystem exactly like `FileNameHandler::parseFilename` does.
/// An empty pattern falls back to [`DEFAULT_FILENAME_PATTERN`]; trailing
/// `%` characters are chopped (original behaviour).
#[must_use]
pub fn expand_filename_pattern(pattern: &str, when: DateTimeParts) -> String {
    let pattern = if pattern.is_empty() {
        DEFAULT_FILENAME_PATTERN
    } else {
        pattern
    };
    // Note: no trailing-% chopping here. The original's chop in
    // parseFilename is dead code (its result is overwritten by the
    // strftime pass over the raw name), so a trailing '%' survives.
    let mut out = String::with_capacity(pattern.len() + 16);
    let mut chars = pattern.chars();
    while let Some(c) = chars.next() {
        if c != '%' {
            out.push(c);
            continue;
        }
        let Some(spec) = chars.next() else {
            out.push('%');
            break;
        };
        match spec {
            'F' => out.push_str(&format!(
                "{:04}-{:02}-{:02}",
                when.year, when.month, when.day
            )),
            'T' => out.push_str(&format!(
                "{:02}:{:02}:{:02}",
                when.hour, when.minute, when.second
            )),
            'Y' => out.push_str(&format!("{:04}", when.year)),
            'y' => out.push_str(&format!("{:02}", when.year.rem_euclid(100))),
            'm' => out.push_str(&format!("{:02}", when.month)),
            'd' => out.push_str(&format!("{:02}", when.day)),
            'e' => out.push_str(&format!("{:2}", when.day)),
            'H' => out.push_str(&format!("{:02}", when.hour)),
            'I' => {
                let h12 = when.hour % 12;
                out.push_str(&format!("{:02}", if h12 == 0 { 12 } else { h12 }));
            }
            'M' => out.push_str(&format!("{:02}", when.minute)),
            'S' => out.push_str(&format!("{:02}", when.second)),
            'p' => out.push_str(if when.hour < 12 { "AM" } else { "PM" }),
            'j' => out.push_str(&format!("{:03}", when.day_of_year())),
            'a' => out.push_str(WEEKDAY_SHORT[(when.weekday % 7) as usize]),
            'A' => out.push_str(WEEKDAY_LONG[(when.weekday % 7) as usize]),
            'b' | 'h' => out.push_str(MONTH_SHORT[(when.month.saturating_sub(1).min(11)) as usize]),
            'B' => out.push_str(MONTH_LONG[(when.month.saturating_sub(1).min(11)) as usize]),
            '%' => out.push('%'),
            other => {
                out.push('%');
                out.push(other);
            }
        }
    }
    out.replace('/', "\u{2044}").replace(':', "-")
}

/// Qt paths always use `/` as separator (even on Windows); normalise so
/// generated paths and `exists` predicates see one consistent form.
fn normalize_seps(s: &str) -> String {
    s.replace('\\', "/")
}

/// Split a normalised path into (parent-with-trailing-slash, file name).
fn split_parent(path: &str) -> (String, &str) {
    match path.rfind('/') {
        Some(idx) => (path[..=idx].to_string(), &path[idx + 1..]),
        None => (String::new(), path),
    }
}

/// Append `_1`, `_2`, ... to the base name until `exists` reports the
/// candidate free (original `autoNumerateDuplicate`).
pub fn auto_numerate_duplicate(path: &str, exists: &dyn Fn(&str) -> bool) -> String {
    let path = normalize_seps(path);
    if !exists(&path) {
        return path;
    }
    let (parent, file_name) = split_parent(&path);
    let (stem, suffix) = match file_name.rfind('.') {
        Some(dot) if dot > 0 => (&file_name[..dot], &file_name[dot + 1..]),
        _ => (file_name, ""),
    };
    let mut i = 1u32;
    loop {
        let candidate = if suffix.is_empty() {
            format!("{parent}{stem}_{i}")
        } else {
            format!("{parent}{stem}_{i}.{suffix}")
        };
        if !exists(&candidate) {
            return candidate;
        }
        i += 1;
    }
}

/// Turn a possibly-incomplete destination into a concrete file path
/// (original `properScreenshotPath`). `is_dir` says whether `path` is an
/// existing directory (the caller checks the filesystem so this function
/// stays pure and testable); `exists` reports file existence for
/// de-duplication.
pub fn proper_screenshot_path(
    path: &str,
    format: &str,
    pattern: &str,
    when: DateTimeParts,
    exists: &dyn Fn(&str) -> bool,
    is_dir: bool,
) -> String {
    let format = format.trim().trim_start_matches('.');
    let path_norm = normalize_seps(path);
    let (base_path, original_suffix) = if is_dir {
        let generated = expand_filename_pattern(pattern, when);
        (
            format!("{}/{generated}", path_norm.trim_end_matches('/')),
            String::new(),
        )
    } else {
        let (parent, file_name) = split_parent(&path_norm);
        let (stem, suffix) = match file_name.rfind('.') {
            Some(dot) if dot > 0 => (&file_name[..dot], file_name[dot + 1..].to_string()),
            _ => (file_name, String::new()),
        };
        (format!("{parent}{stem}"), suffix)
    };
    let full = if !format.is_empty() {
        format!("{base_path}.{format}")
    } else if !original_suffix.is_empty() {
        format!("{base_path}.{original_suffix}")
    } else {
        format!("{base_path}.png")
    };
    auto_numerate_duplicate(&full, exists)
}
