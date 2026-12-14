//! Config/cache file locations and the last-region cache, mirroring
//! `ConfigHandler::configFilePath` / `getCachePath` / `getLastRegion`
//! (`src/config/cacheutils.cpp`) with `std` only.
//!
//! Paths:
//! - config: Windows portable mode (exe dir `flameshot.ini`, the
//!   original Windows build default), Linux `$XDG_CONFIG_HOME/flameshot/`
//!   or `~/.config/flameshot/`, macOS `~/Library/Application Support/flameshot/`;
//! - cache: Linux `$XDG_CACHE_HOME/flameshot` or `~/.cache/flameshot`,
//!   Windows `%LOCALAPPDATA%\flameshot\Cache` (Qt's CacheLocation is
//!   `<localappdata>/flameshot/cache`; case-insensitive there),
//!   macOS `~/Library/Caches/flameshot`.
//!
//! The last-region file stores four big-endian i32s (x, y, width, height),
//! matching Qt's `QDataStream` encoding of `QRect` as written by the
//! original; reading tolerates short/corrupt files by returning `None`.

use flameshot_core::{Config, Region};
use std::path::PathBuf;

fn home_dir() -> PathBuf {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .unwrap_or_default()
}

/// Directory holding `flameshot.ini`.
pub fn config_dir() -> PathBuf {
    if cfg!(windows) {
        // Portable config is the original Windows build default
        // (USE_PORTABLE_CONFIG): the ini lives next to the executable.
        if let Ok(exe) = std::env::current_exe() {
            if let Some(dir) = exe.parent() {
                return dir.to_path_buf();
            }
        }
        return home_dir();
    }
    if cfg!(target_os = "macos") {
        return home_dir()
            .join("Library")
            .join("Application Support")
            .join("flameshot");
    }
    if let Ok(x) = std::env::var("XDG_CONFIG_HOME") {
        if !x.is_empty() {
            return PathBuf::from(x).join("flameshot");
        }
    }
    home_dir().join(".config").join("flameshot")
}

/// Full path of `flameshot.ini`.
pub fn config_file_path() -> PathBuf {
    config_dir().join("flameshot.ini")
}

/// Cache directory (last region, logs).
pub fn cache_dir() -> PathBuf {
    if cfg!(windows) {
        if let Ok(local) = std::env::var("LOCALAPPDATA") {
            return PathBuf::from(local).join("flameshot").join("cache");
        }
        return home_dir()
            .join("AppData")
            .join("Local")
            .join("flameshot")
            .join("cache");
    }
    if cfg!(target_os = "macos") {
        return home_dir().join("Library").join("Caches").join("flameshot");
    }
    if let Ok(x) = std::env::var("XDG_CACHE_HOME") {
        if !x.is_empty() {
            return PathBuf::from(x).join("flameshot");
        }
    }
    home_dir().join(".cache").join("flameshot")
}

/// Pictures directory used when no save path is configured
/// (original `ExistingDir` fallback order: Pictures, Home, Temp).
pub fn pictures_dir() -> PathBuf {
    if cfg!(target_os = "linux") {
        if let Ok(x) = std::env::var("XDG_PICTURES_DIR") {
            if !x.is_empty() {
                return PathBuf::from(x);
            }
        }
    }
    let pictures = home_dir().join("Pictures");
    if pictures.is_dir() {
        pictures
    } else {
        home_dir()
    }
}

/// Load the configuration file if present, else defaults.
/// A present-but-unreadable file (e.g. invalid UTF-8) is reported via the
/// second element instead of silently pretending the config is valid —
/// `config --check` must fail on it rather than overwrite it later.
pub fn load_config_status() -> (Config, Option<String>) {
    let path = config_file_path();
    match std::fs::read_to_string(&path) {
        Ok(text) => (Config::parse_ini(&text), None),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => (Config::default(), None),
        Err(e) => (
            Config::default(),
            Some(format!("cannot read {}: {e}", path.display())),
        ),
    }
}

/// Persist the configuration atomically-ish: write a sibling temp file,
/// then rename over the destination (remove-then-rename on Windows,
/// where rename will not replace an existing file).
pub fn save_config(config: &Config) -> Result<(), String> {
    let dir = config_dir();
    std::fs::create_dir_all(&dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
    let dest = config_file_path();
    let tmp = dir.join(format!("flameshot.ini.tmp-{}", std::process::id()));
    std::fs::write(&tmp, config.to_ini())
        .map_err(|e| format!("cannot write {}: {e}", tmp.display()))?;
    if dest.exists() {
        let _ = std::fs::remove_file(&dest);
    }
    std::fs::rename(&tmp, &dest).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        format!("cannot replace {}: {e}", dest.display())
    })
}

/// Read the cached last region (`region.txt`, QRect stream encoding).
pub fn load_last_region() -> Option<Region> {
    let bytes = std::fs::read(cache_dir().join("region.txt")).ok()?;
    if bytes.len() < 16 {
        return None;
    }
    let get = |i: usize| {
        i32::from_be_bytes([
            bytes[i * 4],
            bytes[i * 4 + 1],
            bytes[i * 4 + 2],
            bytes[i * 4 + 3],
        ])
    };
    let region = Region {
        x: get(0),
        y: get(1),
        width: get(2),
        height: get(3),
    };
    if region.width > 0 && region.height > 0 {
        Some(region)
    } else {
        None
    }
}

/// Store the last region (best effort, like the original).
pub fn store_last_region(region: Region) {
    let dir = cache_dir();
    if std::fs::create_dir_all(&dir).is_ok() {
        let mut bytes = Vec::with_capacity(16);
        for v in [region.x, region.y, region.width, region.height] {
            bytes.extend_from_slice(&v.to_be_bytes());
        }
        let _ = std::fs::write(dir.join("region.txt"), bytes);
    }
}
