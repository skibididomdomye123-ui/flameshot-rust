//! Imgur upload, mirroring `ImgurUploader`
//! (`src/tools/imgupload/storages/imgur/imguruploader.cpp`):
//! `POST https://api.imgur.com/3/image` as multipart `image` with an
//! `Authorization: Client-ID <id>` header; the response's
//! `data.link`/`data.deletehash` drive the result and history entry.

use crate::PlatformError;
use flameshot_core::history::{pack_file_name, thumbnail_size};
use flameshot_pixels::ImageBuffer;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Successful upload coordinates.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImgurUpload {
    /// Public image URL.
    pub link: String,
    /// Delete token for `https://imgur.com/delete/<token>`.
    pub delete_hash: String,
}

/// Parse an Imgur API response body.
pub fn parse_imgur_response(json: &str) -> Result<ImgurUpload, String> {
    let value: serde_json::Value =
        serde_json::from_str(json).map_err(|e| format!("invalid Imgur JSON: {e}"))?;
    let data = value.get("data").ok_or("Imgur response has no data")?;
    let link = data
        .get("link")
        .and_then(|v| v.as_str())
        .ok_or("Imgur response missing data.link")?;
    let delete_hash = data
        .get("deletehash")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    Ok(ImgurUpload {
        link: link.to_string(),
        delete_hash: delete_hash.to_string(),
    })
}

/// Upload PNG bytes to Imgur with the configured Client-ID.
pub fn upload_png(png: &[u8], client_id: &str) -> Result<ImgurUpload, PlatformError> {
    let agent = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(60))
        .build();
    // Hand-built multipart/form-data body (ureq 2.12 no longer ships a
    // multipart builder; the Imgur field shape is a single file part).
    let boundary = format!(
        "flameshot-rust-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos())
    );
    let mut body: Vec<u8> = Vec::with_capacity(png.len() + 512);
    body.extend_from_slice(
        format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"image\"; filename=\"screenshot.png\"\r\nContent-Type: image/png\r\n\r\n"
        )
        .as_bytes(),
    );
    body.extend_from_slice(png);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    let response = agent
        .post("https://api.imgur.com/3/image")
        .set("Authorization", &format!("Client-ID {client_id}"))
        .set(
            "Content-Type",
            &format!("multipart/form-data; boundary={boundary}"),
        )
        .send(&body[..])
        .map_err(|e| match e {
            ureq::Error::Status(code, _) => {
                PlatformError::Io(format!("Imgur upload rejected (HTTP {code})"))
            }
            other @ ureq::Error::Transport(_) => {
                PlatformError::Io(format!("Imgur upload failed: {other}"))
            }
        })?;
    let text = response
        .into_string()
        .map_err(|e| PlatformError::Io(format!("Imgur response unreadable: {e}")))?;
    parse_imgur_response(&text).map_err(PlatformError::Io)
}

/// Save a scaled preview to `<cache_dir>/history/` under the packed
/// history name, then trim the history to `max` newest entries
/// (mirrors `History::save`/`history` in the original).
pub fn save_upload_to_history(
    cache_dir: &Path,
    image: &ImageBuffer,
    upload: &ImgurUpload,
    file_name: &str,
    max: usize,
) -> Result<PathBuf, String> {
    let dir = cache_dir.join("history");
    std::fs::create_dir_all(&dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
    let (tw, th) = thumbnail_size(image.width(), image.height());
    let thumb = image.resized(tw.max(1), th.max(1));
    let packed = pack_file_name("imgur", &upload.delete_hash, file_name);
    let path = dir.join(&packed);
    let png = thumb.to_png_bytes()?;
    std::fs::write(&path, png).map_err(|e| format!("cannot write {}: {e}", path.display()))?;

    // Trim: newest first by mtime, delete the rest (original behaviour).
    let mut entries: Vec<(PathBuf, std::time::SystemTime)> = Vec::new();
    if let Ok(rd) = std::fs::read_dir(&dir) {
        for entry in rd.flatten() {
            let p = entry.path();
            if p.extension().and_then(|e| e.to_str()) == Some("png") {
                if let Ok(meta) = entry.metadata() {
                    if let Ok(modified) = meta.modified() {
                        entries.push((p, modified));
                    }
                }
            }
        }
    }
    entries.sort_by_key(|e| std::cmp::Reverse(e.1));
    for (old, _) in entries.into_iter().skip(max) {
        let _ = std::fs::remove_file(old);
    }
    Ok(path)
}
