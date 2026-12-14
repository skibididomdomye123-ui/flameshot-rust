//! Desktop notifications, mirroring `SystemNotification`
//! (`src/utils/systemnotification.cpp`):
//! - Linux: `org.freedesktop.Notifications` via D-Bus in the original;
//!   here `notify-send` argv is built by [`notify_send_args`] and spawned
//!   best-effort (the pure builder is what tests pin down);
//! - macOS: `osascript` display notification, as in the original tests;
//! - Windows: the original routed through tray balloon tips; the
//!   `tray-icon` crate exposes no balloon API, so messages are recorded
//!   by [`LogNotifier`] and surfaced via the tray tooltip instead
//!   (documented partial behaviour in `docs/PARITY.md`).
//!
//! Every notifier also records deliveries in memory, which is how the
//! behaviour is verified headlessly.

use crate::{Notifier, PlatformError};
use std::sync::Mutex;

/// In-memory notifier: records `(title, body)` deliveries.
#[derive(Debug, Default)]
pub struct LogNotifier {
    delivered: Mutex<Vec<(String, String)>>,
}

impl LogNotifier {
    /// All recorded deliveries as `(title, body)` pairs.
    pub fn deliveries(&self) -> Vec<(String, String)> {
        self.delivered.lock().map(|v| v.clone()).unwrap_or_default()
    }
}

impl Notifier for LogNotifier {
    fn notify(&self, title: &str, body: &str) -> Result<(), PlatformError> {
        self.delivered
            .lock()
            .map_err(|_| PlatformError::Io("notifier lock poisoned".into()))?
            .push((title.to_string(), body.to_string()));
        Ok(())
    }
}

/// `notify-send` argv for a notification (first element is the program).
#[must_use]
pub fn notify_send_args(title: &str, body: &str) -> Vec<String> {
    vec![
        "notify-send".to_string(),
        title.to_string(),
        body.to_string(),
    ]
}

/// `osascript` argv for a macOS display notification.
#[must_use]
pub fn macos_notification_args(title: &str, body: &str) -> Vec<String> {
    let escape = |s: &str| s.replace('\\', "\\\\").replace('"', "\\\"");
    let script = format!(
        "display notification \"{}\" with title \"{}\"",
        escape(body),
        escape(title)
    );
    vec!["osascript".to_string(), "-e".to_string(), script]
}

/// System notifier: records every message and additionally spawns the
/// platform command on Linux/macOS (best effort; spawn failures are
/// ignored because the recorded delivery is the contract).
#[derive(Debug, Default)]
pub struct CommandNotifier {
    log: LogNotifier,
}

impl CommandNotifier {
    /// Recorded deliveries (see [`LogNotifier::deliveries`]).
    pub fn deliveries(&self) -> Vec<(String, String)> {
        self.log.deliveries()
    }
}

impl Notifier for CommandNotifier {
    fn notify(&self, title: &str, body: &str) -> Result<(), PlatformError> {
        self.log.notify(title, body)?;
        #[cfg(target_os = "linux")]
        {
            let args = notify_send_args(title, body);
            let _ = std::process::Command::new(&args[0])
                .args(&args[1..])
                .status();
        }
        #[cfg(target_os = "macos")]
        {
            let args = macos_notification_args(title, body);
            let _ = std::process::Command::new(&args[0])
                .args(&args[1..])
                .status();
        }
        Ok(())
    }
}
