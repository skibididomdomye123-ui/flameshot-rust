//! Colour values and parsing, mirroring what the original accepts through
//! `QColor`: `#RGB`, `#RRGGBB`, `#RRRGGGBBB`, `#RRRRGGGGBBBB` and named
//! colours (the CLI colour checker in `main.cpp` lists exactly these forms
//! and additionally requires a fully opaque colour).
//!
//! Named-colour support here is a deliberately small subset of the CSS/SVG
//! keyword list (the commonly used names). Unknown names are rejected,
//! which matches the original rejecting invalid names; a few valid-but-rare
//! Qt names are unsupported and documented in `docs/PARITY.md`.

/// An opaque 8-bit RGB colour.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Rgb {
    /// Red channel.
    pub r: u8,
    /// Green channel.
    pub g: u8,
    /// Blue channel.
    pub b: u8,
}

impl Rgb {
    /// Pure red `#ff0000`, the original default draw colour.
    pub const RED: Self = Self { r: 255, g: 0, b: 0 };

    /// Construct from channels.
    #[must_use]
    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }

    /// `#rrggbb` hex representation (lowercase), as `QColor::HexRgb`.
    #[must_use]
    pub fn to_hex(self) -> String {
        format!("#{:02x}{:02x}{:02x}", self.r, self.g, self.b)
    }

    /// Perceived darkness via BT.601 luma; true when the colour reads as
    /// "dark" (original `ColorUtils::colorIsDark` decides icon polarity).
    #[must_use]
    pub fn is_dark(self) -> bool {
        let luma =
            0.299 * f64::from(self.r) + 0.587 * f64::from(self.g) + 0.114 * f64::from(self.b);
        luma < 128.0
    }
}

fn named_color(name: &str) -> Option<Rgb> {
    let (r, g, b) = match name.to_ascii_lowercase().as_str() {
        "black" => (0, 0, 0),
        "white" => (255, 255, 255),
        "red" => (255, 0, 0),
        "green" => (0, 128, 0),
        "lime" => (0, 255, 0),
        "blue" => (0, 0, 255),
        "yellow" => (255, 255, 0),
        "cyan" | "aqua" => (0, 255, 255),
        "magenta" | "fuchsia" => (255, 0, 255),
        "gray" | "grey" => (128, 128, 128),
        "silver" => (192, 192, 192),
        "maroon" => (128, 0, 0),
        "olive" => (128, 128, 0),
        "purple" => (128, 0, 128),
        "teal" => (0, 128, 128),
        "navy" => (0, 0, 128),
        "orange" => (255, 165, 0),
        "pink" => (255, 192, 203),
        "brown" => (165, 42, 42),
        "gold" => (255, 215, 0),
        "violet" => (238, 130, 238),
        "indigo" => (75, 0, 130),
        "coral" => (255, 127, 80),
        "salmon" => (250, 128, 114),
        "khaki" => (240, 230, 140),
        "beige" => (245, 245, 220),
        "ivory" => (255, 255, 240),
        "tan" => (210, 180, 140),
        "skyblue" => (135, 206, 235),
        "steelblue" => (70, 130, 180),
        "seagreen" => (46, 139, 87),
        "darkgreen" => (0, 100, 0),
        "darkred" => (139, 0, 0),
        "darkblue" => (0, 0, 139),
        "lightblue" => (173, 216, 230),
        "lightgreen" => (144, 238, 144),
        "lightgray" | "lightgrey" => (211, 211, 211),
        "darkgray" | "darkgrey" => (169, 169, 169),
        _ => return None,
    };
    Some(Rgb { r, g, b })
}

fn scale_component(digits: &str, bits: u32) -> Option<u16> {
    let v = u16::from_str_radix(digits, 16).ok()?;
    let max = (1u32 << bits) - 1;
    Some(((u32::from(v) * 255) / max) as u16)
}

/// Parse a colour in any form the original CLI checker accepts.
#[must_use]
pub fn parse_color(input: &str) -> Option<Rgb> {
    let s = input.trim();
    // Non-ASCII input can never be a hex colour; rejecting it here also
    // guarantees every byte index used below is a char boundary.
    if !s.is_ascii() {
        return None;
    }
    if let Some(hex) = s.strip_prefix('#') {
        return match hex.len() {
            3 => {
                let r = scale_component(&hex[0..1], 4)?;
                let g = scale_component(&hex[1..2], 4)?;
                let b = scale_component(&hex[2..3], 4)?;
                Some(Rgb {
                    r: r as u8,
                    g: g as u8,
                    b: b as u8,
                })
            }
            6 | 9 | 12 => {
                let step = hex.len() / 3;
                let bits = (step * 4) as u32;
                let r = scale_component(&hex[0..step], bits)?;
                let g = scale_component(&hex[step..2 * step], bits)?;
                let b = scale_component(&hex[2 * step..3 * step], bits)?;
                Some(Rgb {
                    r: r as u8,
                    g: g as u8,
                    b: b as u8,
                })
            }
            _ => None,
        };
    }
    named_color(s)
}

/// Parse a colour as accepted for *configuration file* values by the
/// original `Color` value handler: named colours, `#RRGGBB`, and
/// `#RRGGBBAA` (alpha is dropped in this port's opaque `Rgb`).
/// The `#RGB` shorthand accepted by the CLI checker is rejected here,
/// matching the original handler.
#[must_use]
pub fn parse_color_config(input: &str) -> Option<Rgb> {
    let s = input.trim();
    if !s.is_ascii() {
        return None;
    }
    if let Some(hex) = s.strip_prefix('#') {
        return match hex.len() {
            6 => parse_color(s),
            8 => parse_color(&s[..7]),
            _ => None,
        };
    }
    named_color(s)
}
