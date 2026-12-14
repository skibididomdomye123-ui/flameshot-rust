//! One drawn annotation object, mirroring the original capture-tool
//! objects (`CaptureToolObjects`): each object knows its tool type, its
//! geometry, colour and thickness, renders itself onto the screenshot
//! pixmap via `flameshot-pixels`, and reports a bounding region for
//! selection/editing.

use flameshot_core::{Region, Rgb, ToolType};
use flameshot_pixels::ImageBuffer;

/// Marker translucency (original marker tool draws semi-transparent).
pub const MARKER_ALPHA: u8 = 128;

/// A single annotation drawn over the capture.
#[derive(Debug, Clone, PartialEq)]
pub enum Annotation {
    /// Freehand path (Pencil).
    Pencil {
        points: Vec<(i32, i32)>,
        colour: Rgb,
        thickness: i32,
    },
    /// Straight line (Drawer).
    Line {
        a: (i32, i32),
        b: (i32, i32),
        colour: Rgb,
        thickness: i32,
    },
    /// Arrow (Arrow).
    Arrow {
        a: (i32, i32),
        b: (i32, i32),
        colour: Rgb,
        thickness: i32,
    },
    /// Rectangle outline with signed drag size (Rectangle).
    Rectangle {
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        colour: Rgb,
        thickness: i32,
    },
    /// Ellipse outline inscribed in the drag rectangle (Circle tool
    /// draws an ellipse in the original, `QPainter::drawEllipse`).
    Ellipse {
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        colour: Rgb,
        thickness: i32,
    },
    /// Translucent highlight stroke (Marker).
    Marker {
        a: (i32, i32),
        b: (i32, i32),
        colour: Rgb,
        thickness: i32,
    },
    /// Mosaic region (Pixelate).
    Pixelate {
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        block: i32,
    },
    /// Colour-inverted region (Invert).
    Invert {
        x: i32,
        y: i32,
        width: i32,
        height: i32,
    },
    /// Numbered bubble (`CircleCount`).
    CircleCount {
        x: i32,
        y: i32,
        radius: i32,
        count: u32,
        colour: Rgb,
        contrast: Rgb,
    },
    /// Text label (Text).
    Text {
        x: i32,
        y: i32,
        text: String,
        colour: Rgb,
        size: i32,
    },
}

impl Annotation {
    /// Tool type that produced this annotation.
    #[must_use]
    pub fn tool_type(&self) -> ToolType {
        match self {
            Self::Pencil { .. } => ToolType::Pencil,
            Self::Line { .. } => ToolType::Drawer,
            Self::Arrow { .. } => ToolType::Arrow,
            Self::Rectangle { .. } => ToolType::Rectangle,
            Self::Ellipse { .. } => ToolType::Circle,
            Self::Marker { .. } => ToolType::Marker,
            Self::Pixelate { .. } => ToolType::Pixelate,
            Self::Invert { .. } => ToolType::Invert,
            Self::CircleCount { .. } => ToolType::CircleCount,
            Self::Text { .. } => ToolType::Text,
        }
    }

    /// Bounding region of the drawn geometry.
    #[must_use]
    pub fn bounding_region(&self) -> Region {
        match self {
            Self::Pencil { points, .. } => {
                let (mut x1, mut y1, mut x2, mut y2) = (i32::MAX, i32::MAX, i32::MIN, i32::MIN);
                for (x, y) in points {
                    x1 = x1.min(*x);
                    y1 = y1.min(*y);
                    x2 = x2.max(*x);
                    y2 = y2.max(*y);
                }
                if points.is_empty() {
                    Region::default()
                } else {
                    Region {
                        x: x1,
                        y: y1,
                        width: (x2 - x1).max(1),
                        height: (y2 - y1).max(1),
                    }
                }
            }
            Self::Line { a, b, .. } | Self::Arrow { a, b, .. } | Self::Marker { a, b, .. } => {
                Region {
                    x: a.0.min(b.0),
                    y: a.1.min(b.1),
                    width: (a.0 - b.0).abs().max(1),
                    height: (a.1 - b.1).abs().max(1),
                }
            }
            Self::Ellipse {
                x,
                y,
                width,
                height,
                ..
            }
            | Self::Rectangle {
                x,
                y,
                width,
                height,
                ..
            }
            | Self::Pixelate {
                x,
                y,
                width,
                height,
                ..
            }
            | Self::Invert {
                x,
                y,
                width,
                height,
            } => Region {
                x: *x,
                y: *y,
                width: *width,
                height: *height,
            }
            .normalized(),
            Self::CircleCount { x, y, radius, .. } => Region {
                x: x - radius,
                y: y - radius,
                width: radius * 2,
                height: radius * 2,
            },
            Self::Text {
                x, y, text, size, ..
            } => {
                let scale = (*size / 6).max(1) as u32;
                Region {
                    x: *x,
                    y: *y,
                    width: flameshot_pixels::text::text_width(text, scale),
                    height: flameshot_pixels::text::text_height(scale),
                }
            }
        }
    }

    /// Shift the whole annotation by `(dx, dy)` pixels.
    pub fn translate(&mut self, dx: i32, dy: i32) {
        match self {
            Self::Pencil { points, .. } => {
                for p in points.iter_mut() {
                    p.0 += dx;
                    p.1 += dy;
                }
            }
            Self::Line { a, b, .. } | Self::Arrow { a, b, .. } | Self::Marker { a, b, .. } => {
                a.0 += dx;
                a.1 += dy;
                b.0 += dx;
                b.1 += dy;
            }
            Self::Rectangle { x, y, .. }
            | Self::Ellipse { x, y, .. }
            | Self::Pixelate { x, y, .. }
            | Self::Invert { x, y, .. }
            | Self::CircleCount { x, y, .. }
            | Self::Text { x, y, .. } => {
                *x += dx;
                *y += dy;
            }
        }
    }

    /// Rasterise onto `img` in place.
    pub fn render(&self, img: &mut ImageBuffer) {
        match self {
            Self::Pencil {
                points,
                colour,
                thickness,
            } => {
                img.draw_path(points, *colour, *thickness);
            }
            Self::Line {
                a,
                b,
                colour,
                thickness,
            } => img.draw_line(*a, *b, *colour, *thickness),
            Self::Arrow {
                a,
                b,
                colour,
                thickness,
            } => img.draw_arrow(*a, *b, *colour, *thickness),
            Self::Rectangle {
                x,
                y,
                width,
                height,
                colour,
                thickness,
            } => {
                img.draw_rectangle(*x, *y, *width, *height, *colour, *thickness);
            }
            Self::Ellipse {
                x,
                y,
                width,
                height,
                colour,
                thickness,
            } => {
                img.draw_ellipse(*x, *y, *width, *height, *colour, *thickness);
            }
            Self::Marker {
                a,
                b,
                colour,
                thickness,
            } => {
                img.draw_marker_line(*a, *b, *colour, *thickness, MARKER_ALPHA);
            }
            Self::Pixelate {
                x,
                y,
                width,
                height,
                block,
            } => {
                img.pixelate(*x, *y, *width, *height, *block);
            }
            Self::Invert {
                x,
                y,
                width,
                height,
            } => img.invert_region(*x, *y, *width, *height),
            Self::CircleCount {
                x,
                y,
                radius,
                count,
                colour,
                contrast,
            } => {
                img.draw_circle_count(*x, *y, *radius, *count, *colour, *contrast);
            }
            Self::Text {
                x,
                y,
                text,
                colour,
                size,
            } => {
                let scale = (*size / 6).max(1) as u32;
                img.draw_text(*x, *y, text, *colour, scale);
            }
        }
    }
}
