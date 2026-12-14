//! Secondary windows reusing the editor shell's patterns: pinned image
//! view, configuration editor, application launcher and info window.
//! These mirror `PinWidget`, `ConfigWindow`, `CaptureLauncher` and
//! `InfoWindow` from the original, simplified to the settings and flows
//! the binary layer drives (see `docs/PARITY.md` for the exact subset).

use flameshot_core::Config;
use flameshot_pixels::ImageBuffer;
use std::sync::{Arc, Mutex};

pub(crate) fn load_texture(
    ctx: &egui::Context,
    name: &str,
    img: &ImageBuffer,
) -> egui::TextureHandle {
    let color_image = egui::ColorImage::from_rgba_unmultiplied(
        [img.width() as usize, img.height() as usize],
        &img.to_rgba_bytes(),
    );
    ctx.load_texture(name, color_image, egui::TextureOptions::default())
}

pub(crate) fn draw_image_fit(ui: &mut egui::Ui, texture: &egui::TextureHandle, img: &ImageBuffer) {
    let available = ui.available_size();
    let scale = (available.x / img.width().max(1) as f32)
        .min(available.y / img.height().max(1) as f32)
        .max(0.01);
    let size = egui::vec2(img.width() as f32 * scale, img.height() as f32 * scale);
    let rect = egui::Rect::from_min_size(ui.cursor().min, size);
    ui.painter().image(
        texture.id(),
        rect,
        egui::Rect::from_min_max(egui::Pos2::ZERO, egui::Pos2::new(1.0, 1.0)),
        egui::Color32::WHITE,
    );
    ui.allocate_exact_size(size, egui::Sense::hover());
}

// ---------------------------------------------------------------- pin

/// Pinned-screenshot window state (also used embedded in the daemon).
pub struct PinApp {
    image: ImageBuffer,
    texture: Option<egui::TextureHandle>,
    embedded: bool,
    /// Set when the user asked to close (Esc/Q/button).
    pub finished: bool,
}

impl PinApp {
    /// New pin window over `image`.
    #[must_use]
    pub fn new(image: ImageBuffer) -> Self {
        Self {
            image,
            texture: None,
            embedded: false,
            finished: false,
        }
    }

    /// Mark embedded in the daemon.
    pub fn set_embedded(&mut self, embedded: bool) {
        self.embedded = embedded;
    }

    /// One frame (standalone and daemon-embedded).
    pub fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        if self.texture.is_none() {
            self.texture = Some(load_texture(ui.ctx(), "flameshot-pin", &self.image));
        }
        let ctx = ui.ctx().clone();
        if ctx.input(|i| i.key_pressed(egui::Key::Escape) || i.key_pressed(egui::Key::Q)) {
            self.finished = true;
        }
        ui.vertical(|ui| {
            if let Some(texture) = &self.texture {
                draw_image_fit(ui, texture, &self.image);
            }
            if ui.button("Close (Ctrl+Q)").clicked() {
                self.finished = true;
            }
        });
        if self.finished && !self.embedded {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }
}

impl eframe::App for PinApp {
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        PinApp::ui(self, ui, frame);
    }
}

/// Show a pinned screenshot in its own window (blocks until closed).
pub fn run_pin_window(image: ImageBuffer) -> Result<(), String> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Flameshot pin")
            .with_inner_size([640.0, 480.0]),
        ..Default::default()
    };
    eframe::run_native(
        "Flameshot pin",
        options,
        Box::new(move |_cc| Ok(Box::new(PinApp::new(image)) as Box<dyn eframe::App>)),
    )
    .map_err(|e| format!("pin window failed: {e}"))
}

// ------------------------------------------------------------- config

/// Configuration window state.
pub struct ConfigApp {
    cfg: Config,
    save_path: String,
    pattern: String,
    show_help: bool,
    notifications: bool,
    tray_disabled: bool,
    autostart: bool,
    check_updates: bool,
    thickness: i32,
    jpeg_quality: i32,
    opacity: i32,
    ui_color: egui::Color32,
    draw_color: egui::Color32,
    /// Set when the user pressed Save.
    pub finished: bool,
    /// The edited configuration once saved.
    pub outcome: Option<Config>,
    slot: Option<Arc<Mutex<Option<Config>>>>,
    embedded: bool,
}

impl ConfigApp {
    /// New configuration window editing `cfg`.
    #[must_use]
    pub fn new(cfg: Config) -> Self {
        let to_color = |rgb: Option<(u8, u8, u8)>| {
            rgb.map_or(egui::Color32::RED, |(r, g, b)| {
                egui::Color32::from_rgb(r, g, b)
            })
        };
        Self {
            save_path: cfg.save_path().unwrap_or_default().to_string(),
            pattern: cfg.filename_pattern(),
            show_help: cfg.show_help(),
            notifications: cfg.show_desktop_notification(),
            tray_disabled: cfg.disabled_tray_icon(),
            autostart: cfg.startup_launch(),
            check_updates: cfg.check_for_updates(),
            thickness: cfg.draw_thickness(),
            jpeg_quality: cfg.jpeg_quality(),
            opacity: cfg.contrast_opacity(),
            ui_color: to_color(cfg.ui_color()),
            draw_color: to_color(cfg.draw_color()),
            cfg,
            finished: false,
            outcome: None,
            slot: None,
            embedded: false,
        }
    }

    /// Mark embedded in the daemon (no viewport close on save).
    pub fn set_embedded(&mut self, embedded: bool) {
        self.embedded = embedded;
    }

    /// Whether the window finished (saved or cancelled returns outcome None).
    #[must_use]
    pub fn is_finished(&self) -> bool {
        self.finished
    }

    fn build_config(&mut self) -> Config {
        let mut c = self.cfg.clone();
        c.set_general("savePath", self.save_path.trim().to_string());
        c.set_general("filenamePattern", self.pattern.trim().to_string());
        c.set_general("showHelp", self.show_help.to_string());
        c.set_general("showDesktopNotification", self.notifications.to_string());
        c.set_general("disabledTrayIcon", self.tray_disabled.to_string());
        c.set_general("startupLaunch", self.autostart.to_string());
        c.set_general("checkForUpdates", self.check_updates.to_string());
        c.set_general("drawThickness", self.thickness.to_string());
        c.set_general("jpegQuality", self.jpeg_quality.to_string());
        c.set_general("contrastOpacity", self.opacity.to_string());
        c.set_general(
            "uiColor",
            format!(
                "#{:02x}{:02x}{:02x}",
                self.ui_color.r(),
                self.ui_color.g(),
                self.ui_color.b()
            ),
        );
        c.set_general(
            "drawColor",
            format!(
                "#{:02x}{:02x}{:02x}",
                self.draw_color.r(),
                self.draw_color.g(),
                self.draw_color.b()
            ),
        );
        c
    }

    /// One frame.
    pub fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        if self.finished {
            return;
        }
        let ctx = ui.ctx().clone();
        ui.vertical(|ui| {
            ui.heading("Flameshot configuration");
            ui.horizontal(|ui| {
                ui.label("Save path:");
                ui.text_edit_singleline(&mut self.save_path);
            });
            ui.horizontal(|ui| {
                ui.label("Filename pattern:");
                ui.text_edit_singleline(&mut self.pattern);
            });
            ui.checkbox(&mut self.show_help, "Show help on capture");
            ui.checkbox(&mut self.notifications, "Desktop notifications");
            ui.checkbox(&mut self.tray_disabled, "Disable tray icon");
            ui.checkbox(&mut self.autostart, "Launch at startup");
            ui.checkbox(&mut self.check_updates, "Check for updates");
            ui.add(egui::Slider::new(&mut self.thickness, 1..=30).text("Draw thickness"));
            ui.add(egui::Slider::new(&mut self.jpeg_quality, 0..=100).text("JPEG quality"));
            ui.add(egui::Slider::new(&mut self.opacity, 0..=255).text("Selection dim opacity"));
            ui.horizontal(|ui| {
                ui.label("UI colour:");
                let mut ui_rgb = [self.ui_color.r(), self.ui_color.g(), self.ui_color.b()];
                if ui.color_edit_button_srgb(&mut ui_rgb).changed() {
                    self.ui_color = egui::Color32::from_rgb(ui_rgb[0], ui_rgb[1], ui_rgb[2]);
                }
                ui.label("Draw colour:");
                let mut draw_rgb = [
                    self.draw_color.r(),
                    self.draw_color.g(),
                    self.draw_color.b(),
                ];
                if ui.color_edit_button_srgb(&mut draw_rgb).changed() {
                    self.draw_color =
                        egui::Color32::from_rgb(draw_rgb[0], draw_rgb[1], draw_rgb[2]);
                }
            });
            ui.horizontal(|ui| {
                if ui.button("Save").clicked() {
                    let built = self.build_config();
                    if let Some(slot) = &self.slot {
                        if let Ok(mut g) = slot.lock() {
                            *g = Some(built.clone());
                        }
                    }
                    self.outcome = Some(built);
                    self.finished = true;
                    if !self.embedded {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                }
                if ui.button("Cancel").clicked() {
                    self.finished = true;
                    if !self.embedded {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                }
            });
        });
    }
}

impl eframe::App for ConfigApp {
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        ConfigApp::ui(self, ui, frame);
    }
}

/// Run the configuration window; returns the edited config on Save.
pub fn run_config_window(config: Config) -> Result<Option<Config>, String> {
    let slot = Arc::new(Mutex::new(None::<Config>));
    let slot_clone = Arc::clone(&slot);
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Flameshot configuration")
            .with_inner_size([560.0, 520.0]),
        ..Default::default()
    };
    let result = eframe::run_native(
        "Flameshot configuration",
        options,
        Box::new(move |_cc| {
            let mut app = ConfigApp::new(config);
            app.slot = Some(slot_clone);
            Ok(Box::new(app) as Box<dyn eframe::App>)
        }),
    );
    match result {
        Ok(()) => Ok(slot
            .lock()
            .map_err(|_| "config lock poisoned".to_string())?
            .take()),
        Err(e) => Err(format!("configuration window failed: {e}")),
    }
}

// ------------------------------------------------------------ launcher

/// One launcher entry (name + exec string the binary will launch).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LauncherAppEntry {
    /// Display name.
    pub name: String,
    /// Command to run (`.desktop` Exec line or `.lnk` path).
    pub exec: String,
    /// Runs inside a terminal emulator (`.desktop` `Terminal=true`).
    pub terminal: bool,
}

/// Launcher window state.
pub struct LauncherApp {
    apps: Vec<LauncherAppEntry>,
    filter: String,
    slot: Option<Arc<Mutex<Option<String>>>>,
    embedded: bool,
    /// Set when an app was chosen.
    pub finished: bool,
    /// Chosen exec string, once finished.
    pub outcome: Option<String>,
}

impl LauncherApp {
    /// New launcher over `apps`.
    #[must_use]
    pub fn new(apps: Vec<LauncherAppEntry>) -> Self {
        Self {
            apps,
            filter: String::new(),
            slot: None,
            embedded: false,
            finished: false,
            outcome: None,
        }
    }

    /// Mark embedded in the daemon.
    pub fn set_embedded(&mut self, embedded: bool) {
        self.embedded = embedded;
    }

    fn choose(&mut self, ctx: &egui::Context, exec: String) {
        if let Some(slot) = &self.slot {
            if let Ok(mut g) = slot.lock() {
                *g = Some(exec.clone());
            }
        }
        self.outcome = Some(exec);
        self.finished = true;
        if !self.embedded {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }

    /// One frame.
    pub fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        if self.finished {
            return;
        }
        let ctx = ui.ctx().clone();
        ui.vertical(|ui| {
            ui.heading("Open capture with…");
            ui.text_edit_singleline(&mut self.filter);
            let needle = self.filter.to_lowercase();
            let mut chosen: Option<String> = None;
            egui::ScrollArea::vertical().show(ui, |ui| {
                for app in &self.apps {
                    if (needle.is_empty() || app.name.to_lowercase().contains(&needle))
                        && ui.button(&app.name).clicked()
                    {
                        chosen = Some(app.exec.clone());
                    }
                }
            });
            if let Some(exec) = chosen {
                self.choose(&ctx, exec);
            }
            if ui.button("Cancel").clicked() {
                self.finished = true;
                if !self.embedded {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
        });
    }
}

impl eframe::App for LauncherApp {
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        LauncherApp::ui(self, ui, frame);
    }
}

/// Run the launcher window; returns the chosen exec string.
pub fn run_launcher_window(apps: Vec<LauncherAppEntry>) -> Result<Option<String>, String> {
    let slot = Arc::new(Mutex::new(None::<String>));
    let slot_clone = Arc::clone(&slot);
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Flameshot launcher")
            .with_inner_size([480.0, 560.0]),
        ..Default::default()
    };
    let result = eframe::run_native(
        "Flameshot launcher",
        options,
        Box::new(move |_cc| {
            let mut app = LauncherApp::new(apps);
            app.slot = Some(slot_clone);
            Ok(Box::new(app) as Box<dyn eframe::App>)
        }),
    );
    match result {
        Ok(()) => Ok(slot
            .lock()
            .map_err(|_| "launcher lock poisoned".to_string())?
            .take()),
        Err(e) => Err(format!("launcher window failed: {e}")),
    }
}

// ------------------------------------------------- dialogs (native)

/// Native save-file dialog (rfd) seeded from the resolved default path.
/// Returns the chosen destination, or `None` when cancelled — this is
/// the original `ShowSaveFileDialog` step of `saveToFilesystemGUI`,
/// skipped when `savePathFixed` is set (handled by the caller).
#[must_use]
pub fn run_save_dialog(initial: &std::path::Path) -> Option<std::path::PathBuf> {
    let mut dialog = rfd::FileDialog::new();
    if let Some(parent) = initial.parent() {
        dialog = dialog.set_directory(parent);
    }
    if let Some(name) = initial.file_name() {
        dialog = dialog.set_file_name(name.to_string_lossy().into_owned());
    }
    dialog.save_file()
}

/// Confirmation window state (used before Imgur uploads).
pub struct ConfirmApp {
    message: String,
    slot: Option<Arc<Mutex<bool>>>,
}

impl eframe::App for ConfirmApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        ui.vertical(|ui| {
            ui.label(&self.message);
            ui.horizontal(|ui| {
                if ui.button("Yes").clicked() {
                    if let Some(slot) = &self.slot {
                        if let Ok(mut g) = slot.lock() {
                            *g = true;
                        }
                    }
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
                if ui.button("No").clicked() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            });
        });
    }
}

/// Ask the user a yes/no question in its own window (blocks).
#[must_use]
pub fn run_confirm_window(message: &str) -> bool {
    let slot = Arc::new(Mutex::new(false));
    let slot_clone = Arc::clone(&slot);
    let message = message.to_string();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Flameshot")
            .with_inner_size([420.0, 160.0]),
        ..Default::default()
    };
    let result = eframe::run_native(
        "Flameshot",
        options,
        Box::new(move |_cc| {
            Ok(Box::new(ConfirmApp {
                message: message.clone(),
                slot: Some(slot_clone),
            }) as Box<dyn eframe::App>)
        }),
    );
    match result {
        Ok(()) => slot.lock().is_ok_and(|g| *g),
        Err(_) => false,
    }
}

// ---------------------------------------------------------------- info

/// Simple info window (mirrors `InfoWindow`'s role).
pub struct InfoApp {
    text: String,
    /// Set when Close was pressed.
    pub finished: bool,
    embedded: bool,
}

impl InfoApp {
    /// New info window with `text`.
    pub fn new(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            finished: false,
            embedded: false,
        }
    }

    /// Mark embedded in the daemon.
    pub fn set_embedded(&mut self, embedded: bool) {
        self.embedded = embedded;
    }

    /// One frame.
    pub fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        ui.vertical(|ui| {
            ui.label(&self.text);
            if ui.button("Close").clicked() {
                self.finished = true;
                if !self.embedded {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
        });
    }
}

impl eframe::App for InfoApp {
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        InfoApp::ui(self, ui, frame);
    }
}

/// Show an info window (blocks until closed).
pub fn run_info_window(text: impl Into<String>) -> Result<(), String> {
    let text = text.into();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Flameshot")
            .with_inner_size([520.0, 420.0]),
        ..Default::default()
    };
    eframe::run_native(
        "Flameshot",
        options,
        Box::new(move |_cc| Ok(Box::new(InfoApp::new(text.clone())) as Box<dyn eframe::App>)),
    )
    .map_err(|e| format!("info window failed: {e}"))
}
