//! Upload-history file naming, mirroring `History`
//! (`src/utils/history.{h,cpp}`): packed names are
//! `storageType-deleteToken-fileName` (token omitted when empty).
//! Unpacking takes the basename after the last `/` and splits on `-`.
//! Note: like the original, file names containing `-` do not round-trip
//! through the 3-part form; that quirk is preserved and documented.

/// Unpacked history file name parts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoryFileName {
    /// Original screenshot file name.
    pub file: String,
    /// Storage delete token (empty when absent).
    pub delete_token: String,
    /// Storage type (e.g. `imgur`, empty for plain files).
    pub storage_type: String,
}

/// Pack parts into a history file name (`History::packFileName`).
#[must_use]
pub fn pack_file_name(storage_type: &str, delete_token: &str, file_name: &str) -> String {
    if storage_type.is_empty() {
        return file_name.to_string();
    }
    if delete_token.is_empty() {
        format!("{storage_type}-{file_name}")
    } else {
        format!("{storage_type}-{delete_token}-{file_name}")
    }
}

/// Unpack a (possibly pathed) history file name (`History::unpackFileName`).
#[must_use]
pub fn unpack_file_name(packed: &str) -> HistoryFileName {
    let base = packed.rsplit('/').next().unwrap_or(packed);
    let parts: Vec<&str> = base.split('-').collect();
    match parts.len() {
        3 => HistoryFileName {
            storage_type: parts[0].to_string(),
            delete_token: parts[1].to_string(),
            file: parts[2].to_string(),
        },
        2 => HistoryFileName {
            storage_type: parts[0].to_string(),
            delete_token: String::new(),
            file: parts[1].to_string(),
        },
        // Original quirk: any other arity keeps only the first component.
        _ => HistoryFileName {
            storage_type: String::new(),
            delete_token: String::new(),
            file: parts.first().copied().unwrap_or("").to_string(),
        },
    }
}

/// Preview limits from `history.h`.
pub const PREVIEW_MAX_WIDTH: u32 = 250;
/// Preview limits from `history.h`.
pub const PREVIEW_MAX_HEIGHT: u32 = 100;

/// Size of the stored preview for a `width`x`height` pixmap: scaled to fit
/// 250x100 preserving aspect ratio, never upscaled (the original picks
/// scale-to-height when `h/100 >= w/250`, else scale-to-width).
#[must_use]
pub fn thumbnail_size(width: u32, height: u32) -> (u32, u32) {
    if width == 0 || height == 0 {
        return (0, 0);
    }
    if width <= PREVIEW_MAX_WIDTH && height <= PREVIEW_MAX_HEIGHT {
        return (width, height);
    }
    let by_height = height / PREVIEW_MAX_HEIGHT >= width / PREVIEW_MAX_WIDTH;
    let scaled = |num: u32, den: u32, factor: u32| -> u32 {
        // Qt proportional scaling rounds to nearest (12.5 -> 13).
        ((u64::from(num) * u64::from(factor) + u64::from(den) / 2) / u64::from(den)) as u32
    };
    if by_height {
        let w = scaled(width, height, PREVIEW_MAX_HEIGHT).clamp(1, u32::MAX);
        (w, PREVIEW_MAX_HEIGHT)
    } else {
        let h = scaled(height, width, PREVIEW_MAX_WIDTH).clamp(1, PREVIEW_MAX_HEIGHT);
        (PREVIEW_MAX_WIDTH, h)
    }
}
