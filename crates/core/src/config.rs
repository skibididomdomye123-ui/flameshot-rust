//! Configuration storage and schema, mirroring `ConfigHandler`
//! (`src/utils/confighandler.{h,cpp}`) and the `ValueHandler` hierarchy
//! (`src/utils/valuehandler.{h,cpp}`).
//!
//! The original stores settings with `QSettings` in INI format under the
//! `General` and `Shortcuts` groups. This module implements the same file
//! shape with the standard library only:
//! - missing or invalid values fall back to the schema default, exactly
//!   like `ValueHandler::value()`;
//! - unknown keys and invalid values are reported by [`Config::validate`]
//!   (the original shows a resolver dialog; the Rust binary prints them);
//! - `buttons` is stored as comma-separated tool IDs in the Rust file
//!   format. The original stores a binary `QVariant` (`@Variant(...)`)
//!   which is *not* decoded here — such a value validates as an issue and
//!   the default button list is used (documented in `docs/PARITY.md`).

use crate::color::{parse_color, Rgb};
use crate::tool::ToolType;
use std::collections::BTreeMap;
use std::path::Path;

/// One validation problem found in the configuration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigIssue {
    /// Configuration key (or shortcut sequence) at fault.
    pub key: String,
    /// Human-readable explanation.
    pub message: String,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Spec {
    Bool(bool),
    Int { min: i32, max: i32, def: i32 },
    LowerInt { min: i32, def: i32 },
    Str(&'static str),
    Colour(Rgb),
    UserColours,
    Buttons,
    FilenamePattern,
    SaveExtension,
    ExistingDir,
}

// Table-driven mapping: many keys share a spec body by design.
#[allow(clippy::match_same_arms)]
fn spec_for(key: &str) -> Option<Spec> {
    use Spec as S;
    Some(match key {
        "showHelp" => S::Bool(true),
        "showSidePanelButton" => S::Bool(true),
        "showDesktopNotification" => S::Bool(true),
        "showAbortNotification" => S::Bool(true),
        "disabledTrayIcon" => S::Bool(false),
        "historyConfirmationToDelete" => S::Bool(true),
        "checkForUpdates" => S::Bool(true),
        "allowMultipleGuiInstances" => S::Bool(false),
        "showMagnifier" => S::Bool(false),
        "squareMagnifier" => S::Bool(false),
        "autoCloseIdleDaemon" => S::Bool(false),
        "startupLaunch" => S::Bool(false),
        "showStartupLaunchMessage" => S::Bool(true),
        "showQuitPrompt" => S::Bool(false),
        "copyURLAfterUpload" => S::Bool(true),
        "copyPathAfterSave" => S::Bool(false),
        "antialiasingPinZoom" => S::Bool(true),
        "useJpgForClipboard" => S::Bool(false),
        "uploadWithoutConfirmation" => S::Bool(false),
        "saveAfterCopy" => S::Bool(false),
        "savePathFixed" => S::Bool(false),
        "saveLastRegion" => S::Bool(false),
        "drawCircleCounterOutline" => S::Bool(true),
        "keepOpenAppLauncher" => S::Bool(false),
        "predefinedColorPaletteLarge" => S::Bool(false),
        "copyOnDoubleClick" => S::Bool(false),
        "reverseArrow" => S::Bool(false),
        "ignorePrntScrForcesSnipping" => S::Bool(false),
        "insecurePixelate" => S::Bool(false),
        "captureActiveMonitor" => S::Bool(false),
        "useX11LegacyScreenshot" => S::Bool(false),
        "useNativeFullscreen" => S::Bool(false),
        "contrastOpacity" => S::Int {
            min: 0,
            max: 255,
            def: 190,
        },
        "undoLimit" => S::Int {
            min: 0,
            max: 999,
            def: 100,
        },
        "jpegQuality" => S::Int {
            min: 0,
            max: 100,
            def: 75,
        },
        "arrowStyle" => S::Int {
            min: 0,
            max: 1,
            def: 0,
        },
        "showSelectionGeometry" => S::Int {
            min: 0,
            max: 5,
            def: 4,
        },
        "uploadHistoryMax" => S::LowerInt { min: 0, def: 25 },
        "drawThickness" => S::LowerInt { min: 1, def: 3 },
        "drawFontSize" => S::LowerInt { min: 1, def: 8 },
        "drawCircleCounterSize" => S::LowerInt { min: 1, def: 1 },
        "drawPixelateSize" => S::LowerInt { min: 1, def: 2 },
        "drawRectangleSize" => S::LowerInt { min: 1, def: 1 },
        "drawMarkerSize" => S::LowerInt { min: 1, def: 5 },
        "showSelectionGeometryHideTime" => S::LowerInt { min: 0, def: 3000 },
        "uiLanguage" => S::Str("auto"),
        "fontFamily" => S::Str(""),
        "uploadClientSecret" => S::Str("313baf0c7b4d3ff"),
        "ignoreUpdateToVersion" => S::Str(""),
        "savePath" => S::ExistingDir,
        "uiColor" => S::Colour(Rgb::new(116, 0, 150)),
        "contrastUiColor" => S::Colour(Rgb::new(39, 0, 50)),
        "drawColor" => S::Colour(Rgb::new(255, 0, 0)),
        "userColors" => S::UserColours,
        "buttons" => S::Buttons,
        "filenamePattern" => S::FilenamePattern,
        "saveAsFileExtension" => S::SaveExtension,
        _ => return None,
    })
}

/// Default filename pattern (`ConfigHandler::filenamePatternDefault`).
pub const DEFAULT_FILENAME_PATTERN: &str = "%F_%H-%M";

/// Image extensions the saver accepts in `saveAsFileExtension`
/// (subset of Qt's supported formats that the encoder implements).
const KNOWN_EXTENSIONS: &[&str] = &[
    "png", "jpg", "jpeg", "bmp", "gif", "webp", "tif", "tiff", "pbm", "pgm", "ppm", "xbm", "xpm",
];

/// Default user-colour palette (small): the palette shipped in
/// `flameshot.example.ini`, first entry being the custom-picker slot
/// represented here as `None`.
fn default_user_colours() -> Vec<Option<(u8, u8, u8)>> {
    let hexes = [
        "800000", "ff0000", "ffff00", "00ff00", "008000", "00ffff", "0000ff", "ff00ff", "800080",
    ];
    let mut out = vec![None];
    for h in &hexes {
        out.push(parse_color(&format!("#{h}")).map(|c| (c.r, c.g, c.b)));
    }
    out
}

/// Parsed `flameshot.ini` (General + Shortcuts groups).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Config {
    general: BTreeMap<String, String>,
    shortcuts: BTreeMap<String, String>,
}

impl Config {
    /// Empty configuration: every getter returns its schema default.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Parse INI text. Lenient by design (like `QSettings`): unknown keys
    /// are kept so [`Self::validate`] can report them.
    #[must_use]
    pub fn parse_ini(text: &str) -> Self {
        let mut cfg = Self::default();
        let mut section = "";
        for raw in text.lines() {
            let line = raw.trim();
            if line.is_empty() || line.starts_with(';') || line.starts_with('#') {
                continue;
            }
            if line.starts_with('[') && line.ends_with(']') {
                section = &line[1..line.len() - 1];
                continue;
            }
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            let key = key.trim().to_string();
            let value = unquote(value.trim()).to_string();
            if section.trim().eq_ignore_ascii_case("Shortcuts") {
                cfg.shortcuts.insert(key, value);
            } else {
                cfg.general.insert(key, value);
            }
        }
        cfg
    }

    /// Serialise back to INI text with `General` then `Shortcuts` groups.
    #[must_use]
    pub fn to_ini(&self) -> String {
        let mut out = String::from("[General]\n");
        for (k, v) in &self.general {
            out.push_str(&format!("{k}={}\n", quote(v)));
        }
        out.push_str("\n[Shortcuts]\n");
        for (k, v) in &self.shortcuts {
            out.push_str(&format!("{k}={}\n", quote(v)));
        }
        out
    }

    /// Raw stored General value, if present.
    pub fn get(&self, key: &str) -> Option<&str> {
        self.general.get(key).map(String::as_str)
    }

    /// Store a General value.
    pub fn set_general(&mut self, key: &str, value: impl Into<String>) {
        self.general.insert(key.to_string(), value.into());
    }

    /// Remove a General value (reverts to the schema default).
    pub fn remove(&mut self, key: &str) {
        self.general.remove(key);
    }

    /// Store a shortcut sequence for a named action.
    pub fn set_shortcut(&mut self, name: &str, sequence: impl Into<String>) {
        self.shortcuts.insert(name.to_string(), sequence.into());
    }

    /// Shortcut sequence for an action: stored value, else the original
    /// default, else empty (unassigned).
    #[must_use]
    pub fn shortcut(&self, name: &str) -> String {
        if let Some(v) = self.shortcuts.get(name) {
            return v.clone();
        }
        default_shortcuts()
            .into_iter()
            .find(|(n, _)| *n == name)
            .map(|(_, d)| d.to_string())
            .unwrap_or_default()
    }

    fn bool_value(&self, key: &str) -> bool {
        let def = match spec_for(key) {
            Some(Spec::Bool(b)) => b,
            _ => false,
        };
        match self.general.get(key) {
            Some(v) => parse_bool(v).unwrap_or(def),
            None => def,
        }
    }

    fn int_value(&self, key: &str) -> i32 {
        let (def, min, max) = match spec_for(key) {
            Some(Spec::Int { def, min, max }) => (def, min, max),
            Some(Spec::LowerInt { def, min }) => (def, min, i32::MAX),
            _ => (0, i32::MIN, i32::MAX),
        };
        match self.general.get(key) {
            Some(v) => match v.trim().parse::<i32>() {
                Ok(n) if (min..=max).contains(&n) => n,
                _ => def,
            },
            None => def,
        }
    }

    fn string_value(&self, key: &str) -> String {
        let def = match spec_for(key) {
            Some(Spec::Str(d)) => d.to_string(),
            _ => String::new(),
        };
        self.general.get(key).cloned().unwrap_or(def)
    }

    fn colour_value(&self, key: &str) -> Option<(u8, u8, u8)> {
        let Some(Spec::Colour(def)) = spec_for(key) else {
            return None;
        };
        match self.general.get(key) {
            Some(v) => crate::color::parse_color_config(v)
                .map(|c| (c.r, c.g, c.b))
                .or(Some((def.r, def.g, def.b))),
            None => Some((def.r, def.g, def.b)),
        }
    }

    /// Broadly-typed accessors mirroring the original getters.
    #[must_use]
    pub fn show_help(&self) -> bool {
        self.bool_value("showHelp")
    }
    /// Whether the update checker runs.
    #[must_use]
    pub fn check_for_updates(&self) -> bool {
        self.bool_value("checkForUpdates")
    }
    /// Whether the tray icon is disabled.
    #[must_use]
    pub fn disabled_tray_icon(&self) -> bool {
        self.bool_value("disabledTrayIcon")
    }
    /// Whether desktop notifications are shown.
    #[must_use]
    pub fn show_desktop_notification(&self) -> bool {
        self.bool_value("showDesktopNotification")
    }
    /// Whether to launch at startup (mirrors the `startupLaunch` key; the
    /// platform autostart side-effect lives in `flameshot-platform`).
    #[must_use]
    pub fn startup_launch(&self) -> bool {
        self.bool_value("startupLaunch")
    }
    /// Whether multiple GUI instances may run concurrently.
    #[must_use]
    pub fn allow_multiple_gui_instances(&self) -> bool {
        self.bool_value("allowMultipleGuiInstances")
    }
    /// Whether the idle daemon may exit when it hosts nothing.
    #[must_use]
    pub fn auto_close_idle_daemon(&self) -> bool {
        self.bool_value("autoCloseIdleDaemon")
    }
    /// Bypass the freedesktop portal with native X11 capture (Linux).
    #[must_use]
    pub fn use_x11_legacy_screenshot(&self) -> bool {
        self.bool_value("useX11LegacyScreenshot")
    }
    /// Auto-select the monitor under the cursor (not on Wayland/macOS).
    #[must_use]
    pub fn capture_active_monitor(&self) -> bool {
        self.bool_value("captureActiveMonitor")
    }
    /// Shared stroke thickness (pencil/line/arrow/selection/circle).
    #[must_use]
    pub fn draw_thickness(&self) -> i32 {
        self.int_value("drawThickness")
    }
    /// Text tool font size.
    #[must_use]
    pub fn draw_font_size(&self) -> i32 {
        self.int_value("drawFontSize")
    }
    /// Marker stroke size.
    #[must_use]
    pub fn draw_marker_size(&self) -> i32 {
        self.int_value("drawMarkerSize")
    }
    /// Rectangle corner size.
    #[must_use]
    pub fn draw_rectangle_size(&self) -> i32 {
        self.int_value("drawRectangleSize")
    }
    /// Pixelate block size.
    #[must_use]
    pub fn draw_pixelate_size(&self) -> i32 {
        self.int_value("drawPixelateSize")
    }
    /// Opacity of the dimmed area outside the selection (0..=255).
    #[must_use]
    pub fn contrast_opacity(&self) -> i32 {
        self.int_value("contrastOpacity")
    }
    /// Undo history depth.
    #[must_use]
    pub fn undo_limit(&self) -> i32 {
        self.int_value("undoLimit")
    }
    /// JPEG encoder quality (0..=100).
    #[must_use]
    pub fn jpeg_quality(&self) -> i32 {
        self.int_value("jpegQuality")
    }
    /// Maximum retained upload-history entries.
    #[must_use]
    pub fn upload_history_max(&self) -> i32 {
        self.int_value("uploadHistoryMax")
    }
    /// Configured save directory, if set and non-empty.
    pub fn save_path(&self) -> Option<&str> {
        self.general
            .get("savePath")
            .map(String::as_str)
            .filter(|s| !s.trim().is_empty())
    }
    /// UI language (`auto` = system).
    #[must_use]
    pub fn ui_language(&self) -> String {
        self.string_value("uiLanguage")
    }
    /// Main UI colour as `(r, g, b)`.
    #[must_use]
    pub fn ui_color(&self) -> Option<(u8, u8, u8)> {
        self.colour_value("uiColor")
    }
    /// Contrast UI colour as `(r, g, b)`.
    #[must_use]
    pub fn contrast_ui_color(&self) -> Option<(u8, u8, u8)> {
        self.colour_value("contrastUiColor")
    }
    /// Current drawing colour as `(r, g, b)`.
    #[must_use]
    pub fn draw_color(&self) -> Option<(u8, u8, u8)> {
        self.colour_value("drawColor")
    }
    /// Filename pattern; empty/missing yields the default pattern.
    #[must_use]
    pub fn filename_pattern(&self) -> String {
        match self.general.get("filenamePattern") {
            Some(v) if !v.trim().is_empty() => v.clone(),
            _ => DEFAULT_FILENAME_PATTERN.to_string(),
        }
    }
    /// Save extension without dot; `png` when unset (the saver treats an
    /// empty configured extension as PNG).
    #[must_use]
    pub fn save_as_file_extension(&self) -> String {
        match self.general.get("saveAsFileExtension") {
            Some(v) => {
                let v = v.trim().trim_start_matches('.');
                if v.is_empty() {
                    "png".to_string()
                } else {
                    v.to_string()
                }
            }
            None => "png".to_string(),
        }
    }
    /// Configured save extension without dot, or `None` when unset/empty
    /// (the original distinguishes unset — keep the destination's own
    /// suffix — from an explicitly configured format).
    #[must_use]
    pub fn save_extension_configured(&self) -> Option<String> {
        self.general.get("saveAsFileExtension").and_then(|v| {
            let v = v.trim().trim_start_matches('.');
            if v.is_empty() {
                None
            } else {
                Some(v.to_string())
            }
        })
    }

    /// Whether to also save a file after copying to the clipboard.
    #[must_use]
    pub fn save_after_copy(&self) -> bool {
        self.bool_value("saveAfterCopy")
    }
    /// Whether to copy the saved path after a GUI save.
    #[must_use]
    pub fn copy_path_after_save(&self) -> bool {
        self.bool_value("copyPathAfterSave")
    }
    /// Whether to remember the last selected region for `--last-region`.
    #[must_use]
    pub fn save_last_region(&self) -> bool {
        self.bool_value("saveLastRegion")
    }
    /// Whether to copy the image URL to the clipboard after an upload.
    #[must_use]
    pub fn copy_url_after_upload(&self) -> bool {
        self.bool_value("copyURLAfterUpload")
    }
    /// Whether uploads proceed without a confirmation prompt.
    #[must_use]
    pub fn upload_without_confirmation(&self) -> bool {
        self.bool_value("uploadWithoutConfirmation")
    }
    /// Whether the save path is fixed (no save dialog in the original GUI).
    #[must_use]
    pub fn save_path_fixed(&self) -> bool {
        self.bool_value("savePathFixed")
    }
    /// Imgur client id used by the optional uploader.
    #[must_use]
    pub fn upload_client_secret(&self) -> String {
        self.string_value("uploadClientSecret")
    }
    /// Whether pixelate uses the fast (reversible) scaling mode in the
    /// original. Recognised for config compatibility; this port always
    /// averages blocks (secure mode — see `docs/PARITY.md`).
    #[must_use]
    pub fn insecure_pixelate(&self) -> bool {
        self.bool_value("insecurePixelate")
    }
    /// Whether clipboard copies use JPEG encoding in the original
    /// (not honoured by the `arboard` raw-image path — see PARITY).
    #[must_use]
    pub fn use_jpg_for_clipboard(&self) -> bool {
        self.bool_value("useJpgForClipboard")
    }

    /// Colour-wheel palette: each entry is `Some(rgb)` or `None` for the
    /// custom-picker slot (original `userColors` with `picker` entries).
    #[must_use]
    pub fn user_colors(&self) -> Vec<Option<(u8, u8, u8)>> {
        match self.general.get("userColors") {
            Some(raw) if !raw.trim().is_empty() => raw
                .split(',')
                .map(|tok| {
                    let tok = tok.trim();
                    if tok == "picker" {
                        None
                    } else {
                        parse_color(tok).map(|c| (c.r, c.g, c.b))
                    }
                })
                .collect(),
            _ => default_user_colours(),
        }
    }

    /// Toolbar buttons: stored comma-separated IDs filtered to creatable
    /// tools and priority-sorted. Missing/invalid storage yields the
    /// original fallback (iterable types minus size inc/dec, sorted).
    pub fn buttons(&self) -> Vec<ToolType> {
        let mut buttons: Vec<ToolType> = match self.general.get("buttons") {
            Some(raw) if !raw.trim().is_empty() && !raw.contains('@') => raw
                .split(',')
                .filter_map(|tok| tok.trim().parse::<i32>().ok())
                .filter_map(ToolType::from_id)
                .filter(|t| ToolType::iterable_button_types().contains(t))
                .collect(),
            _ => ToolType::iterable_button_types()
                .into_iter()
                .filter(|t| *t != ToolType::SizeIncrease && *t != ToolType::SizeDecrease)
                .collect(),
        };
        let order = ToolType::button_priority_order();
        buttons.sort_by_key(|t| order.iter().position(|o| o == t).unwrap_or(usize::MAX));
        buttons
    }

    /// Validate all stored values against the schema (unknown keys,
    /// out-of-range/invalid values, shortcut conflicts, too few/many
    /// user colours, unknown save extension, missing save directory).
    #[allow(clippy::too_many_lines)] // one clause per spec kind, kept together deliberately
    pub fn validate(&self) -> Vec<ConfigIssue> {
        let mut issues = Vec::new();
        for (key, value) in &self.general {
            let Some(spec) = spec_for(key) else {
                issues.push(ConfigIssue {
                    key: key.clone(),
                    message: format!("unrecognized setting {key}"),
                });
                continue;
            };
            let bad = |issues: &mut Vec<ConfigIssue>, msg: &str| {
                issues.push(ConfigIssue {
                    key: key.clone(),
                    message: msg.to_string(),
                });
            };
            match spec {
                Spec::Bool(_) => {
                    if parse_bool(value).is_none() {
                        bad(&mut issues, "expected 'true' or 'false'");
                    }
                }
                Spec::Int { min, max, .. } => match value.trim().parse::<i32>() {
                    Ok(n) if (min..=max).contains(&n) => {}
                    _ => bad(&mut issues, &format!("expected integer in {min}..={max}")),
                },
                Spec::LowerInt { min, .. } => match value.trim().parse::<i32>() {
                    Ok(n) if n >= min => {}
                    _ => bad(&mut issues, &format!("expected integer >= {min}")),
                },
                Spec::Colour(_) => {
                    if crate::color::parse_color_config(value).is_none() {
                        bad(&mut issues, "expected a colour like #ff0000");
                    }
                }
                Spec::Str(_) | Spec::FilenamePattern => {}
                Spec::ExistingDir => {
                    if !value.trim().is_empty() && !Path::new(value.trim()).is_dir() {
                        bad(&mut issues, "savePath must be an existing directory");
                    }
                }
                Spec::SaveExtension => {
                    let ext = value.trim().trim_start_matches('.').to_ascii_lowercase();
                    if !KNOWN_EXTENSIONS.contains(&ext.as_str()) {
                        bad(&mut issues, "unsupported image extension");
                    }
                }
                Spec::UserColours => {
                    let toks: Vec<&str> = value.split(',').map(str::trim).collect();
                    let invalid = toks
                        .iter()
                        .any(|t| *t != "picker" && parse_color(t).is_none());
                    if invalid {
                        bad(&mut issues, "userColors contains an invalid colour");
                    } else if !(3..=17).contains(&toks.len()) {
                        bad(
                            &mut issues,
                            "userColors must contain between 3 and 17 entries",
                        );
                    }
                }
                Spec::Buttons => {
                    if value.trim().starts_with('@') {
                        bad(
                            &mut issues,
                            "buttons stored in original binary QVariant format; using defaults",
                        );
                    } else {
                        let bad_token = value.split(',').any(|tok| {
                            tok.trim().parse::<i32>().map_or(true, |id| {
                                !ToolType::iterable_button_types()
                                    .contains(&ToolType::from_id(id).unwrap_or(ToolType::Cancel))
                                    || ToolType::from_id(id).is_none()
                            })
                        });
                        if bad_token {
                            bad(&mut issues, "buttons contains an unknown tool id");
                        }
                    }
                }
            }
        }
        // Shortcut conflicts: like the original (checkShortcutConflicts),
        // only sequences explicitly stored in the file are compared — a
        // stored sequence colliding with another action's *default* is
        // not a conflict.
        let mut seen: BTreeMap<String, String> = BTreeMap::new();
        for (name, seq) in &self.shortcuts {
            if seq.trim().is_empty() {
                continue;
            }
            if let Some(other) = seen.get(seq) {
                issues.push(ConfigIssue {
                    key: seq.clone(),
                    message: format!("shortcut {seq} is used by both {other} and {name}"),
                });
            } else {
                seen.insert(seq.clone(), name.clone());
            }
        }
        for name in self.shortcuts.keys() {
            if !is_recognized_shortcut(name) {
                issues.push(ConfigIssue {
                    key: name.clone(),
                    message: format!("unrecognized shortcut name {name}"),
                });
            }
        }
        issues
    }

    /// True when [`Self::validate`] finds nothing.
    #[must_use]
    pub fn is_valid(&self) -> bool {
        self.validate().is_empty()
    }
}

fn is_recognized_shortcut(name: &str) -> bool {
    // Original recognizedShortcutNames table (confighandler.cpp).
    const NAMES: &[&str] = &[
        "TYPE_PENCIL",
        "TYPE_DRAWER",
        "TYPE_ARROW",
        "TYPE_SELECTION",
        "TYPE_RECTANGLE",
        "TYPE_CIRCLE",
        "TYPE_MARKER",
        "TYPE_MOVESELECTION",
        "TYPE_UNDO",
        "TYPE_COPY",
        "TYPE_SAVE",
        "TYPE_ACCEPT",
        "TYPE_EXIT",
        "TYPE_CANCEL",
        "TYPE_IMAGEUPLOADER",
        "TYPE_OPEN_APP",
        "TYPE_PIXELATE",
        "TYPE_INVERT",
        "TYPE_REDO",
        "TYPE_TEXT",
        "TYPE_TOGGLE_PANEL",
        "TYPE_GRAB_COLOR",
        "TYPE_RESIZE_LEFT",
        "TYPE_RESIZE_RIGHT",
        "TYPE_RESIZE_UP",
        "TYPE_RESIZE_DOWN",
        "TYPE_SYM_RESIZE_LEFT",
        "TYPE_SYM_RESIZE_RIGHT",
        "TYPE_SYM_RESIZE_UP",
        "TYPE_SYM_RESIZE_DOWN",
        "TYPE_SELECT_ALL",
        "TYPE_MOVE_LEFT",
        "TYPE_MOVE_RIGHT",
        "TYPE_MOVE_UP",
        "TYPE_MOVE_DOWN",
        "TYPE_COMMIT_CURRENT_TOOL",
        "TAKE_SCREENSHOT",
        "SCREENSHOT_HISTORY",
        "TYPE_DELETE_CURRENT_TOOL",
        "TYPE_PIN",
        "TYPE_SIZEINCREASE",
        "TYPE_SIZEDECREASE",
        "TYPE_CIRCLECOUNT",
        "TYPE_CLOSE_ACTIVE_PIN_WINDOW",
    ];
    NAMES.contains(&name)
}

/// Default shortcut sequences from the original `recognizedShortcuts` table.
/// `TAKE_SCREENSHOT` is platform dependent in the original (Win `Meta`,
/// macOS `Ctrl`, Linux none); empty means unassigned.
#[must_use]
pub fn default_shortcuts() -> Vec<(&'static str, &'static str)> {
    let take = if cfg!(windows) {
        "Meta+Shift+x"
    } else if cfg!(target_os = "macos") {
        "Ctrl+Shift+X"
    } else {
        ""
    };
    let history = if cfg!(target_os = "macos") {
        "Alt+Shift+X"
    } else {
        ""
    };
    vec![
        ("TYPE_PENCIL", "P"),
        ("TYPE_DRAWER", "D"),
        ("TYPE_ARROW", "A"),
        ("TYPE_SELECTION", "S"),
        ("TYPE_RECTANGLE", "R"),
        ("TYPE_CIRCLE", "C"),
        ("TYPE_MARKER", "M"),
        ("TYPE_MOVESELECTION", "Ctrl+M"),
        ("TYPE_UNDO", "Ctrl+Z"),
        ("TYPE_COPY", "Ctrl+C"),
        ("TYPE_SAVE", "Ctrl+S"),
        ("TYPE_ACCEPT", "Return"),
        ("TYPE_EXIT", "Ctrl+Q"),
        ("TYPE_CANCEL", "Ctrl+Backspace"),
        ("TYPE_OPEN_APP", "Ctrl+O"),
        ("TYPE_PIXELATE", "B"),
        ("TYPE_INVERT", "I"),
        ("TYPE_REDO", "Ctrl+Shift+Z"),
        ("TYPE_TEXT", "T"),
        ("TYPE_TOGGLE_PANEL", "Space"),
        ("TYPE_GRAB_COLOR", "G"),
        ("TYPE_RESIZE_LEFT", "Shift+Left"),
        ("TYPE_RESIZE_RIGHT", "Shift+Right"),
        ("TYPE_RESIZE_UP", "Shift+Up"),
        ("TYPE_RESIZE_DOWN", "Shift+Down"),
        ("TYPE_SYM_RESIZE_LEFT", "Ctrl+Shift+Left"),
        ("TYPE_SYM_RESIZE_RIGHT", "Ctrl+Shift+Right"),
        ("TYPE_SYM_RESIZE_UP", "Ctrl+Shift+Up"),
        ("TYPE_SYM_RESIZE_DOWN", "Ctrl+Shift+Down"),
        ("TYPE_SELECT_ALL", "Ctrl+A"),
        ("TYPE_MOVE_LEFT", "Left"),
        ("TYPE_MOVE_RIGHT", "Right"),
        ("TYPE_MOVE_UP", "Up"),
        ("TYPE_MOVE_DOWN", "Down"),
        ("TYPE_COMMIT_CURRENT_TOOL", "Ctrl+Return"),
        ("TAKE_SCREENSHOT", take),
        ("SCREENSHOT_HISTORY", history),
        (
            "TYPE_DELETE_CURRENT_TOOL",
            if cfg!(target_os = "macos") {
                "Backspace"
            } else {
                "Delete"
            },
        ),
        ("TYPE_PIN", ""),
        ("TYPE_SIZEINCREASE", ""),
        ("TYPE_SIZEDECREASE", ""),
        ("TYPE_CIRCLECOUNT", ""),
        ("TYPE_CLOSE_ACTIVE_PIN_WINDOW", "Ctrl+Q"),
    ]
}

fn parse_bool(v: &str) -> Option<bool> {
    // The original Bool handler accepts only canonical true/false.
    match v.trim() {
        "true" => Some(true),
        "false" => Some(false),
        _ => None,
    }
}

fn quote(v: &str) -> String {
    if v.contains(';') || v.contains('#') || v.trim() != v {
        format!("\"{}\"", v.replace('"', "\\\""))
    } else {
        v.to_string()
    }
}

fn unquote(v: &str) -> &str {
    let v = v.trim();
    if v.len() >= 2 && v.starts_with('"') && v.ends_with('"') {
        &v[1..v.len() - 1]
    } else {
        v
    }
}
