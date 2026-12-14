//! Flameshot binary: daemon (`flameshot`), capture subcommands
//! (`gui`/`full`/`screen`), `launcher`, `config` — mirroring the
//! original `main()` dispatch and exit codes.
//!
//! Documented differences from the original are collected in
//! `docs/PARITY.md` (windowed editor instead of a fullscreen overlay,
//! no single-instance mutex, no save dialog, per-monitor capture via
//! `xcap` instead of the freedesktop portal on Linux).

#![forbid(unsafe_code)]

mod apps_list;
mod config_paths;
mod daemon_wiring;
mod export;

use export::{apply_export, resolve_save_path, AppLogger, ClipboardHolder, ExtraTasks};
use flameshot_capture::{bounds as monitor_bounds, system_capture, ScreenCapture};
use flameshot_core::{
    os_args_to_strings, parse_args, request_from_command, CaptureMode, CaptureRequest, CliCommand,
    Config, ExportTask, Region,
};
use flameshot_pixels::ImageBuffer;
use flameshot_platform::{acquire_instance, Autostart, PlatformAutostart};
use std::io::{Read, Write};
use std::process::{Command, Stdio};
use std::time::Duration;

const E_GENERAL: i32 = 1;
const E_ABORTED: i32 = 2;

fn main() {
    // args_os + checked conversion: never panic on non-UTF-8 argv.
    let args = match os_args_to_strings(std::env::args_os().skip(1)) {
        Ok(a) => a,
        Err(e) => {
            eprintln!("flameshot: error: {}", e.message);
            std::process::exit(1);
        }
    };
    std::process::exit(run(args));
}

fn run(args: Vec<String>) -> i32 {
    // Internal: pin display subprocess (spawned by the exporter so a pin
    // survives this short-lived CLI process, like daemon hosting did).
    if args.len() == 1 && args[0] == "--pin-stdin" {
        let mut bytes = Vec::new();
        if std::io::stdin().read_to_end(&mut bytes).is_err() {
            return E_GENERAL;
        }
        return match ImageBuffer::from_png_bytes(&bytes) {
            Ok(img) => match flameshot_gui::run_pin_window(img) {
                Ok(()) => 0,
                Err(e) => {
                    eprintln!("flameshot: {e}");
                    E_GENERAL
                }
            },
            Err(e) => {
                eprintln!("flameshot: cannot decode pinned image: {e}");
                E_GENERAL
            }
        };
    }

    if args.is_empty() {
        return daemon_wiring::run_daemon_mode();
    }

    let (config, load_error) = config_paths::load_config_status();
    let logger = AppLogger::with_config(&config);
    let clipboard = ClipboardHolder::new();

    let cmd = match parse_args(&args) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("flameshot: error: {}", e.message);
            eprintln!("See flameshot --help.");
            return E_GENERAL;
        }
    };

    match cmd {
        CliCommand::Help(text) => {
            print!("{text}");
            0
        }
        CliCommand::Version(v) => {
            println!("{v}");
            0
        }
        CliCommand::Config(cfg_args) => run_config(cfg_args, config, load_error, &logger),
        CliCommand::Launcher => run_launcher_cli(&logger),
        CliCommand::Gui(_) | CliCommand::Full(_) | CliCommand::Screen(_) => {
            run_capture(&cmd, &config, &clipboard, &logger)
        }
    }
}

fn run_config(
    cfg_args: flameshot_core::ConfigArgs,
    mut config: Config,
    load_error: Option<String>,
    logger: &AppLogger,
) -> i32 {
    if let Some(e) = &load_error {
        if cfg_args.check {
            eprintln!("flameshot: error: {e}");
            return E_GENERAL;
        }
        eprintln!("flameshot: warning: {e} (using defaults)");
    }
    if cfg_args.check {
        let issues = config.validate();
        if issues.is_empty() {
            println!("No errors detected.\n");
            return 0;
        }
        for issue in &issues {
            eprintln!("flameshot: error: {}: {}", issue.key, issue.message);
        }
        return E_GENERAL;
    }

    let any_flag = cfg_args.autostart.is_some()
        || cfg_args.notifications.is_some()
        || cfg_args.filename_pattern.is_some()
        || cfg_args.tray_icon.is_some()
        || cfg_args.show_help.is_some()
        || cfg_args.main_color.is_some()
        || cfg_args.contrast_color.is_some();

    if !any_flag {
        return match flameshot_gui::run_config_window(config.clone()) {
            Ok(Some(saved)) => {
                apply_autostart(&saved, logger);
                match config_paths::save_config(&saved) {
                    Ok(()) => 0,
                    Err(e) => {
                        logger.error(&format!("Cannot save configuration: {e}"));
                        E_GENERAL
                    }
                }
            }
            Ok(None) => 0,
            Err(e) => {
                logger.error(&e);
                E_GENERAL
            }
        };
    }

    if let Some(v) = cfg_args.autostart {
        config.set_general("startupLaunch", v.to_string());
        apply_autostart(&config, logger);
    }
    if let Some(v) = cfg_args.notifications {
        config.set_general("showDesktopNotification", v.to_string());
    }
    if let Some(pattern) = &cfg_args.filename_pattern {
        config.set_general("filenamePattern", pattern.clone());
        let example =
            flameshot_core::expand_filename_pattern(pattern, flameshot_core::DateTimeParts::now());
        print!("The new pattern is '{pattern}'\nParsed pattern example: {example}\n");
    }
    if let Some(enabled) = cfg_args.tray_icon {
        config.set_general("disabledTrayIcon", (!enabled).to_string());
    }
    if let Some(v) = cfg_args.show_help {
        config.set_general("showHelp", v.to_string());
    }
    if let Some(color) = &cfg_args.main_color {
        if let Some(rgb) = flameshot_core::parse_color(color) {
            config.set_general("uiColor", rgb.to_hex());
        }
    }
    if let Some(color) = &cfg_args.contrast_color {
        if let Some(rgb) = flameshot_core::parse_color(color) {
            config.set_general("contrastUiColor", rgb.to_hex());
        }
    }
    match config_paths::save_config(&config) {
        Ok(()) => 0,
        Err(e) => {
            logger.error(&format!("Cannot save configuration: {e}"));
            E_GENERAL
        }
    }
}

fn apply_autostart(config: &Config, logger: &AppLogger) {
    if let Err(e) = PlatformAutostart.set_enabled(config.startup_launch()) {
        logger.error(&format!("Cannot change startup launch setting: {e}"));
    }
}

fn run_launcher_cli(logger: &AppLogger) -> i32 {
    let choices = apps_list::enumerate_apps();
    let entries: Vec<_> = choices.iter().map(|c| c.entry.clone()).collect();
    match flameshot_gui::run_launcher_window(entries) {
        Ok(Some(exec)) => {
            let terminal = choices
                .iter()
                .find(|c| c.entry.exec == exec)
                .map(|c| c.terminal)
                .unwrap_or(false);
            match apps_list::launch_exec(&exec, terminal, None) {
                Ok(()) => 0,
                Err(e) => {
                    logger.error(&e);
                    E_GENERAL
                }
            }
        }
        Ok(None) => 0,
        Err(e) => {
            logger.error(&e);
            E_GENERAL
        }
    }
}

/// Mapping between desktop-logical coordinates and a captured image's
/// pixel coordinates (origin + per-axis scale).
#[derive(Debug, Clone, Copy)]
struct ScaleMap {
    origin_x: i32,
    origin_y: i32,
    scale_x: f64,
    scale_y: f64,
}

impl ScaleMap {
    fn logical_to_image(&self, region: Region) -> Region {
        Region {
            x: (((region.x - self.origin_x) as f64) * self.scale_x).round() as i32,
            y: (((region.y - self.origin_y) as f64) * self.scale_y).round() as i32,
            width: (((region.width as f64) * self.scale_x).round() as i32).max(1),
            height: (((region.height as f64) * self.scale_y).round() as i32).max(1),
        }
        .normalized()
    }

    fn image_to_logical(&self, region: Region) -> Region {
        Region {
            x: self.origin_x
                + ((region.x as f64) / self.scale_x.max(f64::MIN_POSITIVE)).round() as i32,
            y: self.origin_y
                + ((region.y as f64) / self.scale_y.max(f64::MIN_POSITIVE)).round() as i32,
            width: (((region.width as f64) / self.scale_x.max(f64::MIN_POSITIVE)).round() as i32)
                .max(1),
            height: (((region.height as f64) / self.scale_y.max(f64::MIN_POSITIVE)).round() as i32)
                .max(1),
        }
    }
}

fn sleep_delay(request: &CaptureRequest) {
    if request.delay_ms() > 0 {
        std::thread::sleep(Duration::from_millis(u64::from(request.delay_ms())));
    }
}

fn crop_initial_region(image: &ImageBuffer, map: ScaleMap, logical: Region) -> Option<Region> {
    if !logical.is_concrete() {
        return None;
    }
    let local = Region {
        x: logical.x - map.origin_x,
        y: logical.y - map.origin_y,
        width: logical.width,
        height: logical.height,
    };
    let img_region = map.logical_to_image(Region {
        x: local.x + map.origin_x,
        y: local.y + map.origin_y,
        width: local.width,
        height: local.height,
    });
    let bounds = Region {
        x: 0,
        y: 0,
        width: image.width() as i32,
        height: image.height() as i32,
    };
    let clipped = img_region.intersected(bounds);
    (!clipped.is_empty()).then_some(clipped)
}

fn spawn_pin(image: &ImageBuffer) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let png = image.to_png_bytes().map_err(|e| e.to_string())?;
    let mut child = Command::new(exe)
        .arg("--pin-stdin")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("cannot start pin window: {e}"))?;
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(&png);
    }
    Ok(())
}

fn resolve_last_region(
    request: &CaptureRequest,
    cmd: &CliCommand,
    config: &Config,
) -> Option<Region> {
    let wants_last = matches!(cmd, CliCommand::Gui(g) if g.use_last_region);
    // Original: saveLastRegion=true also auto-applies the cached region
    // in GUI mode when no explicit region was given (flameshot.cpp).
    if (wants_last || config.save_last_region()) && request.initial_selection().is_none() {
        return config_paths::load_last_region();
    }
    None
}

fn run_capture(
    cmd: &CliCommand,
    config: &Config,
    clipboard: &ClipboardHolder,
    logger: &AppLogger,
) -> i32 {
    let request = match request_from_command(cmd) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("flameshot: error: {}", e.message);
            return E_GENERAL;
        }
    };
    sleep_delay(&request);
    let capturer = system_capture();

    match request.mode() {
        CaptureMode::Fullscreen => {
            let image = match capturer.capture_full() {
                Ok(i) => i,
                Err(e) => {
                    logger.error(&format!("Unable to capture screen: {e}"));
                    return E_GENERAL;
                }
            };
            let result = apply_export(
                &image,
                Region::default(),
                &request,
                ExtraTasks::default(),
                false,
                config,
                clipboard,
                logger,
                false,
            );
            finish_with_pin(result, logger)
        }
        CaptureMode::Screen => {
            let monitors = match capturer.monitors() {
                Ok(m) => m,
                Err(e) => {
                    logger.error(&format!("Unable to capture screen: {e}"));
                    return E_GENERAL;
                }
            };
            let (mut image, index) = if request.screen_number() < 0 {
                match capturer.capture_current() {
                    Ok(pair) => pair,
                    Err(e) => {
                        logger.error(&format!("Unable to capture screen: {e}"));
                        return E_GENERAL;
                    }
                }
            } else {
                let idx = request.screen_number() as usize;
                match capturer.capture_monitor(idx) {
                    Ok(img) => (img, idx),
                    Err(e) => {
                        logger.error(&format!("{e}"));
                        return E_GENERAL;
                    }
                }
            };
            let Some(monitor) = monitors.get(index) else {
                logger.error("Requested screen exceeds screen count");
                return E_GENERAL;
            };
            let map = ScaleMap {
                origin_x: monitor.geometry.x,
                origin_y: monitor.geometry.y,
                scale_x: monitor.scale_factor.max(0.01),
                scale_y: monitor.scale_factor.max(0.01),
            };
            let mut selection = monitor.geometry;
            if let Some(region) = request.initial_selection() {
                if let Some(local) = crop_initial_region(&image, map, region) {
                    selection = region.normalized();
                    if let Some(cropped) = image.crop(local.x, local.y, local.width, local.height) {
                        image = cropped;
                    }
                }
            }
            let result = apply_export(
                &image,
                selection,
                &request,
                ExtraTasks::default(),
                false,
                config,
                clipboard,
                logger,
                false,
            );
            finish_with_pin(result, logger)
        }
        CaptureMode::Graphical => {
            run_gui_capture(cmd, &request, capturer.as_ref(), config, clipboard, logger)
        }
    }
}

fn finish_with_pin(result: export::ExportResult, logger: &AppLogger) -> i32 {
    if let Some(pin) = &result.pin_image {
        if let Err(e) = spawn_pin(pin) {
            logger.error(&format!("Cannot pin screenshot: {e}"));
        } else {
            logger.info("Screenshot pinned to screen");
        }
    }
    0
}

fn run_gui_capture(
    cmd: &CliCommand,
    request: &CaptureRequest,
    capturer: &dyn ScreenCapture,
    config: &Config,
    clipboard: &ClipboardHolder,
    logger: &AppLogger,
) -> i32 {
    // Single-instance GUI guard (original QSharedMemory mutex), unless
    // the user opted into multiple GUI instances.
    let _instance_guard = if !config.allow_multiple_gui_instances() {
        match acquire_instance("gui") {
            Ok(g) => Some(g),
            Err(e) => {
                logger.error(&e);
                return E_GENERAL;
            }
        }
    } else {
        None
    };
    let (image, map) = match gui_capture_image(request, capturer) {
        Ok(pair) => pair,
        Err(e) => {
            logger.error(&format!("Unable to capture screen: {e}"));
            return E_GENERAL;
        }
    };

    // `--region all` selects the whole captured image; `screen<N>` is
    // handled by capturing that monitor in gui_capture_image below.
    let mut initial = match request.initial_selection() {
        Some(r) if r.is_all() => Some(Region {
            x: 0,
            y: 0,
            width: image.width() as i32,
            height: image.height() as i32,
        }),
        Some(r) => crop_initial_region(&image, map, r),
        None => None,
    };
    if initial.is_none() {
        if let Some(last) = resolve_last_region(request, cmd, config) {
            // Stored last region is in image coordinates of the previous
            // capture (see config_paths docs); reuse when it fits.
            if last.width > 0
                && last.height > 0
                && last.x >= 0
                && last.y >= 0
                && last.x + last.width <= image.width() as i32
                && last.y + last.height <= image.height() as i32
            {
                initial = Some(last);
            }
        }
    }

    let accept_on_select = request.tasks().contains(ExportTask::ACCEPT_ON_SELECT);
    let outcome = match flameshot_gui::run_editor(image, config.clone(), initial, accept_on_select)
    {
        Ok(Some(o)) => o,
        Ok(None) => {
            logger.error("Screenshot aborted.");
            return E_ABORTED;
        }
        Err(e) => {
            logger.error(&e);
            return E_GENERAL;
        }
    };

    if outcome.cancelled {
        logger.error("Screenshot aborted.");
        return E_ABORTED;
    }

    if config.save_last_region() {
        config_paths::store_last_region(outcome.selection);
    }

    let mut extra = ExtraTasks {
        save: outcome.save,
        copy: outcome.copy,
        pin: outcome.pin,
        upload: outcome.upload,
    };
    if !request.has_any_output() && !extra.save && !extra.copy && !extra.pin && !extra.upload {
        extra.save = true;
    }

    // Upload confirmation (original ImgUploadDialog gate).
    let mut upload_confirmed = config.upload_without_confirmation();
    if extra.upload && !upload_confirmed {
        if flameshot_gui::run_confirm_window("Upload this screenshot to Imgur?") {
            upload_confirmed = true;
        } else {
            extra.upload = false;
        }
    }

    // Native save dialog when saving without a fixed path/destination
    // (original saveToFilesystemGUI behaviour).
    let mut effective = request.clone();
    let wants_save = effective.tasks().contains(ExportTask::SAVE) || extra.save;
    if wants_save && effective.save_path().is_none() && !config.save_path_fixed() {
        let initial = resolve_save_path(None, config);
        match flameshot_gui::run_save_dialog(std::path::Path::new(&initial)) {
            Some(chosen) => {
                effective.add_save_task(Some(chosen.to_string_lossy().into_owned()));
            }
            None => {
                effective.remove_task(ExportTask::SAVE);
                extra.save = false;
            }
        }
    }

    let logical_selection = map.image_to_logical(outcome.selection);
    let result = apply_export(
        &outcome.image,
        logical_selection,
        &effective,
        extra,
        true,
        config,
        clipboard,
        logger,
        upload_confirmed,
    );

    if outcome.open_app {
        return open_with_app_flow(&outcome.image, logger);
    }
    finish_with_pin(result, logger)
}

fn gui_capture_image(
    request: &CaptureRequest,
    capturer: &dyn ScreenCapture,
) -> Result<(ImageBuffer, ScaleMap), String> {
    let monitors = capturer.monitors().map_err(|e| e.to_string())?;
    // `--region screen<N>` in GUI mode captures that monitor (the
    // `screen` subcommand rejects this form; GUI accepts it like the
    // original Region handler does).
    let region_monitor = request
        .initial_selection()
        .and_then(|r| r.screen_index())
        .map(|i| i as i32);
    if let Some(index) = request.selected_monitor().or(region_monitor) {
        let idx = index.max(0) as usize;
        let monitor = monitors
            .get(idx)
            .ok_or_else(|| "Requested screen exceeds screen count".to_string())?;
        let img = capturer.capture_monitor(idx).map_err(|e| e.to_string())?;
        return Ok((
            img,
            ScaleMap {
                origin_x: monitor.geometry.x,
                origin_y: monitor.geometry.y,
                scale_x: monitor.scale_factor.max(0.01),
                scale_y: monitor.scale_factor.max(0.01),
            },
        ));
    }
    if request.mode() == CaptureMode::Graphical && request.screen_number() >= 0 {
        let idx = request.screen_number() as usize;
        let monitor = monitors
            .get(idx)
            .ok_or_else(|| "Requested screen exceeds screen count".to_string())?;
        let img = capturer.capture_monitor(idx).map_err(|e| e.to_string())?;
        return Ok((
            img,
            ScaleMap {
                origin_x: monitor.geometry.x,
                origin_y: monitor.geometry.y,
                scale_x: monitor.scale_factor.max(0.01),
                scale_y: monitor.scale_factor.max(0.01),
            },
        ));
    }
    let (min_x, min_y, total_w, total_h) = monitor_bounds(&monitors);
    let img = capturer.capture_full().map_err(|e| e.to_string())?;
    let scale_x = if total_w > 0 {
        img.width() as f64 / total_w as f64
    } else {
        1.0
    };
    let scale_y = if total_h > 0 {
        img.height() as f64 / total_h as f64
    } else {
        1.0
    };
    Ok((
        img,
        ScaleMap {
            origin_x: min_x,
            origin_y: min_y,
            scale_x,
            scale_y,
        },
    ))
}

fn open_with_app_flow(image: &ImageBuffer, logger: &AppLogger) -> i32 {
    let dir = config_paths::cache_dir();
    if std::fs::create_dir_all(&dir).is_err() {
        logger.error("Cannot create cache directory for launcher image");
        return E_GENERAL;
    }
    let path = dir.join("open_with.png");
    let Ok(png) = image.to_png_bytes() else {
        logger.error("Cannot encode capture for launcher");
        return E_GENERAL;
    };
    if std::fs::write(&path, png).is_err() {
        logger.error("Cannot write capture for launcher");
        return E_GENERAL;
    }
    let choices = apps_list::enumerate_apps();
    let entries: Vec<_> = choices.iter().map(|c| c.entry.clone()).collect();
    match flameshot_gui::run_launcher_window(entries) {
        Ok(Some(exec)) => {
            let terminal = choices
                .iter()
                .find(|c| c.entry.exec == exec)
                .map(|c| c.terminal)
                .unwrap_or(false);
            match apps_list::launch_exec(&exec, terminal, Some(&path.to_string_lossy())) {
                Ok(()) => 0,
                Err(e) => {
                    logger.error(&e);
                    E_GENERAL
                }
            }
        }
        Ok(None) => 0,
        Err(e) => {
            logger.error(&e);
            E_GENERAL
        }
    }
}
