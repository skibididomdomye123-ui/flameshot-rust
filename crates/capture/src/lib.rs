//! Screenshot capture engine: a [`ScreenCapture`] trait abstracting the
//! original `ScreenGrabber` (`src/utils/screengrabber.cpp`), a
//! deterministic mock backend, multi-monitor crop geometry, and the real
//! `xcap`-backed engine.
//!
//! The original captures a full desktop pixmap first (via the freedesktop
//! portal on Linux, composited `QScreen` grabs elsewhere) and then crops
//! per-monitor. The real backend here captures per-monitor images and
//! composites them for `capture_full`; [`crop_to_monitor`] implements the
//! original logical→physical scaling for pixmaps captured whole.

#![forbid(unsafe_code)]

pub mod backend;
pub mod crop;
pub mod mock;

pub use backend::XcapCapture;
pub use crop::{bounds, composite_monitors, crop_to_monitor, select_monitor_at};
pub use mock::MockCapture;

use flameshot_core::Region;
use flameshot_pixels::ImageBuffer;

/// Static description of one monitor (logical geometry + scale).
#[derive(Debug, Clone, PartialEq)]
pub struct MonitorInfo {
    /// Display name.
    pub name: String,
    /// Logical geometry (device-independent pixels).
    pub geometry: Region,
    /// Device pixel ratio / scale factor.
    pub scale_factor: f64,
}

/// Capture failures.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CaptureError {
    /// No monitors reported by the platform.
    NoMonitors,
    /// Requested monitor index does not exist.
    MonitorOutOfRange(usize),
    /// This build/platform has no capture backend.
    UnsupportedPlatform,
    /// Backend-specific failure (message from the OS backend).
    Backend(String),
}

impl std::fmt::Display for CaptureError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoMonitors => write!(f, "no monitors found"),
            Self::MonitorOutOfRange(i) => write!(f, "monitor {i} out of range"),
            Self::UnsupportedPlatform => write!(f, "capture not supported on this platform"),
            Self::Backend(m) => write!(f, "capture backend error: {m}"),
        }
    }
}

impl std::error::Error for CaptureError {}

/// Screenshot capture abstraction (original `ScreenGrabber` surface).
pub trait ScreenCapture: Send + Sync {
    /// All monitors with logical geometry and scale.
    fn monitors(&self) -> Result<Vec<MonitorInfo>, CaptureError>;
    /// Whole desktop, all monitors composited into one image.
    fn capture_full(&self) -> Result<ImageBuffer, CaptureError>;
    /// One monitor by index.
    fn capture_monitor(&self, index: usize) -> Result<ImageBuffer, CaptureError>;
    /// The "current" monitor (original: monitor under the cursor;
    /// backends without a cursor query use the primary monitor).
    /// Returns the image and the monitor index.
    fn capture_current(&self) -> Result<(ImageBuffer, usize), CaptureError> {
        let img = self.capture_monitor(0)?;
        Ok((img, 0))
    }
}

/// Backend that always fails with [`CaptureError::UnsupportedPlatform`]
/// (used where no capture engine is compiled in, and in tests).
#[derive(Debug, Default)]
pub struct UnsupportedCapture;

impl ScreenCapture for UnsupportedCapture {
    fn monitors(&self) -> Result<Vec<MonitorInfo>, CaptureError> {
        Err(CaptureError::UnsupportedPlatform)
    }

    fn capture_full(&self) -> Result<ImageBuffer, CaptureError> {
        Err(CaptureError::UnsupportedPlatform)
    }

    fn capture_monitor(&self, _index: usize) -> Result<ImageBuffer, CaptureError> {
        Err(CaptureError::UnsupportedPlatform)
    }
}

/// The unsupported backend (constructor used by the binary to select a
/// fallback and by tests).
#[must_use]
pub fn unsupported_capture() -> Box<dyn ScreenCapture> {
    Box::new(UnsupportedCapture)
}

/// The system capture engine for this platform (`xcap`-backed).
#[must_use]
pub fn system_capture() -> Box<dyn ScreenCapture> {
    Box::new(XcapCapture)
}
