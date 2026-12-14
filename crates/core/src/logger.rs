//! Message routing mirroring `AbstractLogger`
//! (`src/utils/abstractlogger.{h,cpp}`): a message has a channel
//! (info/warning/error) and a target bitmask (notification, stderr, log
//! file, in-memory string, stdout). The binary layer performs the actual
//! delivery; [`route`] computes the delivery list purely so it is testable.

/// Severity channel of a log message.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Channel {
    /// Informational message.
    Info,
    /// Warning.
    Warning,
    /// Error.
    Error,
}

/// Delivery target bitmask (original `AbstractLogger::Target` values).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LogTarget(pub u8);

impl LogTarget {
    /// Desktop notification.
    pub const NOTIFICATION: Self = Self(0x01);
    /// Standard error.
    pub const STDERR: Self = Self(0x02);
    /// Log file.
    pub const LOG_FILE: Self = Self(0x08);
    /// In-memory string sink.
    pub const STRING: Self = Self(0x10);
    /// Standard output.
    pub const STDOUT: Self = Self(0x20);
    /// Notification | `LogFile` | Stderr (original `Default`).
    pub const DEFAULT: Self = Self(0x01 | 0x08 | 0x02);

    /// True when the `other` bit is set.
    #[must_use]
    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }
}

impl std::ops::BitOr for LogTarget {
    type Output = Self;

    fn bitor(self, rhs: Self) -> Self {
        Self(self.0 | rhs.0)
    }
}

/// One concrete delivery of a routed message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Delivery {
    /// Show a desktop/tray notification (optional save path for drag-out).
    Notification {
        /// Message text.
        text: String,
        /// File path attached to the notification, if any.
        path: Option<String>,
    },
    /// Write to stderr.
    Stderr(String),
    /// Append to the log file.
    LogFile(String),
    /// Append to the in-memory string sink.
    String(String),
    /// Write to stdout.
    Stdout(String),
}

impl Delivery {
    /// Machine name of the delivery kind (for tests and diagnostics).
    #[must_use]
    pub fn kind(&self) -> &'static str {
        match self {
            Self::Notification { .. } => "notification",
            Self::Stderr(_) => "stderr",
            Self::LogFile(_) => "logfile",
            Self::String(_) => "string",
            Self::Stdout(_) => "stdout",
        }
    }

    /// The delivered text.
    #[must_use]
    pub fn text(&self) -> &str {
        match self {
            Self::Notification { text, .. } => text,
            Self::Stderr(s) | Self::LogFile(s) | Self::String(s) | Self::Stdout(s) => s,
        }
    }
}

/// Compute the deliveries for one message, mirroring
/// `AbstractLogger`'s stream fan-out and `flameshot: <level>:` header
/// prefix used on stderr/logfile.
#[must_use]
pub fn route(
    targets: LogTarget,
    channel: Channel,
    message: &str,
    notification_path: Option<String>,
) -> Vec<Delivery> {
    let level = match channel {
        Channel::Info => "info",
        Channel::Warning => "warning",
        Channel::Error => "error",
    };
    let headed = format!("flameshot: {level}: {message}");
    let mut out = Vec::new();
    if targets.contains(LogTarget::NOTIFICATION) {
        out.push(Delivery::Notification {
            text: message.to_string(),
            path: notification_path,
        });
    }
    if targets.contains(LogTarget::STDERR) {
        out.push(Delivery::Stderr(headed.clone()));
    }
    if targets.contains(LogTarget::LOG_FILE) {
        out.push(Delivery::LogFile(headed));
    }
    if targets.contains(LogTarget::STRING) {
        out.push(Delivery::String(message.to_string()));
    }
    if targets.contains(LogTarget::STDOUT) {
        out.push(Delivery::Stdout(message.to_string()));
    }
    out
}
