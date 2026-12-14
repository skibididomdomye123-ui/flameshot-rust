//! System tray integration, mirroring `TrayIcon`
//! (`src/widgets/trayicon.cpp`): left-click starts a capture; the context
//! menu offers Take Screenshot / Launcher / Configure / Info / Check for
//! updates / Quit.
//!
//! Real tray support uses the `tray-icon` crate on Windows and macOS. On
//! other platforms (where the crate would need GTK/AppIndicator system
//! libraries) the factory returns [`PlatformError::Unsupported`] — see
//! `docs/PARITY.md`. Tray balloon notifications are not exposed by the
//! crate; [`TrayService::show_message`] updates the tooltip instead.

// TrayCommand is only used by the Windows/macOS real-tray impl below.
#[allow(unused_imports)]
use crate::{PlatformError, TrayCommand, TrayService};

/// Build the platform tray icon with the standard menu.
#[cfg(any(windows, target_os = "macos"))]
pub fn create_tray() -> Result<Box<dyn TrayService>, PlatformError> {
    Ok(Box::new(RealTray::new()?))
}

/// Build the platform tray icon, or report unsupported.
#[cfg(not(any(windows, target_os = "macos")))]
pub fn create_tray() -> Result<Box<dyn TrayService>, PlatformError> {
    Err(PlatformError::Unsupported)
}

#[cfg(any(windows, target_os = "macos"))]
struct RealTray {
    tray: tray_icon::TrayIcon,
    ids: Vec<(tray_icon::menu::MenuId, TrayCommand)>,
    last_message: std::sync::Mutex<Option<String>>,
}

#[cfg(any(windows, target_os = "macos"))]
impl RealTray {
    fn new() -> Result<Self, PlatformError> {
        use tray_icon::menu::{Menu, MenuItem};
        let menu = Menu::new();
        let mut ids = Vec::new();
        let items: [(&str, TrayCommand); 6] = [
            ("Take Screenshot", TrayCommand::Capture),
            ("Open Launcher", TrayCommand::Launcher),
            ("Configure", TrayCommand::Configure),
            ("Info", TrayCommand::Info),
            ("Check for Updates", TrayCommand::CheckUpdates),
            ("Quit", TrayCommand::Quit),
        ];
        for (label, cmd) in items {
            let item = MenuItem::new(label, true, None);
            ids.push((item.id().clone(), cmd));
            menu.append(&item)
                .map_err(|e| PlatformError::Tray(e.to_string()))?;
        }
        let icon = make_icon()?;
        let tray = tray_icon::TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_icon(icon)
            .with_tooltip("Flameshot")
            .build()
            .map_err(|e| PlatformError::Tray(e.to_string()))?;
        Ok(Self {
            tray,
            ids,
            last_message: std::sync::Mutex::new(None),
        })
    }
}

#[cfg(any(windows, target_os = "macos"))]
fn make_icon() -> Result<tray_icon::Icon, PlatformError> {
    use flameshot_core::Rgb;
    use flameshot_pixels::ImageBuffer;
    let mut img = ImageBuffer::filled(32, 32, Rgb::new(116, 0, 150));
    img.draw_text(11, 8, "F", Rgb::new(255, 255, 255), 3);
    tray_icon::Icon::from_rgba(img.to_rgba_bytes(), 32, 32)
        .map_err(|e| PlatformError::Tray(format!("bad tray icon: {e}")))
}

#[cfg(any(windows, target_os = "macos"))]
impl TrayService for RealTray {
    fn poll_events(&self) -> Vec<TrayCommand> {
        use tray_icon::menu::MenuEvent;
        let mut out = Vec::new();
        while let Ok(event) = MenuEvent::receiver().try_recv() {
            if let Some((_, cmd)) = self.ids.iter().find(|(item_id, _)| item_id == event.id()) {
                out.push(*cmd);
            }
        }
        while let Ok(event) = tray_icon::TrayIconEvent::receiver().try_recv() {
            if let tray_icon::TrayIconEvent::Click {
                button: tray_icon::MouseButton::Left,
                button_state: tray_icon::MouseButtonState::Down,
                ..
            } = event
            {
                out.push(TrayCommand::Capture);
            }
        }
        out
    }

    fn show_message(&self, title: &str, text: &str) -> Result<(), PlatformError> {
        if let Ok(mut slot) = self.last_message.lock() {
            *slot = Some(format!("{title}: {text}"));
        }
        self.tray
            .set_tooltip(Some(format!("Flameshot — {title}: {text}")))
            .map_err(|e| PlatformError::Tray(e.to_string()))
    }

    fn set_visible(&self, visible: bool) -> Result<(), PlatformError> {
        self.tray
            .set_visible(visible)
            .map_err(|e| PlatformError::Tray(e.to_string()))
    }
}
