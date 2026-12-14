//! OS integration layer: clipboard, system tray, autostart and desktop
//! notifications behind traits, mirroring the original's platform glue
//! (`SystemNotification`, `TrayIcon`, `ConfigHandler::setStartupLaunch`,
//! clipboard hosting in `FlameshotDaemon`).
//!
//! Each service has a real implementation and, where the behaviour is
//! inherently in-process (clipboard hosting semantics, notification
//! recording), a memory implementation that the tests exercise.

#![forbid(unsafe_code)]

pub mod apps;
pub mod autostart;
pub mod clipboard;
pub mod hotkeys;
pub mod notify;
pub mod single_instance;
pub mod tray;
pub mod updates;
pub mod upload;

pub use apps::{
    list_desktop_apps, parse_desktop_entry, parse_desktop_entry_with_locale, split_command_line,
    DesktopApp,
};
pub use autostart::{
    autostart_desktop_entry, autostart_file_path, macos_login_item_args, PlatformAutostart,
    RUN_VALUE_NAME,
};
pub use clipboard::{ArboardClipboard, MemoryClipboard};
pub use hotkeys::{
    parse_accelerator, start_hotkeys, AcceleratorSpec, HotkeyCommand, HotkeyListener,
};
pub use notify::{macos_notification_args, notify_send_args, CommandNotifier, LogNotifier};
pub use single_instance::{acquire_instance, acquire_instance_in, InstanceGuard};
pub use tray::create_tray;
pub use updates::{check_latest_release, is_newer_version, parse_latest_release, ReleaseInfo};
pub use upload::{parse_imgur_response, save_upload_to_history, upload_png, ImgurUpload};

use flameshot_pixels::ImageBuffer;

/// Platform integration failures.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlatformError {
    /// Clipboard unavailable or failed.
    Clipboard(String),
    /// Tray creation/manipulation failed.
    Tray(String),
    /// I/O failure (autostart file, registry, helper process).
    Io(String),
    /// Not supported on this platform/build.
    Unsupported,
}

impl std::fmt::Display for PlatformError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Clipboard(m) => write!(f, "clipboard error: {m}"),
            Self::Tray(m) => write!(f, "tray error: {m}"),
            Self::Io(m) => write!(f, "io error: {m}"),
            Self::Unsupported => write!(f, "unsupported on this platform"),
        }
    }
}

impl std::error::Error for PlatformError {}

/// Clipboard service (original: `QClipboard` + daemon hosting).
pub trait ClipboardService: Send {
    /// Replace clipboard text.
    fn set_text(&mut self, text: &str) -> Result<(), PlatformError>;
    /// Read clipboard text, if any.
    fn get_text(&self) -> Result<Option<String>, PlatformError>;
    /// Replace clipboard image.
    fn set_image(&mut self, image: &ImageBuffer) -> Result<(), PlatformError>;
    /// Read clipboard image, if any.
    fn get_image(&self) -> Result<Option<ImageBuffer>, PlatformError>;
}

/// Commands the tray can emit (original tray menu actions).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayCommand {
    /// Take a screenshot (left click / menu entry).
    Capture,
    /// Capture on a specific monitor (index).
    CaptureOnScreen(usize),
    /// Open the launcher.
    Launcher,
    /// Open configuration.
    Configure,
    /// Open the info window.
    Info,
    /// Check for updates.
    CheckUpdates,
    /// Quit the daemon.
    Quit,
}

/// System tray service (original `TrayIcon`).
/// Note: no `Send` bound — the Windows tray backend is thread-affine
/// (must live on the GUI thread), exactly like the original daemon.
pub trait TrayService {
    /// Drain pending tray/menu events.
    fn poll_events(&self) -> Vec<TrayCommand>;
    /// Show a message (balloon tip where available; tooltip elsewhere).
    fn show_message(&self, title: &str, text: &str) -> Result<(), PlatformError>;
    /// Show or hide the tray icon.
    fn set_visible(&self, visible: bool) -> Result<(), PlatformError>;
}

/// Launch-at-startup service.
pub trait Autostart: Send + Sync {
    /// Enable or disable launch at startup.
    fn set_enabled(&self, enabled: bool) -> Result<(), PlatformError>;
    /// Whether launch at startup is currently enabled.
    fn is_enabled(&self) -> Result<bool, PlatformError>;
}

/// Desktop notification service.
pub trait Notifier: Send + Sync {
    /// Deliver a notification.
    fn notify(&self, title: &str, body: &str) -> Result<(), PlatformError>;
}

/// Create the platform tray (real on Windows/macOS, unsupported elsewhere).
pub fn system_tray() -> Result<Box<dyn TrayService>, PlatformError> {
    create_tray()
}
