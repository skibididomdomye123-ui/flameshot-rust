//! Daemon application: a single hidden eframe/winit event loop hosting
//! the tray, and switching the same viewport between tray-only, editor,
//! pin, configuration, launcher and info modes.
//!
//! This mirrors the original architecture (`FlameshotDaemon` inside the
//! daemon `QApplication`) with one event loop: on Windows the tray backend
//! needs the thread's message pump, which winit provides here, so tray
//! clicks are delivered while the window is hidden and `logic()` polls
//! them on a repaint timer. Capture/editor/config transitions reuse the
//! same viewport instead of nested event loops.

use crate::app::{EditorApp, EditorOutcome};
use crate::windows::{ConfigApp, InfoApp, LauncherApp, LauncherAppEntry, PinApp};
use flameshot_core::{Config, VERSION};
use flameshot_pixels::ImageBuffer;
use flameshot_platform::{TrayCommand, TrayService};
use std::sync::Arc;
use std::time::Duration;

/// Callbacks supplied by the binary layer (capture + export side effects
/// stay outside the GUI crate).
pub struct DaemonHooks {
    /// Capture the current screenshot when the tray/editor is invoked.
    pub capture: Arc<dyn Fn() -> Result<ImageBuffer, String> + Send + Sync>,
    /// Called with every finished editor outcome.
    pub on_outcome: Arc<dyn Fn(EditorOutcome) + Send + Sync>,
    /// Called with a saved configuration.
    pub on_config: Arc<dyn Fn(Config) + Send + Sync>,
    /// Called with the exec string chosen in the launcher.
    pub on_launcher: Arc<dyn Fn(String) + Send + Sync>,
    /// Manual update check (tray menu); returns the user-facing message.
    pub on_check_updates: Arc<dyn Fn() -> String + Send + Sync>,
    /// Launcher entries shown from the tray.
    pub apps: Vec<LauncherAppEntry>,
}

enum Mode {
    Tray,
    Editing(Box<EditorApp>),
    Pin(Box<PinApp>),
    Config(Box<ConfigApp>),
    Launcher(Box<LauncherApp>),
    Info(Box<InfoApp>),
}

/// Hidden daemon app.
pub struct DaemonApp {
    tray: Option<Box<dyn TrayService>>,
    hotkeys: Option<flameshot_platform::HotkeyListener>,
    mode: Mode,
    hooks: Arc<DaemonHooks>,
    config: Config,
}

/// What the daemon app should do with a finished editor outcome.
/// Regression contract: a pin outcome must still export save/copy work.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OutcomeDisposition {
    /// Cancelled — discard.
    Ignore,
    /// Export via the binary hook only.
    ExportOnly,
    /// Export via the hook, then show the pin window.
    ExportThenPin,
}

/// Decide the daemon disposition for a finished editor outcome.
#[must_use]
pub fn outcome_disposition(outcome: &EditorOutcome) -> OutcomeDisposition {
    if outcome.cancelled {
        OutcomeDisposition::Ignore
    } else if outcome.pin {
        OutcomeDisposition::ExportThenPin
    } else {
        OutcomeDisposition::ExportOnly
    }
}

/// Whether a tray Capture may replace the current mode (never while
/// an editor session is in progress — that would discard its work).
#[must_use]
pub fn capture_allowed(editing: bool) -> bool {
    !editing
}

impl DaemonApp {
    fn show(ctx: &egui::Context) {
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
    }

    fn show_editor(ctx: &egui::Context) {
        // Closest to the original fullscreen overlay editor.
        ctx.send_viewport_cmd(egui::ViewportCommand::Decorations(false));
        ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(true));
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
    }

    fn hide(ctx: &egui::Context) {
        ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(false));
        ctx.send_viewport_cmd(egui::ViewportCommand::Decorations(true));
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
    }

    fn handle_tray_command(&mut self, ctx: &egui::Context, command: TrayCommand) {
        match command {
            TrayCommand::CaptureOnScreen(_) => {
                // Per-screen tray capture is not offered by this tray
                // menu; never silently capture a different screen.
                if let Some(tray) = &self.tray {
                    let _ = tray.show_message(
                        "Flameshot",
                        "Capture-on-screen from the tray is not available in this build.",
                    );
                }
            }
            TrayCommand::Capture => {
                if !capture_allowed(matches!(self.mode, Mode::Editing(_))) {
                    return;
                }
                match (self.hooks.capture)() {
                    Ok(image) => {
                        let mut app = EditorApp::new(image, self.config.clone(), None);
                        app.embedded = true;
                        self.mode = Mode::Editing(Box::new(app));
                        Self::show_editor(ctx);
                    }
                    Err(e) => {
                        if let Some(tray) = &self.tray {
                            let _ = tray.show_message("Flameshot", &format!("Capture failed: {e}"));
                        }
                    }
                }
            }
            TrayCommand::Configure => {
                let mut app = ConfigApp::new(self.config.clone());
                app.set_embedded(true);
                self.mode = Mode::Config(Box::new(app));
                Self::show(ctx);
            }
            TrayCommand::Launcher => {
                let mut app = LauncherApp::new(self.hooks.apps.clone());
                app.set_embedded(true);
                self.mode = Mode::Launcher(Box::new(app));
                Self::show(ctx);
            }
            TrayCommand::Info => {
                let mut app = InfoApp::new(info_text());
                app.set_embedded(true);
                self.mode = Mode::Info(Box::new(app));
                Self::show(ctx);
            }
            TrayCommand::CheckUpdates => {
                let message = (self.hooks.on_check_updates)();
                if let Some(tray) = &self.tray {
                    let _ = tray.show_message("Flameshot", &message);
                }
            }
            TrayCommand::Quit => {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
    }
}

fn info_text() -> String {
    format!(
        "Flameshot {VERSION} (Rust edition)\n\n\
         Powerful yet simple to use screenshot software.\n\n\
         Editor shortcuts: P pencil, D line, A arrow, S selection, R rectangle, \
         C circle, M marker, T text, B pixelate, Ctrl+Z undo, Ctrl+Shift+Z redo, \
         Ctrl+C copy, Ctrl+S save, Ctrl+Q/Esc exit, Space panel, G colour picker."
    )
}

impl eframe::App for DaemonApp {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let commands = self
            .tray
            .as_ref()
            .map(|tray| tray.poll_events())
            .unwrap_or_default();
        for command in commands {
            self.handle_tray_command(ctx, command);
        }
        let hotkey_captures = self
            .hotkeys
            .as_ref()
            .map(flameshot_platform::HotkeyListener::poll)
            .unwrap_or_default();
        for _cmd in hotkey_captures {
            self.handle_tray_command(ctx, TrayCommand::Capture);
        }
        if matches!(self.mode, Mode::Tray) {
            // eframe's glow integration calls window.set_visible(true)
            // after the first rendered frame, which defeats the initial
            // with_visible(false) as soon as our repaint polling makes
            // the hidden viewport render once — leaving an empty black
            // daemon window on screen. Re-assert hidden every cycle;
            // after the first frame eframe no longer forces it visible.
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
            ctx.request_repaint_after(Duration::from_millis(120));
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        match &mut self.mode {
            Mode::Tray => {}
            Mode::Editing(_)
            | Mode::Pin(_)
            | Mode::Config(_)
            | Mode::Launcher(_)
            | Mode::Info(_) => {
                let old = std::mem::replace(&mut self.mode, Mode::Tray);
                match old {
                    Mode::Editing(mut app) => {
                        app.ui(ui, frame);
                        if app.finished {
                            let outcome = app.outcome.clone();
                            if let Some(outcome) = outcome {
                                match outcome_disposition(&outcome) {
                                    OutcomeDisposition::Ignore => {}
                                    OutcomeDisposition::ExportOnly => {
                                        (self.hooks.on_outcome)(outcome);
                                    }
                                    OutcomeDisposition::ExportThenPin => {
                                        // Export save/copy work first, then pin.
                                        let image = outcome.image.clone();
                                        (self.hooks.on_outcome)(outcome);
                                        let mut pin = PinApp::new(image);
                                        pin.set_embedded(true);
                                        self.mode = Mode::Pin(Box::new(pin));
                                        // Restore windowed chrome, then show pin.
                                        Self::hide(ui.ctx());
                                        Self::show(ui.ctx());
                                        return;
                                    }
                                }
                            }
                            Self::hide(ui.ctx());
                        } else {
                            self.mode = Mode::Editing(app);
                        }
                    }
                    Mode::Pin(mut app) => {
                        app.ui(ui, frame);
                        if app.finished {
                            Self::hide(ui.ctx());
                        } else {
                            self.mode = Mode::Pin(app);
                        }
                    }
                    Mode::Config(mut app) => {
                        app.ui(ui, frame);
                        if app.is_finished() {
                            if let Some(cfg) = app.outcome.clone() {
                                self.config = cfg.clone();
                                (self.hooks.on_config)(cfg);
                            }
                            Self::hide(ui.ctx());
                        } else {
                            self.mode = Mode::Config(app);
                        }
                    }
                    Mode::Launcher(mut app) => {
                        app.ui(ui, frame);
                        if app.finished {
                            if let Some(exec) = app.outcome.clone() {
                                (self.hooks.on_launcher)(exec);
                            }
                            Self::hide(ui.ctx());
                        } else {
                            self.mode = Mode::Launcher(app);
                        }
                    }
                    Mode::Info(mut app) => {
                        app.ui(ui, frame);
                        if app.finished {
                            Self::hide(ui.ctx());
                        } else {
                            self.mode = Mode::Info(app);
                        }
                    }
                    Mode::Tray => unreachable!(),
                }
            }
        }
    }
}

/// Run the daemon (blocks until Quit). The tray is created by the caller
/// on the main thread before the event loop starts.
pub fn run_daemon(
    config: Config,
    tray: Option<Box<dyn TrayService>>,
    hotkeys: Option<flameshot_platform::HotkeyListener>,
    hooks: DaemonHooks,
) -> Result<(), String> {
    let hooks = Arc::new(hooks);
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Flameshot")
            .with_visible(false)
            .with_inner_size([980.0, 760.0]),
        ..Default::default()
    };
    let result = eframe::run_native(
        "Flameshot",
        options,
        Box::new(move |_cc| {
            Ok(Box::new(DaemonApp {
                tray,
                hotkeys,
                mode: Mode::Tray,
                hooks: Arc::clone(&hooks),
                config,
            }) as Box<dyn eframe::App>)
        }),
    );
    match result {
        Ok(()) => Ok(()),
        Err(e) => Err(format!("daemon failed: {e}")),
    }
}
