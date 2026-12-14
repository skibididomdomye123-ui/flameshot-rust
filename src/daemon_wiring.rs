//! Daemon mode (`flameshot` with no arguments): tray and clipboard
//! hosting with editor/config/launcher windows on one hidden event
//! loop, mirroring `FlameshotDaemon::start()` in the original.

use crate::apps_list;
use crate::config_paths;
use crate::export::{apply_export, AppLogger, ClipboardHolder, ExtraTasks};
use flameshot_capture::system_capture;
use flameshot_core::{CaptureMode, CaptureRequest, Config};
use flameshot_gui::{run_daemon, DaemonHooks, LauncherAppEntry};
use flameshot_platform::{system_tray, Autostart, PlatformAutostart};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

struct Shared {
    config: Mutex<Config>,
    clipboard: ClipboardHolder,
    logger: AppLogger,
}

impl Shared {
    fn config(&self) -> Config {
        self.config.lock().map(|c| c.clone()).unwrap_or_default()
    }
}

/// Run the daemon until Quit from the tray menu. Returns a process exit code.
pub fn run_daemon_mode() -> i32 {
    let (config, load_error) = config_paths::load_config_status();
    if let Some(e) = &load_error {
        eprintln!("flameshot: warning: {e} (using defaults)");
    }
    let shared = Arc::new(Shared {
        config: Mutex::new(config.clone()),
        clipboard: ClipboardHolder::new(),
        logger: AppLogger::with_config(&config),
    });

    // Honour disabledTrayIcon: run the daemon without a tray icon
    // (it then has no tray Quit affordance — kill the process to stop).
    let tray = if config.disabled_tray_icon() {
        None
    } else {
        match system_tray() {
            Ok(t) => Some(t),
            Err(e) => {
                eprintln!("flameshot: cannot create tray icon: {e}");
                eprintln!("flameshot: daemon requires a tray; exiting");
                return 1;
            }
        }
    };

    let choices = apps_list::enumerate_apps();
    let mut terminal_by_exec: HashMap<String, bool> = HashMap::new();
    let mut apps: Vec<LauncherAppEntry> = Vec::with_capacity(choices.len());
    for choice in choices {
        terminal_by_exec.insert(choice.entry.exec.clone(), choice.terminal);
        apps.push(choice.entry);
    }
    let terminal_by_exec = Arc::new(terminal_by_exec);

    let outcome_shared = Arc::clone(&shared);
    let config_shared = Arc::clone(&shared);
    let launcher_shared = Arc::clone(&shared);
    let hooks = DaemonHooks {
        capture: Arc::new(move || {
            let capturer = system_capture();
            capturer
                .capture_current()
                .map(|(img, _idx)| img)
                .map_err(|e| e.to_string())
        }),
        on_outcome: Arc::new(move |outcome| {
            if outcome.cancelled {
                return;
            }
            let cfg = outcome_shared.config();
            let req = CaptureRequest::new(CaptureMode::Graphical, 0);
            let extra = ExtraTasks {
                save: outcome.save,
                copy: outcome.copy,
                pin: false, // handled as an internal window mode by the daemon app
            };
            let _ = apply_export(
                &outcome.image,
                outcome.selection,
                &req,
                extra,
                true,
                &cfg,
                &outcome_shared.clipboard,
                &outcome_shared.logger,
            );
            if outcome.open_app {
                // The daemon cannot open a second launcher window over the
                // just-finished editor in this build; save a temp image
                // and point at the tray launcher (documented partial).
                let dir = config_paths::cache_dir();
                if std::fs::create_dir_all(&dir).is_ok() {
                    let path = dir.join("open_with.png");
                    if let Ok(png) = outcome.image.to_png_bytes() {
                        let _ = std::fs::write(&path, png);
                        outcome_shared.logger.info(&format!(
                            "Capture saved for opening with another app: {} (use the tray Launcher to choose an app)",
                            path.display()
                        ));
                    }
                }
            }
        }),
        on_config: Arc::new(move |cfg| {
            if let Ok(mut guard) = config_shared.config.lock() {
                *guard = cfg.clone();
            }
            if let Err(e) = config_paths::save_config(&cfg) {
                config_shared
                    .logger
                    .error(&format!("Cannot save configuration: {e}"));
            }
            config_shared
                .logger
                .set_notifications_enabled(cfg.show_desktop_notification());
            let _ = PlatformAutostart.set_enabled(cfg.startup_launch());
        }),
        on_launcher: Arc::new(move |exec: String| {
            let terminal = terminal_by_exec.get(&exec).copied().unwrap_or(false);
            if let Err(e) = apps_list::launch_exec(&exec, terminal, None) {
                launcher_shared
                    .logger
                    .error(&format!("Cannot launch {exec}: {e}"));
            }
        }),
        apps,
    };

    match run_daemon(config, tray, hooks) {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("flameshot: {e}");
            1
        }
    }
}
