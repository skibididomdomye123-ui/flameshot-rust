//! Deterministic in-memory capture backend for tests and headless runs.
//! Each monitor renders a gradient pattern encoding its index in the blue
//! channel, so tests can tell monitors apart without a display.

use crate::crop::composite_monitors;
use crate::{CaptureError, MonitorInfo, ScreenCapture};
use flameshot_core::Rgb;
use flameshot_pixels::ImageBuffer;

/// Mock backend over a fixed monitor list.
#[derive(Debug, Clone)]
pub struct MockCapture {
    monitors: Vec<MonitorInfo>,
}

impl MockCapture {
    /// Backend reporting exactly `monitors`.
    #[must_use]
    pub fn new(monitors: Vec<MonitorInfo>) -> Self {
        Self { monitors }
    }

    fn render(&self, index: usize) -> ImageBuffer {
        let m = &self.monitors[index];
        let g = m.geometry.normalized();
        let w = (g.width.max(1)) as u32;
        let h = (g.height.max(1)) as u32;
        let mut img = ImageBuffer::filled(w, h, Rgb::new(0, 0, 0));
        for y in 0..h {
            for x in 0..w {
                img.set_pixel(
                    x as i32,
                    y as i32,
                    Rgb::new(
                        ((x * 255) / w.max(1)) as u8,
                        ((y * 255) / h.max(1)) as u8,
                        ((index as u32 * 80) % 256) as u8,
                    ),
                );
            }
        }
        img
    }
}

impl ScreenCapture for MockCapture {
    fn monitors(&self) -> Result<Vec<MonitorInfo>, CaptureError> {
        Ok(self.monitors.clone())
    }

    fn capture_full(&self) -> Result<ImageBuffer, CaptureError> {
        if self.monitors.is_empty() {
            return Err(CaptureError::NoMonitors);
        }
        let images: Vec<ImageBuffer> = (0..self.monitors.len()).map(|i| self.render(i)).collect();
        Ok(composite_monitors(&images, &self.monitors))
    }

    fn capture_monitor(&self, index: usize) -> Result<ImageBuffer, CaptureError> {
        if index >= self.monitors.len() {
            return Err(CaptureError::MonitorOutOfRange(index));
        }
        Ok(self.render(index))
    }
}
