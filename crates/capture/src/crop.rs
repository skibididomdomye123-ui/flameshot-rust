//! Multi-monitor crop geometry, mirroring `ScreenGrabber::cropToMonitor`
//! and `desktopGeometry` in the original (`src/utils/screengrabber.cpp`):
//! a full-desktop pixmap is cropped to one monitor by scaling logical
//! coordinates by (pixmap size / logical desktop size), then rescaled to
//! the monitor's physical pixel size when that scale differs from the
//! monitor's device pixel ratio.

use crate::MonitorInfo;
use flameshot_pixels::ImageBuffer;

/// Index of the monitor containing the logical point `(x, y)`, if any.
#[must_use]
pub fn select_monitor_at(monitors: &[MonitorInfo], x: i32, y: i32) -> Option<usize> {
    monitors.iter().position(|m| m.geometry.contains(x, y))
}

/// Crop `full` (a full-desktop capture) to monitor `index`.
/// Returns `None` for an out-of-range index or an empty crop.
#[must_use]
pub fn crop_to_monitor(
    full: &ImageBuffer,
    monitors: &[MonitorInfo],
    index: usize,
) -> Option<ImageBuffer> {
    let target = monitors.get(index)?;
    let (min_x, min_y, total_w, total_h) = bounds(monitors);
    if total_w <= 0 || total_h <= 0 {
        return None;
    }
    let scale_x = f64::from(full.width()) / f64::from(total_w);
    let scale_y = f64::from(full.height()) / f64::from(total_h);
    let g = target.geometry.normalized();
    let crop_x = (f64::from(g.x - min_x) * scale_x).round() as i32;
    let crop_y = (f64::from(g.y - min_y) * scale_y).round() as i32;
    let crop_w = (f64::from(g.width) * scale_x).round() as i32;
    let crop_h = (f64::from(g.height) * scale_y).round() as i32;
    let mut cropped = full.crop(crop_x, crop_y, crop_w, crop_h)?;
    // Rescale to the monitor's native physical size when the pixmap
    // scale does not match its DPR (original: tolerance 0.01).
    let target_w = (f64::from(g.width) * target.scale_factor).round() as u32;
    let target_h = (f64::from(g.height) * target.scale_factor).round() as u32;
    let scale_differs = (scale_x - target.scale_factor).abs() > 0.01
        || (scale_y - target.scale_factor).abs() > 0.01;
    if target_w > 0 && target_h > 0 && scale_differs {
        cropped = cropped.resized(target_w, target_h);
    }
    Some(cropped)
}

/// Logical desktop bounds `(min_x, min_y, total_width, total_height)`.
#[must_use]
pub fn bounds(monitors: &[MonitorInfo]) -> (i32, i32, i32, i32) {
    let mut min_x = i32::MAX;
    let mut min_y = i32::MAX;
    let mut max_x = i32::MIN;
    let mut max_y = i32::MIN;
    for m in monitors {
        let g = m.geometry.normalized();
        min_x = min_x.min(g.x);
        min_y = min_y.min(g.y);
        max_x = max_x.max(g.right());
        max_y = max_y.max(g.bottom());
    }
    if monitors.is_empty() {
        return (0, 0, 0, 0);
    }
    (min_x, min_y, max_x - min_x, max_y - min_y)
}

/// Composite per-monitor captures into one full-desktop image.
/// Mirrors the original's per-screen compositing (`windowsScreenshot`):
/// monitors are laid out in rows (grouped by logical top edge, ordered
/// left-to-right within a row); each monitor's physical offset is the
/// sum of the *physical pixel sizes* of the monitors before it — never
/// logical offsets multiplied by the wrong monitor's scale factor.
#[must_use]
pub fn composite_monitors(images: &[ImageBuffer], monitors: &[MonitorInfo]) -> ImageBuffer {
    use std::collections::BTreeMap;
    // Row key: logical top (y). Rows ordered top-to-bottom; within a row
    // monitors ordered left-to-right by logical x.
    let mut rows: BTreeMap<i32, Vec<usize>> = BTreeMap::new();
    for (idx, m) in monitors.iter().enumerate() {
        if idx < images.len() {
            rows.entry(m.geometry.normalized().y).or_default().push(idx);
        }
    }
    for row in rows.values_mut() {
        row.sort_by_key(|&idx| monitors[idx].geometry.normalized().x);
    }
    let canvas_w = rows
        .values()
        .map(|row| row.iter().map(|&i| images[i].width()).sum::<u32>())
        .max()
        .unwrap_or(0);
    let canvas_h = rows
        .values()
        .map(|row| row.iter().map(|&i| images[i].height()).max().unwrap_or(0))
        .sum::<u32>();
    let mut canvas = ImageBuffer::filled(
        canvas_w.max(1),
        canvas_h.max(1),
        flameshot_core::Rgb::new(0, 0, 0),
    );
    let mut row_y: i32 = 0;
    for row in rows.values() {
        let mut x: i32 = 0;
        let row_h = row.iter().map(|&i| images[i].height()).max().unwrap_or(0) as i32;
        for &idx in row {
            canvas.blit(&images[idx], x, row_y);
            x += images[idx].width() as i32;
        }
        row_y += row_h;
    }
    canvas
}
