//! Clipboard integration, mirroring the original's two roles:
//! - short-lived CLI processes hand clipboard ownership to the daemon so
//!   the clipboard survives process exit (X11 semantics);
//! - the daemon/in-process owner actually writes the selection.
//!
//! [`ArboardClipboard`] is the real OS clipboard. [`MemoryClipboard`] is
//! the in-process hosting equivalent used by tests and by the GUI editor
//! before the process exits.

use crate::{ClipboardService, PlatformError};
use flameshot_pixels::ImageBuffer;
use std::borrow::Cow;

/// In-memory clipboard: holds the last text and/or image set.
#[derive(Debug, Default, Clone)]
pub struct MemoryClipboard {
    text: Option<String>,
    image: Option<ImageBuffer>,
}

impl ClipboardService for MemoryClipboard {
    fn set_text(&mut self, text: &str) -> Result<(), PlatformError> {
        self.text = Some(text.to_string());
        Ok(())
    }

    fn get_text(&self) -> Result<Option<String>, PlatformError> {
        Ok(self.text.clone())
    }

    fn set_image(&mut self, image: &ImageBuffer) -> Result<(), PlatformError> {
        self.image = Some(image.clone());
        Ok(())
    }

    fn get_image(&self) -> Result<Option<ImageBuffer>, PlatformError> {
        Ok(self.image.clone())
    }
}

/// Real OS clipboard via `arboard`.
pub struct ArboardClipboard {
    inner: arboard::Clipboard,
}

impl ArboardClipboard {
    /// Open the system clipboard. Fails when no desktop session is
    /// available (headless CI, bare Wayland without a selection owner).
    pub fn new() -> Result<Self, PlatformError> {
        arboard::Clipboard::new()
            .map(|inner| Self { inner })
            .map_err(|e| PlatformError::Clipboard(e.to_string()))
    }
}

impl ClipboardService for ArboardClipboard {
    fn set_text(&mut self, text: &str) -> Result<(), PlatformError> {
        self.inner
            .set_text(text)
            .map_err(|e| PlatformError::Clipboard(e.to_string()))
    }

    fn get_text(&self) -> Result<Option<String>, PlatformError> {
        // arboard's get_text needs &mut; interior mutability is not
        // available, so reads go through a fresh handle each time.
        let mut clip =
            arboard::Clipboard::new().map_err(|e| PlatformError::Clipboard(e.to_string()))?;
        match clip.get_text() {
            Ok(t) => Ok(Some(t)),
            Err(arboard::Error::ClipboardNotSupported | arboard::Error::ContentNotAvailable) => {
                Ok(None)
            }
            Err(e) => Err(PlatformError::Clipboard(e.to_string())),
        }
    }

    fn set_image(&mut self, image: &ImageBuffer) -> Result<(), PlatformError> {
        let data = arboard::ImageData {
            width: image.width() as usize,
            height: image.height() as usize,
            bytes: Cow::Owned(image.to_rgba_bytes()),
        };
        self.inner
            .set_image(data)
            .map_err(|e| PlatformError::Clipboard(e.to_string()))
    }

    fn get_image(&self) -> Result<Option<ImageBuffer>, PlatformError> {
        let mut clip =
            arboard::Clipboard::new().map_err(|e| PlatformError::Clipboard(e.to_string()))?;
        match clip.get_image() {
            Ok(data) => Ok(ImageBuffer::from_rgba_bytes(
                data.width as u32,
                data.height as u32,
                &data.bytes,
            )),
            Err(
                arboard::Error::ClipboardNotSupported
                | arboard::Error::ContentNotAvailable
                | arboard::Error::ConversionFailure,
            ) => Ok(None),
            Err(e) => Err(PlatformError::Clipboard(e.to_string())),
        }
    }
}
