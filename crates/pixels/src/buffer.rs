//! RGBA pixel buffer wrapping the `image` crate's `RgbaImage`, with the
//! small set of operations the capture/editor pipeline needs. Colours are
//! [`flameshot_core::Rgb`] values; buffers are always opaque on creation
//! (screenshots), while clones may carry alpha from PNG decoding.

use flameshot_core::Rgb;
use image::GenericImageView;
use std::io::Cursor;

/// An owned RGBA image.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImageBuffer {
    inner: image::RgbaImage,
}

impl ImageBuffer {
    /// Solid-filled buffer.
    #[must_use]
    pub fn filled(width: u32, height: u32, colour: Rgb) -> Self {
        Self {
            inner: image::RgbaImage::from_pixel(
                width,
                height,
                image::Rgba([colour.r, colour.g, colour.b, 255]),
            ),
        }
    }

    /// Buffer wrapping an existing image.
    #[must_use]
    pub fn from_rgba_image(inner: image::RgbaImage) -> Self {
        Self { inner }
    }

    /// Borrow the inner image.
    #[must_use]
    pub fn as_rgba_image(&self) -> &image::RgbaImage {
        &self.inner
    }

    /// Width in pixels.
    #[must_use]
    pub fn width(&self) -> u32 {
        self.inner.width()
    }

    /// Height in pixels.
    #[must_use]
    pub fn height(&self) -> u32 {
        self.inner.height()
    }

    /// Build from raw RGBA bytes (row-major, 4 bytes/pixel).
    /// Returns `None` when the byte length does not match the dimensions.
    pub fn from_rgba_bytes(width: u32, height: u32, bytes: &[u8]) -> Option<Self> {
        image::RgbaImage::from_raw(width, height, bytes.to_vec()).map(Self::from_rgba_image)
    }

    /// Raw RGBA bytes (row-major).
    #[must_use]
    pub fn to_rgba_bytes(&self) -> Vec<u8> {
        self.inner.as_raw().clone()
    }

    /// Pixel colour at `(x, y)`; out-of-bounds reads return black as a
    /// documented sentinel (writes out of bounds are silently dropped).
    #[must_use]
    pub fn pixel(&self, x: i32, y: i32) -> Rgb {
        if x < 0 || y < 0 || x as u32 >= self.width() || y as u32 >= self.height() {
            return Rgb::new(0, 0, 0);
        }
        let p = self.inner.get_pixel(x as u32, y as u32);
        Rgb::new(p[0], p[1], p[2])
    }

    /// Alpha channel at `(x, y)`; 0 out of bounds.
    #[must_use]
    pub fn alpha(&self, x: i32, y: i32) -> u8 {
        if x < 0 || y < 0 || x as u32 >= self.width() || y as u32 >= self.height() {
            return 0;
        }
        self.inner.get_pixel(x as u32, y as u32)[3]
    }

    /// Set an opaque pixel, ignoring out-of-bounds coordinates.
    pub fn set_pixel(&mut self, x: i32, y: i32, colour: Rgb) {
        if x < 0 || y < 0 || x as u32 >= self.width() || y as u32 >= self.height() {
            return;
        }
        self.inner.put_pixel(
            x as u32,
            y as u32,
            image::Rgba([colour.r, colour.g, colour.b, 255]),
        );
    }

    /// Blend `colour` over the current pixel with the given alpha
    /// (255 = replace), preserving the destination alpha.
    pub fn blend_pixel(&mut self, x: i32, y: i32, colour: Rgb, alpha: u8) {
        if x < 0 || y < 0 || x as u32 >= self.width() || y as u32 >= self.height() {
            return;
        }
        let dst = self.pixel(x, y);
        let a = f32::from(alpha) / 255.0;
        let mix = |d: u8, s: u8| -> u8 {
            ((f32::from(d) * (1.0 - a)) + (f32::from(s) * a)).round() as u8
        };
        self.set_pixel(
            x,
            y,
            Rgb::new(
                mix(dst.r, colour.r),
                mix(dst.g, colour.g),
                mix(dst.b, colour.b),
            ),
        );
    }

    /// Crop to the rectangle clamped to the buffer bounds.
    /// `None` when the clamped area is empty.
    #[must_use]
    pub fn crop(&self, x: i32, y: i32, width: i32, height: i32) -> Option<Self> {
        let x1 = x.clamp(0, self.width() as i32);
        let y1 = y.clamp(0, self.height() as i32);
        let x2 = (x + width).clamp(0, self.width() as i32);
        let y2 = (y + height).clamp(0, self.height() as i32);
        if x2 <= x1 || y2 <= y1 {
            return None;
        }
        let view = self
            .inner
            .view(x1 as u32, y1 as u32, (x2 - x1) as u32, (y2 - y1) as u32);
        Some(Self::from_rgba_image(view.to_image()))
    }

    /// Encode as PNG bytes.
    pub fn to_png_bytes(&self) -> Result<Vec<u8>, String> {
        let mut bytes = Vec::new();
        self.inner
            .write_to(&mut Cursor::new(&mut bytes), image::ImageFormat::Png)
            .map_err(|e| format!("PNG encode failed: {e}"))?;
        Ok(bytes)
    }

    /// Encode as JPEG bytes with the given quality (0..=100).
    pub fn to_jpeg_bytes(&self, quality: u8) -> Result<Vec<u8>, String> {
        let mut bytes = Vec::new();
        let mut encoder =
            image::codecs::jpeg::JpegEncoder::new_with_quality(Cursor::new(&mut bytes), quality);
        encoder
            .encode_image(&self.inner)
            .map_err(|e| format!("JPEG encode failed: {e}"))?;
        Ok(bytes)
    }

    /// Encode as BMP bytes.
    pub fn to_bmp_bytes(&self) -> Result<Vec<u8>, String> {
        let mut bytes = Vec::new();
        self.inner
            .write_to(&mut Cursor::new(&mut bytes), image::ImageFormat::Bmp)
            .map_err(|e| format!("BMP encode failed: {e}"))?;
        Ok(bytes)
    }

    /// Encode using the format named by a file extension
    /// (`png`, `jpg`/`jpeg` at `jpeg_quality`, `bmp`, `gif`, `webp`,
    /// `tiff`, `pnm` families via the `image` crate). Unknown extensions
    /// fall back to PNG bytes.
    pub fn to_bytes_for_extension(
        &self,
        extension: &str,
        jpeg_quality: u8,
    ) -> Result<Vec<u8>, String> {
        let ext = extension
            .trim()
            .trim_start_matches('.')
            .to_ascii_lowercase();
        let mut bytes = Vec::new();
        if ext == "jpg" || ext == "jpeg" {
            let mut encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(
                Cursor::new(&mut bytes),
                jpeg_quality,
            );
            encoder
                .encode_image(&self.inner)
                .map_err(|e| format!("JPEG encode failed: {e}"))?;
            return Ok(bytes);
        }
        let format = image::ImageFormat::from_extension(&ext).unwrap_or(image::ImageFormat::Png);
        self.inner
            .write_to(&mut Cursor::new(&mut bytes), format)
            .map_err(|e| format!("{format:?} encode failed: {e}"))?;
        Ok(bytes)
    }

    /// Decode PNG (or JPEG) bytes into a buffer.
    pub fn from_png_bytes(bytes: &[u8]) -> Result<Self, String> {
        let decoded = image::ImageReader::new(Cursor::new(bytes))
            .with_guessed_format()
            .map_err(|e| format!("image open failed: {e}"))?
            .decode()
            .map_err(|e| format!("image decode failed: {e}"))?;
        Ok(Self::from_rgba_image(decoded.to_rgba8()))
    }

    /// Copy `src` onto this buffer at pixel offset `(dx, dy)`, clamped
    /// to the destination bounds (used to composite multi-monitor
    /// captures, mirroring the original `QPainter::drawPixmap` offsets).
    pub fn blit(&mut self, src: &Self, dx: i32, dy: i32) {
        for sy in 0..src.height() as i32 {
            for sx in 0..src.width() as i32 {
                let (tx, ty) = (dx + sx, dy + sy);
                if tx >= 0 && ty >= 0 && (tx as u32) < self.width() && (ty as u32) < self.height() {
                    let p = src.inner.get_pixel(sx as u32, sy as u32);
                    self.inner.put_pixel(tx as u32, ty as u32, *p);
                }
            }
        }
    }

    /// Nearest-neighbour resize (preview thumbnails only; the original
    /// uses smooth scaling for previews — pixel parity is not claimed).
    #[must_use]
    pub fn resized(&self, width: u32, height: u32) -> Self {
        Self::from_rgba_image(image::imageops::resize(
            &self.inner,
            width.max(1),
            height.max(1),
            image::imageops::FilterType::Nearest,
        ))
    }
}
