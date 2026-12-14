//! Screen region value, mirroring the original `Region` value handler
//! (`src/utils/valuehandler.cpp`) and the `WxH+X+Y` geometry string used by
//! `--region` and `--print-geometry`.
//!
//! Accepted forms:
//! - `WxH+X+Y` — width/height must be positive, offsets may be negative
//!   (multi-monitor layouts have negative origins).
//! - `all` — the whole desktop (sentinel [`Region::ALL`]).
//! - `screen<N>` — monitor N (sentinel via [`Region::screen_monitor`]).

use std::fmt;

/// An axis-aligned rectangle in logical screen coordinates.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Region {
    /// Left coordinate.
    pub x: i32,
    /// Top coordinate.
    pub y: i32,
    /// Width in pixels (negative only before [`Region::normalized`]).
    pub width: i32,
    /// Height in pixels (negative only before [`Region::normalized`]).
    pub height: i32,
}

impl Region {
    /// Sentinel for "all monitors" (`--region all`).
    pub const ALL: Self = Self {
        x: 0,
        y: 0,
        width: -1,
        height: -1,
    };

    /// Sentinel encoding for `--region screen<N>` in the width field;
    /// the monitor index is stored in the height field.
    const SCREEN_MARKER: i32 = -2;

    /// Sentinel for "monitor N" (`--region screen<N>`).
    #[must_use]
    pub const fn screen_monitor(index: u32) -> Self {
        Self {
            x: 0,
            y: 0,
            width: Self::SCREEN_MARKER,
            height: index as i32,
        }
    }

    /// True for the `all` sentinel.
    #[must_use]
    pub fn is_all(&self) -> bool {
        *self == Self::ALL
    }

    /// Monitor index if this is a `screen<N>` sentinel.
    #[must_use]
    pub fn screen_index(&self) -> Option<u32> {
        if self.width == Self::SCREEN_MARKER && self.height >= 0 {
            Some(self.height as u32)
        } else {
            None
        }
    }

    /// True when this is a concrete rectangle (not a sentinel).
    #[must_use]
    pub fn is_concrete(&self) -> bool {
        !self.is_all() && self.screen_index().is_none()
    }

    /// Parse `WxH+X+Y`, `all` or `screen<N>`; `None` when malformed.
    /// Width and height must be strictly positive.
    #[must_use]
    pub fn parse(input: &str) -> Option<Self> {
        let s = input.trim();
        if s == "all" {
            return Some(Self::ALL);
        }
        if let Some(rest) = s.strip_prefix("screen") {
            if !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_digit()) {
                // The sentinel stores the index in an i32 field; reject
                // values that would wrap instead of truncating them.
                if let Ok(index) = rest.parse::<i32>() {
                    if index >= 0 {
                        return Some(Self::screen_monitor(index as u32));
                    }
                }
            }
            return None;
        }
        // Body form: WxH<X><Y> where <X>/<Y> are signed decimals and the
        // separators are their signs, e.g. "800x600+10+20" or
        // "100x100-5-7" (negative origin, multi-monitor layout). The
        // original prints geometry as WxH+X+Y; accepting '-' separators
        // is a small, harmless superset.
        let bytes = s.as_bytes();
        let x_at = bytes.iter().position(|b| *b == b'x')?;
        let width: i32 = s[..x_at].parse().ok()?;
        let rest = &s[x_at + 1..];
        let sign1 = rest
            .char_indices()
            .skip_while(|(_, c)| c.is_ascii_digit())
            .find(|(_, c)| *c == '+' || *c == '-')
            .map(|(i, _)| i)?;
        if sign1 == 0 {
            return None;
        }
        let height: i32 = rest[..sign1].parse().ok()?;
        if width <= 0 || height <= 0 {
            return None;
        }
        let offsets = &rest[sign1..];
        let sign2_rel = offsets[1..]
            .char_indices()
            .find(|(_, c)| *c == '+' || *c == '-')
            .map(|(i, _)| i + 1)?;
        let x: i32 = offsets[..sign2_rel].parse().ok()?;
        let y: i32 = offsets[sign2_rel..].parse().ok()?;
        Some(Self {
            x,
            y,
            width,
            height,
        })
    }

    /// Move the origin so width/height are non-negative (drag produced
    /// right-to-left / bottom-to-top selections in the original editor).
    #[must_use]
    pub fn normalized(self) -> Self {
        let (x, width) = if self.width < 0 {
            (
                self.x.saturating_add(self.width),
                self.width.saturating_neg(),
            )
        } else {
            (self.x, self.width)
        };
        let (y, height) = if self.height < 0 {
            (
                self.y.saturating_add(self.height),
                self.height.saturating_neg(),
            )
        } else {
            (self.y, self.height)
        };
        Self {
            x,
            y,
            width,
            height,
        }
    }

    /// Intersection with another concrete region; may be empty
    /// (width/height clamped at 0).
    #[must_use]
    pub fn intersected(self, other: Self) -> Self {
        let a = self.normalized();
        let b = other.normalized();
        let x1 = a.x.max(b.x);
        let y1 = a.y.max(b.y);
        let x2 = a.x.saturating_add(a.width).min(b.x.saturating_add(b.width));
        let y2 =
            a.y.saturating_add(a.height)
                .min(b.y.saturating_add(b.height));
        Self {
            x: x1,
            y: y1,
            width: (x2 - x1).max(0),
            height: (y2 - y1).max(0),
        }
    }

    /// True when width and height are both positive.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.width <= 0 || self.height <= 0
    }

    /// Right edge (exclusive).
    #[must_use]
    pub fn right(&self) -> i32 {
        self.x.saturating_add(self.width)
    }

    /// Bottom edge (exclusive).
    #[must_use]
    pub fn bottom(&self) -> i32 {
        self.y.saturating_add(self.height)
    }

    /// Does this region contain the point?
    #[must_use]
    pub fn contains(&self, px: i32, py: i32) -> bool {
        let r = self.normalized();
        px >= r.x && px < r.right() && py >= r.y && py < r.bottom()
    }
}

impl fmt::Display for Region {
    /// Formats as `WxH+X+Y` — the same string `--print-geometry` emits.
    /// Sentinels format as their CLI spelling (`all`, `screen<N>`).
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.is_all() {
            return write!(f, "all");
        }
        if let Some(index) = self.screen_index() {
            return write!(f, "screen{index}");
        }
        let r = self.normalized();
        write!(f, "{}x{}+{}+{}", r.width, r.height, r.x, r.y)
    }
}
