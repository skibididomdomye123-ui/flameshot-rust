//! Annotation rasterisation onto [`ImageBuffer`], covering the drawing
//! families of the original tools:
//! - freehand path (Pencil, `AbstractPathTool`);
//! - two-point shapes (Line, Arrow, Rectangle, Circle, Marker, Pixelate,
//!   Invert, `CircleCount` — `AbstractTwoPointTool`);
//! - text (mini bitmap font, see [`crate::text`]).
//!
//! Strokes are rasterised by distance-to-segment with round caps
//! (radius = thickness/2), which approximates the original `QPainter`
//! output closely for axis-aligned and diagonal strokes but is **not**
//! pixel-identical — anti-aliasing and pen joins differ (documented in
//! `docs/PARITY.md`). Region operations (pixelate/invert) operate on the
//! same clamped rectangles the original selection produces.

use crate::buffer::ImageBuffer;
use crate::text;
use flameshot_core::Rgb;

type Pt = (i32, i32);

fn dist_point_segment(p: Pt, a: Pt, b: Pt) -> f64 {
    let (px, py) = (f64::from(p.0), f64::from(p.1));
    let (ax, ay) = (f64::from(a.0), f64::from(a.1));
    let (bx, by) = (f64::from(b.0), f64::from(b.1));
    let dx = bx - ax;
    let dy = by - ay;
    let len_sq = dx * dx + dy * dy;
    let t = if len_sq == 0.0 {
        0.0
    } else {
        (((px - ax) * dx + (py - ay) * dy) / len_sq).clamp(0.0, 1.0)
    };
    let cx = ax + t * dx;
    let cy = ay + t * dy;
    ((px - cx) * (px - cx) + (py - cy) * (py - cy)).sqrt()
}

impl ImageBuffer {
    fn stamp_segment(&mut self, a: Pt, b: Pt, colour: Rgb, thickness: i32, alpha: u8) {
        let radius = (f64::from(thickness.max(1)) / 2.0).max(0.5);
        let pad = radius.ceil() as i32 + 1;
        // Clamp the scan box to the canvas: a huge configured thickness
        // must stay bounded by the image size, never hang or overflow.
        let x1 = a.0.min(b.0).saturating_sub(pad).max(0);
        let x2 =
            a.0.max(b.0)
                .saturating_add(pad)
                .min(self.width().saturating_sub(1) as i32);
        let y1 = a.1.min(b.1).saturating_sub(pad).max(0);
        let y2 =
            a.1.max(b.1)
                .saturating_add(pad)
                .min(self.height().saturating_sub(1) as i32);
        for y in y1..=y2 {
            for x in x1..=x2 {
                if alpha == 255 {
                    if dist_point_segment((x, y), a, b) <= radius {
                        self.set_pixel(x, y, colour);
                    }
                } else if dist_point_segment((x, y), a, b) <= radius {
                    self.blend_pixel(x, y, colour, alpha);
                }
            }
        }
    }

    /// Freehand polyline through `points` (Pencil).
    pub fn draw_path(&mut self, points: &[Pt], colour: Rgb, thickness: i32) {
        if points.is_empty() {
            return;
        }
        if points.len() == 1 {
            self.stamp_segment(points[0], points[0], colour, thickness, 255);
            return;
        }
        for pair in points.windows(2) {
            self.stamp_segment(pair[0], pair[1], colour, thickness, 255);
        }
    }

    /// Straight thick line segment (Line tool).
    pub fn draw_line(&mut self, a: Pt, b: Pt, colour: Rgb, thickness: i32) {
        self.stamp_segment(a, b, colour, thickness, 255);
    }

    /// Semi-transparent thick line (Marker/highlighter).
    pub fn draw_marker_line(&mut self, a: Pt, b: Pt, colour: Rgb, thickness: i32, alpha: u8) {
        self.stamp_segment(a, b, colour, thickness, alpha);
    }

    /// Arrow from `a` to `b`: shaft plus two head wings at the tip
    /// (original `ArrowTool` geometry).
    pub fn draw_arrow(&mut self, a: Pt, b: Pt, colour: Rgb, thickness: i32) {
        self.draw_line(a, b, colour, thickness);
        let dx = f64::from(b.0 - a.0);
        let dy = f64::from(b.1 - a.1);
        let len = (dx * dx + dy * dy).sqrt();
        if len == 0.0 {
            return;
        }
        let ux = dx / len;
        let uy = dy / len;
        let wing_len = (len * 0.4).clamp(8.0, 18.0);
        let wing_half = wing_len * 0.75;
        let base_x = f64::from(b.0) - ux * wing_len;
        let base_y = f64::from(b.1) - uy * wing_len;
        let w1 = (
            (base_x - uy * wing_half).round() as i32,
            (base_y + ux * wing_half).round() as i32,
        );
        let w2 = (
            (base_x + uy * wing_half).round() as i32,
            (base_y - ux * wing_half).round() as i32,
        );
        self.draw_line(b, w1, colour, thickness);
        self.draw_line(b, w2, colour, thickness);
    }

    /// Rectangle outline from corner `(x, y)` with signed size
    /// (negative sizes come from dragging up/left and are normalised).
    pub fn draw_rectangle(
        &mut self,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        colour: Rgb,
        thickness: i32,
    ) {
        let x1 = x.min(x + width);
        let x2 = x.max(x + width);
        let y1 = y.min(y + height);
        let y2 = y.max(y + height);
        self.stamp_segment((x1, y1), (x2, y1), colour, thickness, 255);
        self.stamp_segment((x2, y1), (x2, y2), colour, thickness, 255);
        self.stamp_segment((x2, y2), (x1, y2), colour, thickness, 255);
        self.stamp_segment((x1, y2), (x1, y1), colour, thickness, 255);
    }

    /// Circle outline centred at `(cx, cy)` with radius `r`
    /// (the editor derives centre/radius from the drag box; square drags
    /// keep aspect ratio in the original when Ctrl is held).
    pub fn draw_circle(&mut self, cx: i32, cy: i32, r: i32, colour: Rgb, thickness: i32) {
        let r = r.abs();
        let radius = (f64::from(thickness.max(1)) / 2.0).max(0.5);
        let pad = r.saturating_add(radius.ceil() as i32).saturating_add(1);
        let y1 = cy.saturating_sub(pad).max(0);
        let y2 = cy
            .saturating_add(pad)
            .min(self.height().saturating_sub(1) as i32);
        let x1 = cx.saturating_sub(pad).max(0);
        let x2 = cx
            .saturating_add(pad)
            .min(self.width().saturating_sub(1) as i32);
        for y in y1..=y2 {
            for x in x1..=x2 {
                let dx = f64::from(x - cx);
                let dy = f64::from(y - cy);
                let d = (dx * dx + dy * dy).sqrt();
                if (d - f64::from(r)).abs() <= radius {
                    self.set_pixel(x, y, colour);
                }
            }
        }
    }

    /// Ellipse outline inscribed in the rectangle `(x, y, width, height)`
    /// (the original Circle tool draws an ellipse in the drag box).
    pub fn draw_ellipse(
        &mut self,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        colour: Rgb,
        thickness: i32,
    ) {
        let x1 = x.min(x.saturating_add(width));
        let x2 = x.max(x.saturating_add(width));
        let y1 = y.min(y.saturating_add(height));
        let y2 = y.max(y.saturating_add(height));
        let rx = f64::from(x2 - x1) / 2.0;
        let ry = f64::from(y2 - y1) / 2.0;
        if rx <= 0.0 || ry <= 0.0 {
            return;
        }
        let cx = (f64::from(x1) + f64::from(x2)) / 2.0;
        let cy = (f64::from(y1) + f64::from(y2)) / 2.0;
        let stroke = (f64::from(thickness.max(1)) / 2.0).max(0.5);
        let band = stroke / ry.min(rx).max(1.0);
        let sx1 = x1.max(0);
        let sx2 = x2.min(self.width().saturating_sub(1) as i32);
        let sy1 = y1.max(0);
        let sy2 = y2.min(self.height().saturating_sub(1) as i32);
        for yy in sy1..=sy2 {
            for xx in sx1..=sx2 {
                let nx = (f64::from(xx) - cx) / rx;
                let ny = (f64::from(yy) - cy) / ry;
                let d = (nx * nx + ny * ny).sqrt();
                if (d - 1.0).abs() <= band {
                    self.set_pixel(xx, yy, colour);
                }
            }
        }
    }

    /// Filled disc (`CircleCount` bubble background).
    pub fn draw_filled_circle(&mut self, cx: i32, cy: i32, r: i32, colour: Rgb) {
        let r = r.abs();
        let y1 = cy.saturating_sub(r).max(0);
        let y2 = cy
            .saturating_add(r)
            .min(self.height().saturating_sub(1) as i32);
        let x1 = cx.saturating_sub(r).max(0);
        let x2 = cx
            .saturating_add(r)
            .min(self.width().saturating_sub(1) as i32);
        for y in y1..=y2 {
            for x in x1..=x2 {
                let dx = i64::from(x - cx);
                let dy = i64::from(y - cy);
                let rr = i64::from(r);
                if dx * dx + dy * dy <= rr * rr {
                    self.set_pixel(x, y, colour);
                }
            }
        }
    }

    /// Numbered-circle annotation: filled disc in `colour` with the
    /// decimal `count` drawn centred in `contrast`.
    pub fn draw_circle_count(
        &mut self,
        cx: i32,
        cy: i32,
        radius: i32,
        count: u32,
        colour: Rgb,
        contrast: Rgb,
    ) {
        self.draw_filled_circle(cx, cy, radius, colour);
        let label = count.to_string();
        let scale = (radius / 6).max(1) as u32;
        let tw = text::text_width(&label, scale);
        let th = text::text_height(scale);
        self.draw_text(cx - tw / 2, cy - th / 2, &label, contrast, scale);
    }

    /// Pixelate (mosaic) the clamped region: each `block`x`block` cell is
    /// replaced by its average colour (original `PixelateTool` effect).
    pub fn pixelate(&mut self, x: i32, y: i32, width: i32, height: i32, block: i32) {
        let block = block.max(1);
        let (x1, y1, x2, y2) = self.clamp_rect(x, y, width, height);
        let mut by = y1;
        while by < y2 {
            let ey = by.saturating_add(block).min(y2);
            let mut bx = x1;
            while bx < x2 {
                let ex = bx.saturating_add(block).min(x2);
                let (mut sr, mut sg, mut sb, mut n) = (0u64, 0u64, 0u64, 0u64);
                for yy in by..ey {
                    for xx in bx..ex {
                        let p = self.pixel(xx, yy);
                        sr += u64::from(p.r);
                        sg += u64::from(p.g);
                        sb += u64::from(p.b);
                        n += 1;
                    }
                }
                // n >= 1: every block intersects the clamped region.
                debug_assert!(n > 0);
                let avg = Rgb::new((sr / n) as u8, (sg / n) as u8, (sb / n) as u8);
                for yy in by..ey {
                    for xx in bx..ex {
                        self.set_pixel(xx, yy, avg);
                    }
                }
                bx = ex;
            }
            by = ey;
        }
    }

    /// Invert RGB inside the clamped region; alpha is preserved.
    pub fn invert_region(&mut self, x: i32, y: i32, width: i32, height: i32) {
        let (x1, y1, x2, y2) = self.clamp_rect(x, y, width, height);
        for yy in y1..y2 {
            for xx in x1..x2 {
                let p = self.pixel(xx, yy);
                self.set_pixel(xx, yy, Rgb::new(255 - p.r, 255 - p.g, 255 - p.b));
            }
        }
    }

    /// Draw ASCII text with the built-in 3x5 font at integer `scale`.
    pub fn draw_text(&mut self, x: i32, y: i32, text: &str, colour: Rgb, scale: u32) {
        let scale = scale.max(1);
        let s = scale as i32;
        let mut cursor_x = x;
        for ch in text.chars() {
            let rows = text::glyph(ch);
            for (row, bits) in rows.iter().enumerate() {
                for col in 0..3 {
                    if bits & (1 << (2 - col)) != 0 {
                        for dy in 0..s {
                            for dx in 0..s {
                                self.set_pixel(
                                    cursor_x + col * s + dx,
                                    y + row as i32 * s + dy,
                                    colour,
                                );
                            }
                        }
                    }
                }
            }
            cursor_x += 4 * s;
        }
    }

    fn clamp_rect(&self, x: i32, y: i32, width: i32, height: i32) -> (i32, i32, i32, i32) {
        let x1 = x.min(x + width).clamp(0, self.width() as i32);
        let x2 = x.max(x + width).clamp(0, self.width() as i32);
        let y1 = y.min(y + height).clamp(0, self.height() as i32);
        let y2 = y.max(y + height).clamp(0, self.height() as i32);
        (x1, y1, x2, y2)
    }
}
