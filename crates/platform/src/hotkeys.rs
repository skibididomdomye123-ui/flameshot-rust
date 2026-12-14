//! Global hotkey registration (daemon), mirroring the original's
//! platform hotkeys:
//! - Windows: forced `PrintScreen` (the original's `GlobalShortcutFilter`
//!   `VK_SNAPSHOT`, not configurable) plus the configured
//!   `TAKE_SCREENSHOT` shortcut (default `Meta+Shift+X`);
//! - macOS: configured shortcut (default `Ctrl+Shift+X`);
//! - Linux/X11: configured shortcut when the config defines one
//!   (the original leaves Linux hotkeys to the desktop environment).
//!
//! Registration goes through the `global-hotkey` crate; this module owns
//! the manager and a forwarding thread that converts global-hotkey
//! events into [`HotkeyCommand`]s on a std channel the daemon polls.
//! The manager must be created on the thread that will run the event
//! loop (the daemon's main thread) — call [`start_hotkeys`] there,
//! before entering the GUI loop.

use crate::PlatformError;
use flameshot_core::Config;
use global_hotkey::hotkey::{Code, HotKey, Modifiers};
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};
use std::sync::mpsc::{channel, Receiver};

/// Commands emitted by global hotkeys.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HotkeyCommand {
    /// Take a screenshot (original: forced `PrtSc` / configured shortcut).
    Capture,
}

/// Parsed accelerator from a config shortcut string
/// (e.g. `Meta+Shift+x`, `Ctrl+C`). Pure and tested; conversion to a
/// `global_hotkey::HotKey` happens in [`AcceleratorSpec::to_global_hotkey`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AcceleratorSpec {
    /// Shift modifier present.
    pub shift: bool,
    /// Ctrl modifier present.
    pub control: bool,
    /// Alt modifier present.
    pub alt: bool,
    /// Meta/Win/Cmd modifier present.
    pub meta: bool,
    /// Main key token (canonical: single uppercase letter/digit, or a
    /// named key like `PrintScreen`).
    key: String,
}

impl AcceleratorSpec {
    /// Canonical main-key name (e.g. `X`, `5`, `PrintScreen`).
    #[must_use]
    pub fn key_name(&self) -> &str {
        &self.key
    }

    /// Convert to a `global-hotkey` `HotKey` via its string parser.
    #[must_use]
    pub fn to_global_hotkey(&self) -> Option<HotKey> {
        let mut mods = Modifiers::empty();
        if self.shift {
            mods |= Modifiers::SHIFT;
        }
        if self.control {
            mods |= Modifiers::CONTROL;
        }
        if self.alt {
            mods |= Modifiers::ALT;
        }
        if self.meta {
            mods |= Modifiers::META;
        }
        let code = code_for(&self.key)?;
        Some(HotKey::new(Some(mods), code))
    }
}

fn code_for(name: &str) -> Option<Code> {
    Some(match name {
        "PrintScreen" => Code::PrintScreen,
        "Return" | "Enter" => Code::Enter,
        "Escape" => Code::Escape,
        "Space" => Code::Space,
        "Tab" => Code::Tab,
        "Backspace" => Code::Backspace,
        "Delete" => Code::Delete,
        "Home" => Code::Home,
        "End" => Code::End,
        "PageUp" => Code::PageUp,
        "PageDown" => Code::PageDown,
        "ArrowLeft" | "Left" => Code::ArrowLeft,
        "ArrowRight" | "Right" => Code::ArrowRight,
        "ArrowUp" | "Up" => Code::ArrowUp,
        "ArrowDown" | "Down" => Code::ArrowDown,
        _ => {
            let mut chars = name.chars();
            let first = chars.next()?;
            if chars.next().is_some() {
                // Function keys F1..F12 are matched by the crate parser;
                // anything longer here is unsupported by this converter.
                return match name {
                    "F1" => Some(Code::F1),
                    "F2" => Some(Code::F2),
                    "F3" => Some(Code::F3),
                    "F4" => Some(Code::F4),
                    "F5" => Some(Code::F5),
                    "F6" => Some(Code::F6),
                    "F7" => Some(Code::F7),
                    "F8" => Some(Code::F8),
                    "F9" => Some(Code::F9),
                    "F10" => Some(Code::F10),
                    "F11" => Some(Code::F11),
                    "F12" => Some(Code::F12),
                    _ => None,
                };
            }
            match first {
                'A'..='Z' => match first {
                    'A' => Code::KeyA,
                    'B' => Code::KeyB,
                    'C' => Code::KeyC,
                    'D' => Code::KeyD,
                    'E' => Code::KeyE,
                    'F' => Code::KeyF,
                    'G' => Code::KeyG,
                    'H' => Code::KeyH,
                    'I' => Code::KeyI,
                    'J' => Code::KeyJ,
                    'K' => Code::KeyK,
                    'L' => Code::KeyL,
                    'M' => Code::KeyM,
                    'N' => Code::KeyN,
                    'O' => Code::KeyO,
                    'P' => Code::KeyP,
                    'Q' => Code::KeyQ,
                    'R' => Code::KeyR,
                    'S' => Code::KeyS,
                    'T' => Code::KeyT,
                    'U' => Code::KeyU,
                    'V' => Code::KeyV,
                    'W' => Code::KeyW,
                    'X' => Code::KeyX,
                    'Y' => Code::KeyY,
                    _ => Code::KeyZ,
                },
                '0'..='9' => match first {
                    '0' => Code::Digit0,
                    '1' => Code::Digit1,
                    '2' => Code::Digit2,
                    '3' => Code::Digit3,
                    '4' => Code::Digit4,
                    '5' => Code::Digit5,
                    '6' => Code::Digit6,
                    '7' => Code::Digit7,
                    '8' => Code::Digit8,
                    _ => Code::Digit9,
                },
                _ => return None,
            }
        }
    })
}

/// Parse a config shortcut string (`Meta+Shift+x`) into a spec.
/// Returns `None` for empty or unsupported strings.
#[must_use]
pub fn parse_accelerator(input: &str) -> Option<AcceleratorSpec> {
    let mut spec = AcceleratorSpec {
        shift: false,
        control: false,
        alt: false,
        meta: false,
        key: String::new(),
    };
    for token in input.split('+') {
        let token = token.trim();
        if token.is_empty() {
            continue;
        }
        match token.to_ascii_lowercase().as_str() {
            "shift" => spec.shift = true,
            "ctrl" | "control" => spec.control = true,
            "alt" | "option" => spec.alt = true,
            "meta" | "cmd" | "command" | "win" | "super" => spec.meta = true,
            other => {
                if !spec.key.is_empty() {
                    // A second non-modifier token: keep the last one,
                    // matching how editors treat stray separators.
                }
                spec.key = canonical_key(other)?;
            }
        }
    }
    if spec.key.is_empty() {
        None
    } else {
        Some(spec)
    }
}

fn canonical_key(token: &str) -> Option<String> {
    let lower = token.to_ascii_lowercase();
    let named = [
        ("printscreen", "PrintScreen"),
        ("return", "Return"),
        ("enter", "Return"),
        ("escape", "Escape"),
        ("esc", "Escape"),
        ("space", "Space"),
        ("tab", "Tab"),
        ("backspace", "Backspace"),
        ("delete", "Delete"),
        ("home", "Home"),
        ("end", "End"),
        ("pageup", "PageUp"),
        ("pagedown", "PageDown"),
        ("left", "ArrowLeft"),
        ("arrowleft", "ArrowLeft"),
        ("right", "ArrowRight"),
        ("arrowright", "ArrowRight"),
        ("up", "ArrowUp"),
        ("arrowup", "ArrowUp"),
        ("down", "ArrowDown"),
        ("arrowdown", "ArrowDown"),
    ];
    for (alias, canonical) in named {
        if lower == alias {
            return Some(canonical.to_string());
        }
    }
    let mut chars = token.chars();
    let first = chars.next()?;
    if chars.next().is_none() && first.is_ascii_alphanumeric() {
        return Some(first.to_ascii_uppercase().to_string());
    }
    if let Some(rest) = lower.strip_prefix('f') {
        if let Ok(n) = rest.parse::<u32>() {
            if (1..=12).contains(&n) {
                return Some(format!("F{n}"));
            }
        }
    }
    None
}

/// Running global-hotkey listener. Must be created on the daemon's
/// main thread (see module docs) and polled from the GUI loop.
pub struct HotkeyListener {
    receiver: Receiver<HotkeyCommand>,
    // Kept alive for its registration side effects; unregisters on drop.
    _manager: GlobalHotKeyManager,
    forward_thread: Option<std::thread::JoinHandle<()>>,
}

impl HotkeyListener {
    /// Drain pending hotkey commands.
    #[must_use]
    pub fn poll(&self) -> Vec<HotkeyCommand> {
        let mut out = Vec::new();
        while let Ok(cmd) = self.receiver.try_recv() {
            out.push(cmd);
        }
        out
    }
}

impl Drop for HotkeyListener {
    fn drop(&mut self) {
        // Dropping the manager unregisters all hotkeys (crate contract);
        // the forwarding thread exits when its send fails or the
        // process ends — it is detached on purpose and never joined.
        let _ = self.forward_thread.take();
    }
}

/// Register the configured shortcut (and Windows forced `PrintScreen`)
/// and start forwarding events. Returns an error when the platform
/// backend cannot be initialised (e.g. no X11 connection on Linux);
/// callers should treat that as "hotkeys unavailable", not fatal.
pub fn start_hotkeys(config: &Config) -> Result<HotkeyListener, PlatformError> {
    let manager = GlobalHotKeyManager::new()
        .map_err(|e| PlatformError::Io(format!("hotkey manager unavailable: {e}")))?;

    let register_spec = |spec: &AcceleratorSpec| {
        if let Some(hotkey) = spec.to_global_hotkey() {
            if let Err(e) = manager.register(hotkey) {
                eprintln!(
                    "flameshot: warning: cannot register hotkey {}: {e}",
                    spec.key_name()
                );
            }
        }
    };

    let configured = config.shortcut("TAKE_SCREENSHOT");
    if let Some(spec) = parse_accelerator(&configured) {
        register_spec(&spec);
    }
    if cfg!(windows) {
        // Forced PrintScreen, mirroring the original GlobalShortcutFilter
        // (VK_SNAPSHOT, not configurable).
        let _ = manager.register(HotKey::new(None, Code::PrintScreen));
    }

    let (tx, rx) = channel::<HotkeyCommand>();
    let forward_thread = std::thread::spawn(move || {
        let receiver = GlobalHotKeyEvent::receiver();
        while let Ok(event) = receiver.recv() {
            if event.state == HotKeyState::Pressed && tx.send(HotkeyCommand::Capture).is_err() {
                break;
            }
        }
    });
    Ok(HotkeyListener {
        receiver: rx,
        _manager: manager,
        forward_thread: Some(forward_thread),
    })
}
