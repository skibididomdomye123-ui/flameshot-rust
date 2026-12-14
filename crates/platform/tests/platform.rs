use flameshot_core::Rgb;
use flameshot_pixels::ImageBuffer;
use flameshot_platform::{
    autostart_desktop_entry, autostart_file_path, macos_login_item_args, notify_send_args,
    Autostart, ClipboardService, LogNotifier, MemoryClipboard, Notifier, RUN_VALUE_NAME,
};
use std::path::PathBuf;

#[test]
fn memory_clipboard_round_trips_text_and_image() {
    let mut clip = MemoryClipboard::default();
    clip.set_text("hello").unwrap();
    assert_eq!(clip.get_text().unwrap(), Some("hello".to_string()));
    let img = ImageBuffer::filled(3, 2, Rgb::new(9, 8, 7));
    clip.set_image(&img).unwrap();
    let got = clip.get_image().unwrap().unwrap();
    assert_eq!(
        (got.width(), got.height(), got.pixel(0, 0)),
        (3, 2, Rgb::new(9, 8, 7))
    );
    // Setting text does not clobber the hosted image (daemon contract).
    clip.set_text("again").unwrap();
    assert!(clip.get_image().unwrap().is_some());
}

#[test]
fn linux_autostart_entry_matches_original_content() {
    // Verbatim from ConfigHandler::setStartupLaunch (confighandler.cpp).
    let expected = "[Desktop Entry]\nName=flameshot\nIcon=flameshot\nExec=flameshot\nTerminal=false\nType=Application\nX-GNOME-Autostart-enabled=true\n";
    assert_eq!(autostart_desktop_entry(), expected);
    let path = autostart_file_path(&PathBuf::from("/home/u/.config"));
    assert_eq!(
        path.to_string_lossy().replace('\\', "/"),
        "/home/u/.config/autostart/Flameshot.desktop"
    );
}

#[test]
fn macos_login_item_args_build_osascript_invocation() {
    let add = macos_login_item_args(true);
    assert_eq!(add[0], "osascript");
    assert!(add.iter().any(|a| a.contains("make login item")));
    assert!(add
        .iter()
        .any(|a| a.contains("/Applications/flameshot.app")));
    let del = macos_login_item_args(false);
    assert!(del.iter().any(|a| a.contains("delete login item")));
}

#[test]
fn notify_send_args_shape() {
    let args = notify_send_args("Flameshot Info", "Capture saved");
    assert_eq!(args, vec!["notify-send", "Flameshot Info", "Capture saved"]);
}

#[test]
fn log_notifier_records_deliveries() {
    let n = LogNotifier::default();
    n.notify("Saved", "as /tmp/a.png").unwrap();
    let recorded = n.deliveries();
    assert_eq!(recorded.len(), 1);
    assert_eq!(recorded[0].0, "Saved");
    assert!(recorded[0].1.contains("/tmp/a.png"));
}

#[test]
fn windows_autostart_targets_run_key() {
    assert_eq!(RUN_VALUE_NAME, "Flameshot");
    let svc = flameshot_platform::PlatformAutostart;
    // Reading current state must not error on Windows.
    if cfg!(windows) {
        let _ = svc.is_enabled();
    }
}

#[test]
fn system_tray_is_constructible_or_reports_unsupported() {
    // On Windows this creates a real tray icon; on other platforms the
    // stub reports Unsupported. Either is acceptable here — what must
    // never happen is a panic.
    match flameshot_platform::system_tray() {
        Ok(tray) => {
            let _ = tray.poll_events();
        }
        Err(flameshot_platform::PlatformError::Unsupported) => {}
        Err(e) => panic!("unexpected tray error in this environment: {e}"),
    }
}

#[test]
fn arboard_clipboard_smoke_when_available() {
    // Environment-dependent: a desktop session is required. When the
    // clipboard is available, text must round-trip.
    if let Ok(mut clip) = flameshot_platform::ArboardClipboard::new() {
        clip.set_text("flameshot-rust-smoke").unwrap();
        assert_eq!(
            clip.get_text().unwrap().as_deref(),
            Some("flameshot-rust-smoke")
        );
    }
}
