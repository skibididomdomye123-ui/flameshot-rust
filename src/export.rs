//! Export pipeline: the Rust equivalent of `Flameshot::exportCapture`
//! plus `ScreenshotSaver` — geometry/raw to stdout, save to filesystem,
//! copy to clipboard; pin/upload are reported back to the caller.
//!
//! Documented deviations (see `docs/PARITY.md`): no save file dialog
//! (the configured/Pictures directory is used), image encoding supports
//! PNG/JPEG/BMP (other requested extensions receive PNG bytes), and the
//! Imgur upload task is unsupported.

use crate::config_paths;
use flameshot_core::{
    logger, CaptureRequest, Config, DateTimeParts, ExportTask, LogTarget, Region,
};
use flameshot_pixels::ImageBuffer;
use flameshot_platform::{ArboardClipboard, ClipboardService, CommandNotifier, Notifier};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// Logger delivering routed messages to notifier/stderr/log file/stdout.
/// Desktop notifications honour the `showDesktopNotification` setting.
pub struct AppLogger {
    notifier: CommandNotifier,
    notifications_enabled: std::sync::atomic::AtomicBool,
}

impl AppLogger {
    /// New logger with a system notifier (notifications enabled).
    pub fn new() -> Self {
        Self {
            notifier: CommandNotifier::default(),
            notifications_enabled: std::sync::atomic::AtomicBool::new(true),
        }
    }

    /// Logger configured from `config` (`showDesktopNotification`).
    pub fn with_config(config: &Config) -> Self {
        let logger = Self::new();
        logger.set_notifications_enabled(config.show_desktop_notification());
        logger
    }

    /// Enable/disable desktop notification delivery (config changes in
    /// the daemon apply through this without a restart).
    pub fn set_notifications_enabled(&self, enabled: bool) {
        self.notifications_enabled
            .store(enabled, std::sync::atomic::Ordering::Relaxed);
    }

    fn emit(
        &self,
        channel: flameshot_core::LogChannel,
        targets: LogTarget,
        msg: &str,
        path: Option<String>,
    ) {
        for delivery in logger::route(targets, channel, msg, path.clone()) {
            match delivery {
                flameshot_core::Delivery::Notification { text, path } => {
                    if self
                        .notifications_enabled
                        .load(std::sync::atomic::Ordering::Relaxed)
                    {
                        let body = match &path {
                            Some(p) => format!("{text} ({p})"),
                            None => text,
                        };
                        let _ = self.notifier.notify("Flameshot Info", &body);
                    }
                }
                flameshot_core::Delivery::Stderr(text) => eprintln!("{text}"),
                flameshot_core::Delivery::LogFile(text) => {
                    let dir = config_paths::cache_dir();
                    if std::fs::create_dir_all(&dir).is_ok() {
                        if let Ok(mut f) = std::fs::OpenOptions::new()
                            .create(true)
                            .append(true)
                            .open(dir.join("flameshot.log"))
                        {
                            let _ = writeln!(f, "{text}");
                        }
                    }
                }
                flameshot_core::Delivery::String(text) => eprintln!("{text}"),
                flameshot_core::Delivery::Stdout(text) => println!("{text}"),
            }
        }
    }

    /// Info message on the default targets (original `AbstractLogger::info()`).
    pub fn info(&self, msg: &str) {
        self.emit(
            flameshot_core::LogChannel::Info,
            LogTarget::DEFAULT,
            msg,
            None,
        );
    }

    /// Info message with a notification file path attached.
    pub fn info_path(&self, msg: &str, path: &str) {
        self.emit(
            flameshot_core::LogChannel::Info,
            LogTarget::DEFAULT,
            msg,
            Some(path.to_string()),
        );
    }

    /// Error message on the default targets.
    pub fn error(&self, msg: &str) {
        self.emit(
            flameshot_core::LogChannel::Error,
            LogTarget::DEFAULT,
            msg,
            None,
        );
    }
}

impl Default for AppLogger {
    fn default() -> Self {
        Self::new()
    }
}

/// Clipboard owner kept between calls (daemon clipboard hosting: the
/// `ArboardClipboard` handle must stay alive where the platform requires
/// it, so it is created once and reused).
pub struct ClipboardHolder {
    inner: Mutex<Option<ArboardClipboard>>,
}

impl ClipboardHolder {
    /// Empty holder (clipboard opened lazily on first use).
    pub fn new() -> Self {
        Self {
            inner: Mutex::new(None),
        }
    }

    fn with<R>(
        &self,
        f: impl FnOnce(&mut ArboardClipboard) -> Result<R, flameshot_platform::PlatformError>,
    ) -> Result<R, String> {
        let mut guard = self
            .inner
            .lock()
            .map_err(|_| "clipboard lock poisoned".to_string())?;
        if guard.is_none() {
            *guard =
                Some(ArboardClipboard::new().map_err(|e| format!("clipboard unavailable: {e}"))?);
        }
        let clip = guard.as_mut().expect("just initialised");
        f(clip).map_err(|e| e.to_string())
    }

    /// Copy an image to the clipboard.
    pub fn set_image(&self, image: &ImageBuffer) -> Result<(), String> {
        self.with(|c| c.set_image(image))
    }

    /// Copy text to the clipboard.
    pub fn set_text(&self, text: &str) -> Result<(), String> {
        self.with(|c| c.set_text(text))
    }
}

impl Default for ClipboardHolder {
    fn default() -> Self {
        Self::new()
    }
}

/// Extra export flags from editor tool buttons (merged with CLI tasks).
#[derive(Debug, Clone, Copy, Default)]
pub struct ExtraTasks {
    /// Save pressed in the editor.
    pub save: bool,
    /// Copy pressed in the editor.
    pub copy: bool,
    /// Pin pressed in the editor.
    pub pin: bool,
    /// Upload pressed in the editor.
    pub upload: bool,
}

/// Outcome of [`apply_export`].
#[derive(Debug, Default)]
pub struct ExportResult {
    /// Image to pin (clone), when a pin was requested.
    pub pin_image: Option<ImageBuffer>,
    /// Destination file actually written, when saved.
    pub saved_path: Option<String>,
}

fn absolutize(path: &str) -> PathBuf {
    let p = Path::new(path);
    if p.is_absolute() {
        p.to_path_buf()
    } else {
        std::env::current_dir().unwrap_or_default().join(p)
    }
}

/// Resolve the destination file for a save, mirroring
/// `FileNameHandler::properScreenshotPath` + `saveToFilesystemGUI`
/// fallbacks (configured save dir, else Pictures).
pub fn resolve_save_path(request_path: Option<&str>, config: &Config) -> String {
    let format = config.save_extension_configured().unwrap_or_default();
    let pattern = config.filename_pattern();
    let when = DateTimeParts::now();
    let exists = |s: &str| Path::new(s).exists();
    match request_path {
        Some(dest) => {
            let abs = absolutize(dest);
            let is_dir = abs.is_dir();
            let abs_str = abs.to_string_lossy().into_owned();
            flameshot_core::proper_screenshot_path(
                &abs_str, &format, &pattern, when, &exists, is_dir,
            )
        }
        None => {
            let base = match config.save_path() {
                Some(p) if Path::new(p).is_dir() => PathBuf::from(p),
                _ => config_paths::pictures_dir(),
            };
            let abs_str = absolutize(&base.to_string_lossy())
                .to_string_lossy()
                .into_owned();
            flameshot_core::proper_screenshot_path(&abs_str, &format, &pattern, when, &exists, true)
        }
    }
}

fn encode_for_path(path: &str, image: &ImageBuffer, config: &Config) -> Result<Vec<u8>, String> {
    let suffix = Path::new(path)
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("");
    let quality = config.jpeg_quality().clamp(0, 100) as u8;
    image.to_bytes_for_extension(suffix, quality)
}

fn save_image_file(path: &str, image: &ImageBuffer, config: &Config, logger: &AppLogger) {
    let path_buf = Path::new(path);
    let dir_ok = path_buf.parent().map(|d| d.is_dir()).unwrap_or(false);
    if !dir_ok {
        logger.error(&format!(
            "Error trying to save as {path}: parent directory does not exist"
        ));
        return;
    }
    match encode_for_path(path, image, config) {
        Ok(bytes) => match std::fs::write(path, bytes) {
            Ok(()) => logger.info_path(&format!("Capture saved as {path}"), path),
            Err(e) => logger.error(&format!("Error trying to save as {path}: {e}")),
        },
        Err(e) => logger.error(&format!("Error trying to save as {path}: {e}")),
    }
}

/// Upload `image` to Imgur (confirmation must already have been handled
/// by the caller when `uploadWithoutConfirmation` is false).
fn do_upload(
    image: &ImageBuffer,
    config: &Config,
    clipboard: &ClipboardHolder,
    logger: &AppLogger,
    confirmed: bool,
) {
    if !config.upload_without_confirmation() && !confirmed {
        logger.error("Upload cancelled: confirmation is required (enable uploadWithoutConfirmation to skip).");
        return;
    }
    let png = match image.to_png_bytes() {
        Ok(p) => p,
        Err(e) => {
            logger.error(&format!("Cannot encode screenshot for upload: {e}"));
            return;
        }
    };
    match flameshot_platform::upload_png(&png, &config.upload_client_secret()) {
        Ok(upload) => {
            let max = config.upload_history_max().max(0) as usize;
            if let Err(e) = flameshot_platform::save_upload_to_history(
                &config_paths::cache_dir(),
                image,
                &upload,
                "screenshot.png",
                max,
            ) {
                logger.error(&format!("Cannot save upload history: {e}"));
            }
            if config.copy_url_after_upload() && clipboard.set_text(&upload.link).is_ok() {
                logger.info("URL copied to clipboard.");
            }
            logger.info(&format!("Image uploaded: {}", upload.link));
        }
        Err(e) => logger.error(&format!("Upload failed: {e}")),
    }
}

/// Apply export tasks in the original order:
/// geometry → raw → save → copy → pin (reported) → upload.
#[allow(clippy::too_many_arguments)] // mirrors the original exportCapture parameter list
pub fn apply_export(
    image: &ImageBuffer,
    selection: Region,
    request: &CaptureRequest,
    extra: ExtraTasks,
    from_editor: bool,
    config: &Config,
    clipboard: &ClipboardHolder,
    logger: &AppLogger,
    upload_confirmed: bool,
) -> ExportResult {
    let mut result = ExportResult::default();
    let mut tasks = request.tasks();
    if extra.save {
        tasks |= ExportTask::SAVE;
    }
    if extra.copy {
        tasks |= ExportTask::COPY;
    }
    if extra.pin {
        tasks |= ExportTask::PIN;
    }
    if extra.upload {
        tasks |= ExportTask::UPLOAD;
    }

    if tasks.contains(ExportTask::PRINT_GEOMETRY) && !tasks.contains(ExportTask::PRINT_RAW) {
        let sel = selection.normalized();
        println!("{}x{}+{}+{}", sel.width, sel.height, sel.x, sel.y);
    }

    if tasks.contains(ExportTask::PRINT_RAW) {
        if let Ok(png) = image.to_png_bytes() {
            let mut stdout = std::io::stdout().lock();
            let _ = stdout.write_all(&png);
            let _ = stdout.flush();
        }
    }

    if tasks.contains(ExportTask::SAVE) {
        let dest = resolve_save_path(request.save_path(), config);
        save_image_file(&dest, image, config, logger);
        if Path::new(&dest).exists() {
            result.saved_path = Some(dest.clone());
            if from_editor && config.copy_path_after_save() {
                let shown = if cfg!(windows) {
                    dest.replace('/', "\\")
                } else {
                    dest.clone()
                };
                if clipboard.set_text(&shown).is_ok() {
                    logger.info(&format!("Path copied to clipboard as {shown}"));
                }
            }
        }
    }

    if tasks.contains(ExportTask::COPY) {
        if config.save_after_copy() {
            if let Some(dir) = config.save_path() {
                let dest = resolve_save_path(Some(dir), config);
                if Path::new(dir).is_dir() {
                    save_image_file(&dest, image, config, logger);
                    if Path::new(&dest).exists() {
                        result.saved_path = Some(dest);
                    }
                }
            }
            logger.info("Capture saved to clipboard.");
        } else {
            logger.info("Capture saved to clipboard.");
        }
        if let Err(e) = clipboard.set_image(image) {
            logger.error(&format!("Error while saving to clipboard: {e}"));
        }
    }

    if tasks.contains(ExportTask::PIN) {
        result.pin_image = Some(image.clone());
    }

    if tasks.contains(ExportTask::UPLOAD) {
        do_upload(image, config, clipboard, logger, upload_confirmed);
    }

    result
}
