//! Real capture backend built on the `xcap` crate (Windows Graphics
//! Capture / DXGI, macOS ScreenCaptureKit/CoreGraphics, Linux X11 and
//! Wayland portal internals). All platform unsafe code lives inside
//! `xcap`; this module is safe glue converting its results into
//! [`MonitorInfo`] / [`ImageBuffer`].
//!
//! Differences vs. the original Qt paths are documented in
//! `docs/PARITY.md` (e.g. Wayland goes through xcap's screencast flow
//! rather than the freedesktop Screenshot portal the original uses;
//! "monitor under cursor" falls back to the primary monitor because
//! xcap exposes no cursor-position query).

use crate::crop::composite_monitors;
use crate::{CaptureError, MonitorInfo, ScreenCapture};
use flameshot_core::Region;
use flameshot_pixels::ImageBuffer;

/// `xcap`-backed capture engine.
#[derive(Debug, Default)]
pub struct XcapCapture;

fn backend_err<E: std::fmt::Display>(e: E) -> CaptureError {
    CaptureError::Backend(e.to_string())
}

impl XcapCapture {
    fn monitors_raw() -> Result<Vec<xcap::Monitor>, CaptureError> {
        xcap::Monitor::all().map_err(backend_err)
    }

    fn to_info(m: &xcap::Monitor) -> Result<MonitorInfo, CaptureError> {
        Ok(MonitorInfo {
            name: m.name().unwrap_or_else(|_| "unknown".to_string()),
            geometry: Region {
                x: m.x().map_err(backend_err)?,
                y: m.y().map_err(backend_err)?,
                width: m.width().map_err(backend_err)? as i32,
                height: m.height().map_err(backend_err)? as i32,
            },
            scale_factor: f64::from(m.scale_factor().unwrap_or(1.0)),
        })
    }
}

impl ScreenCapture for XcapCapture {
    fn monitors(&self) -> Result<Vec<MonitorInfo>, CaptureError> {
        Self::monitors_raw()?.iter().map(Self::to_info).collect()
    }

    fn capture_full(&self) -> Result<ImageBuffer, CaptureError> {
        let raw = Self::monitors_raw()?;
        if raw.is_empty() {
            return Err(CaptureError::NoMonitors);
        }
        let mut infos = Vec::with_capacity(raw.len());
        let mut images = Vec::with_capacity(raw.len());
        for m in &raw {
            infos.push(Self::to_info(m)?);
            let img = m.capture_image().map_err(backend_err)?;
            images.push(ImageBuffer::from_rgba_image(img));
        }
        Ok(composite_monitors(&images, &infos))
    }

    fn capture_monitor(&self, index: usize) -> Result<ImageBuffer, CaptureError> {
        let raw = Self::monitors_raw()?;
        let Some(m) = raw.get(index) else {
            return Err(CaptureError::MonitorOutOfRange(index));
        };
        let img = m.capture_image().map_err(backend_err)?;
        Ok(ImageBuffer::from_rgba_image(img))
    }

    fn capture_current(&self) -> Result<(ImageBuffer, usize), CaptureError> {
        let raw = Self::monitors_raw()?;
        if raw.is_empty() {
            return Err(CaptureError::NoMonitors);
        }
        // xcap offers Monitor::from_point but no cursor query; the
        // primary monitor is the documented fallback for "current".
        let index = raw
            .iter()
            .position(|m| m.is_primary().unwrap_or(false))
            .unwrap_or(0);
        let img = raw[index].capture_image().map_err(backend_err)?;
        Ok((ImageBuffer::from_rgba_image(img), index))
    }
}
