//! Pixel buffer and annotation rasterisation migrated from Flameshot's
//! `QPainter`-based tools. This crate depends only on `flameshot-core`
//! (colour values) and the `image` crate (PNG/JPEG codecs).

#![forbid(unsafe_code)]

pub mod buffer;
pub mod draw;
pub mod text;

pub use buffer::ImageBuffer;
pub use flameshot_core::Rgb;
