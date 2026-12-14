//! Command-line parsing mirroring `main.cpp` and the hand-written
//! `CommandLineParser` (`src/cli/`).
//!
//! Subcommands: `gui`, `full`, `screen`, `launcher`, `config`, plus the
//! parser-provided `--help`/`-h` and `--version`. Option checkers mirror
//! the original: colour must parse and be opaque, delay/screen-number must
//! be non-negative integers, bool flags accept only `true`/`false`, the
//! path must be an existing directory or a file inside an existing
//! directory, and `--region` must parse as a region.
//!
//! Deliberate supersets vs. the original parser: `--opt=value` spelling and
//! combined short boolean flags (`-cr`) are accepted.

use crate::capture::{CaptureMode, CaptureRequest, ExportTask};
use crate::color::parse_color;
use crate::region::Region;
use std::path::Path;

/// Application version string (`APP_VERSION` = `v<project version>`).
pub const VERSION: &str = concat!("v", env!("CARGO_PKG_VERSION"));

/// Options of the `gui` subcommand.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct GuiArgs {
    /// Save destination (`-p`).
    pub path: Option<String>,
    /// Copy to clipboard (`-c`).
    pub clipboard: bool,
    /// Delay in milliseconds (`-d`).
    pub delay_ms: u32,
    /// Print raw PNG to stdout (`-r`).
    pub raw: bool,
    /// Print selection geometry (`-g`).
    pub print_geometry: bool,
    /// Pin the capture (`--pin`).
    pub pin: bool,
    /// Accept as soon as a selection is made (`-s`).
    pub accept_on_select: bool,
    /// Pre-selected region (`--region`).
    pub region: Option<Region>,
    /// Repeat the previously selected region (`--last-region`); resolved
    /// against saved state by the binary layer.
    pub use_last_region: bool,
}

/// Options shared by `full` (and used by transfer-style invocations).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TransferArgs {
    /// Save destination (`-p`).
    pub path: Option<String>,
    /// Copy to clipboard (`-c`).
    pub clipboard: bool,
    /// Delay in milliseconds (`-d`).
    pub delay_ms: u32,
    /// Print raw PNG to stdout (`-r`).
    pub raw: bool,
}

/// Options of the `screen` subcommand.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ScreenArgs {
    /// Monitor number, -1 = monitor under the cursor (`-n`).
    pub number: i32,
    /// Open the interactive editor instead (`-e`).
    pub edit: bool,
    /// Save destination (`-p`).
    pub path: Option<String>,
    /// Copy to clipboard (`-c`).
    pub clipboard: bool,
    /// Delay in milliseconds (`-d`).
    pub delay_ms: u32,
    /// Print raw PNG to stdout (`-r`).
    pub raw: bool,
    /// Pin the capture (`--pin`).
    pub pin: bool,
    /// Region to capture (`--region`); `screen<N>` is rejected here,
    /// exactly like the original.
    pub region: Option<Region>,
}

/// Flags of the `config` subcommand (values are the CLI-supplied ones;
/// `None` means the flag was not present).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ConfigArgs {
    /// `--autostart <bool>`.
    pub autostart: Option<bool>,
    /// `--notifications <bool>`.
    pub notifications: Option<bool>,
    /// `--filename <pattern>`.
    pub filename_pattern: Option<String>,
    /// `--trayicon <bool>` (true = icon enabled).
    pub tray_icon: Option<bool>,
    /// `--showhelp <bool>`.
    pub show_help: Option<bool>,
    /// `--maincolor <color>`.
    pub main_color: Option<String>,
    /// `--contrastcolor <color>`.
    pub contrast_color: Option<String>,
    /// `--check`.
    pub check: bool,
}

/// A parsed command line.
#[derive(Debug, Clone, PartialEq)]
pub enum CliCommand {
    /// `gui`
    Gui(Box<GuiArgs>),
    /// `full`
    Full(TransferArgs),
    /// `screen`
    Screen(Box<ScreenArgs>),
    /// `launcher`
    Launcher,
    /// `config`
    Config(ConfigArgs),
    /// `--help` / `-h`, carrying the help text to print.
    Help(String),
    /// `--version`, carrying the version string to print.
    Version(String),
}

/// CLI parse/validation failure; the message mirrors original wording.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CliError {
    /// Human-readable error.
    pub message: String,
}

impl std::fmt::Display for CliError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.message)
    }
}

impl std::error::Error for CliError {}

fn err(message: impl Into<String>) -> CliError {
    CliError {
        message: message.into(),
    }
}

/// Help text printed for `--help` (subcommands + the options of each).
#[must_use]
pub fn help_text() -> String {
    let mut h = String::new();
    h.push_str("Powerful yet simple to use screenshot software.\n\n");
    h.push_str("Usage: flameshot <command> [options]\n\nCommands:\n");
    h.push_str("  gui       Start a manual capture in GUI mode\n");
    h.push_str("  full      Capture screenshot of all monitors at the same time\n");
    h.push_str("  screen    Capture a screenshot of the specified monitor\n");
    h.push_str("  launcher  Open the capture launcher\n");
    h.push_str("  config    Configure flameshot\n\n");
    h.push_str("Options:\n");
    h.push_str("  gui:      -p/--path <path>, -c/--clipboard, -d/--delay <ms>,\n");
    h.push_str("            --region <WxH+X+Y|all|screen<N>>, --last-region,\n");
    h.push_str("            -r/--raw, -g/--print-geometry, --pin, -s/--accept-on-select\n");
    h.push_str("  full:     -p/--path <path>, -c/--clipboard, -d/--delay <ms>, -r/--raw\n");
    h.push_str("  screen:   -n/--number <n>, -e/--edit, --region <WxH+X+Y>,\n");
    h.push_str("            -p/--path <path>, -c/--clipboard, -d/--delay <ms>, -r/--raw, --pin\n");
    h.push_str("  config:   -a/--autostart <bool>, -n/--notifications <bool>,\n");
    h.push_str("            -f/--filename <pattern>, -t/--trayicon <bool>,\n");
    h.push_str("            -s/--showhelp <bool>, -m/--maincolor <color>,\n");
    h.push_str("            -k/--contrastcolor <color>, --check\n");
    h.push_str("  -h/--help, --version\n");
    h
}

fn check_non_negative(value: &str, what: &str) -> Result<u32, CliError> {
    // The original checker uses QString::toInt (signed 32-bit): values
    // outside i32 range are rejected, never truncated.
    match value.parse::<i64>() {
        Ok(n) if (0..=i64::from(i32::MAX)).contains(&n) => Ok(n as u32),
        _ => Err(err(format!(
            "Invalid {what}, it must be a number greater than or equal to 0"
        ))),
    }
}

fn check_bool(value: &str) -> Result<bool, CliError> {
    match value {
        "true" => Ok(true),
        "false" => Ok(false),
        _ => Err(err(
            "Invalid value, it must be defined as 'true' or 'false'",
        )),
    }
}

fn check_color(value: &str) -> Result<String, CliError> {
    parse_color(value)
        .map(|_| value.to_string())
        .ok_or_else(|| {
            err(
                "Invalid color, this flag supports #RGB, #RRGGBB, #RRRGGGBBB, \
             #RRRRGGGGBBBB and named colors like 'blue'",
            )
        })
}

fn check_path(value: &str) -> Result<String, CliError> {
    let p = Path::new(value);
    let ok = p.is_dir()
        || match p.parent() {
            Some(parent) if parent.as_os_str().is_empty() => true,
            Some(parent) => parent.is_dir(),
            None => false,
        };
    if ok {
        Ok(value.to_string())
    } else {
        Err(err(
            "Invalid path, must be an existing directory or a new file in an existing directory",
        ))
    }
}

fn check_region(value: &str) -> Result<Region, CliError> {
    Region::parse(value)
        .ok_or_else(|| err("Invalid region, use 'WxH+X+Y' or 'all' or 'screen0/screen1/...'"))
}

/// Convert OS arguments to Strings without panicking on invalid UTF-8
/// (`std::env::args()` panics; scripts on Linux can pass Latin-1
/// filenames). Returns an error the binary reports with exit code 1.
pub fn os_args_to_strings<I>(args: I) -> Result<Vec<String>, CliError>
where
    I: IntoIterator<Item = std::ffi::OsString>,
{
    args.into_iter()
        .map(|a| {
            a.into_string()
                .map_err(|_| err("Invalid UTF-8 in command-line argument"))
        })
        .collect()
}

/// Split a token into (flag, inline value) supporting `--opt=value`.
fn split_inline(token: &str) -> (&str, Option<&str>) {
    match token.split_once('=') {
        Some((flag, value)) if flag.starts_with('-') => (flag, Some(value)),
        _ => (token, None),
    }
}

/// Parse command-line arguments (without argv[0]) into a [`CliCommand`].
#[allow(clippy::too_many_lines)] // single dispatch over subcommand options, mirrors main.cpp
pub fn parse_args(args: &[String]) -> Result<CliCommand, CliError> {
    // -h/--help and --version/-v are recognised in flag position only
    // (first token, or after the subcommand in the option loop below) —
    // never swallowed as an option *value*.
    if matches!(args.first().map(String::as_str), Some("-h" | "--help")) {
        return Ok(CliCommand::Help(help_text()));
    }
    if matches!(args.first().map(String::as_str), Some("-v" | "--version")) {
        return Ok(CliCommand::Version(VERSION.to_string()));
    }
    let Some(pos) = args.iter().position(|a| !a.starts_with('-')) else {
        return Err(err("See flameshot --help."));
    };
    if pos > 0 {
        // Options before the subcommand were silently dropped by an
        // earlier revision; the original parser scopes options to
        // their command node, so reject them instead.
        return Err(err(
            "Options must come after a subcommand (see flameshot --help).",
        ));
    }
    let sub = args[pos].clone();
    let rest: Vec<String> = args[pos + 1..].to_vec();

    let mut gui = GuiArgs::default();
    let mut transfer = TransferArgs::default();
    let mut screen = ScreenArgs {
        number: -1,
        ..ScreenArgs::default()
    };
    let mut config = ConfigArgs::default();

    let mut i = 0;
    while i < rest.len() {
        let raw = &rest[i];
        let (token, inline) = split_inline(raw);
        let is_long = token.starts_with("--");
        let take_value = |i: &mut usize| -> Result<String, CliError> {
            if let Some(v) = inline {
                return Ok(v.to_string());
            }
            *i += 1;
            rest.get(*i)
                .cloned()
                .ok_or_else(|| err(format!("Missing value for {token}")))
        };

        // Combined short boolean flags, e.g. -cr (only plain letters).
        if !is_long && token.len() > 2 && token.starts_with('-') {
            let letters: Vec<char> = token[1..].chars().collect();
            if letters.iter().all(char::is_ascii_alphabetic) {
                let mut consumed = true;
                for c in &letters {
                    consumed &= apply_short_bool(*c, &sub, &mut gui, &mut transfer, &mut screen)?;
                }
                if consumed {
                    i += 1;
                    continue;
                }
            }
        }

        match token {
            "-h" | "--help" => return Ok(CliCommand::Help(help_text())),
            "-p" | "--path" => {
                let v = check_path(&take_value(&mut i)?)?;
                match sub.as_str() {
                    "gui" => gui.path = Some(v),
                    "full" => transfer.path = Some(v),
                    "screen" => screen.path = Some(v),
                    _ => return Err(err(format!("Option {token} is not valid for {sub}"))),
                }
            }
            "-c" | "--clipboard" => {
                if !apply_short_bool('c', &sub, &mut gui, &mut transfer, &mut screen)? {
                    return Err(err(format!("Option {token} is not valid for {sub}")));
                }
            }
            "-d" | "--delay" => {
                let v = check_non_negative(&take_value(&mut i)?, "delay")?;
                match sub.as_str() {
                    "gui" => gui.delay_ms = v,
                    "full" => transfer.delay_ms = v,
                    "screen" => screen.delay_ms = v,
                    _ => return Err(err(format!("Option {token} is not valid for {sub}"))),
                }
            }
            "-r" | "--raw" => {
                if !apply_short_bool('r', &sub, &mut gui, &mut transfer, &mut screen)? {
                    return Err(err(format!("Option {token} is not valid for {sub}")));
                }
            }
            "--pin" => match sub.as_str() {
                "gui" => gui.pin = true,
                "screen" => screen.pin = true,
                _ => return Err(err("Option --pin is not valid for this command")),
            },
            "-g" | "--print-geometry" => {
                if sub != "gui" {
                    return Err(err(format!("Option {token} is not valid for {sub}")));
                }
                gui.print_geometry = true;
            }
            "-s" | "--accept-on-select" if sub == "gui" => gui.accept_on_select = true,
            "--region" => {
                let region = check_region(&take_value(&mut i)?)?;
                match sub.as_str() {
                    "gui" => gui.region = Some(region),
                    "screen" => screen.region = Some(region),
                    _ => return Err(err("Option --region is not valid for this command")),
                }
            }
            "--last-region" => {
                if sub != "gui" {
                    return Err(err("Option --last-region is not valid for this command"));
                }
                gui.use_last_region = true;
            }
            "-n" | "--number" if sub == "screen" => {
                let v = take_value(&mut i)?;
                screen.number = check_non_negative(&v, "screen number")? as i32;
            }
            "-e" | "--edit" if sub == "screen" => screen.edit = true,
            "-a" | "--autostart" if sub == "config" => {
                config.autostart = Some(check_bool(&take_value(&mut i)?)?);
            }
            "-n" | "--notifications" if sub == "config" => {
                config.notifications = Some(check_bool(&take_value(&mut i)?)?);
            }
            "-f" | "--filename" if sub == "config" => {
                config.filename_pattern = Some(take_value(&mut i)?);
            }
            "-t" | "--trayicon" if sub == "config" => {
                config.tray_icon = Some(check_bool(&take_value(&mut i)?)?);
            }
            "-s" | "--showhelp" if sub == "config" => {
                config.show_help = Some(check_bool(&take_value(&mut i)?)?);
            }
            "-m" | "--maincolor" if sub == "config" => {
                config.main_color = Some(check_color(&take_value(&mut i)?)?);
            }
            "-k" | "--contrastcolor" if sub == "config" => {
                config.contrast_color = Some(check_color(&take_value(&mut i)?)?);
            }
            "--check" if sub == "config" => config.check = true,
            other => return Err(err(format!("Unknown option {other} for {sub}"))),
        }
        i += 1;
    }

    match sub.as_str() {
        "gui" => Ok(CliCommand::Gui(Box::new(gui))),
        "full" => Ok(CliCommand::Full(transfer)),
        "screen" => Ok(CliCommand::Screen(Box::new(screen))),
        "launcher" => Ok(CliCommand::Launcher),
        "config" => Ok(CliCommand::Config(config)),
        other => Err(err(format!(
            "Unknown command {other}. See flameshot --help."
        ))),
    }
}

fn apply_short_bool(
    c: char,
    sub: &str,
    gui: &mut GuiArgs,
    transfer: &mut TransferArgs,
    screen: &mut ScreenArgs,
) -> Result<bool, CliError> {
    match (sub, c) {
        ("gui", 'c') => {
            gui.clipboard = true;
            Ok(true)
        }
        ("gui", 'r') => {
            gui.raw = true;
            Ok(true)
        }
        ("full", 'c') => {
            transfer.clipboard = true;
            Ok(true)
        }
        ("full", 'r') => {
            transfer.raw = true;
            Ok(true)
        }
        ("screen", 'c') => {
            screen.clipboard = true;
            Ok(true)
        }
        ("screen", 'r') => {
            screen.raw = true;
            Ok(true)
        }
        _ => Err(err(format!("Unknown option -{c} for {sub}"))),
    }
}

/// Convert a capture command into the [`CaptureRequest`] the original
/// `main()` builds, including its default-output rules:
/// * `full` / `screen` with no output task gain a SAVE task;
/// * `gui --accept-on-select` with no other output gains SAVE;
/// * `screen --edit` becomes a graphical capture on the chosen monitor;
/// * `screen --region screen<N>` is rejected (original prints an error).
pub fn request_from_command(cmd: &CliCommand) -> Result<CaptureRequest, CliError> {
    match cmd {
        CliCommand::Gui(g) => {
            let mut req = CaptureRequest::new(CaptureMode::Graphical, g.delay_ms);
            if let Some(region) = g.region {
                req.set_initial_selection(region);
            }
            if g.clipboard {
                req.add_task(ExportTask::COPY);
            }
            if g.raw {
                req.add_task(ExportTask::PRINT_RAW);
            }
            if g.print_geometry {
                req.add_task(ExportTask::PRINT_GEOMETRY);
            }
            if g.pin {
                req.add_pin_task(Region::default());
            }
            if g.accept_on_select {
                req.add_task(ExportTask::ACCEPT_ON_SELECT);
            }
            if let Some(path) = &g.path {
                req.add_save_task(Some(path.clone()));
            }
            if g.accept_on_select && !req.has_any_output() {
                req.add_save_task(None);
            }
            Ok(req)
        }
        CliCommand::Full(t) => {
            let mut req = CaptureRequest::new(CaptureMode::Fullscreen, t.delay_ms);
            if t.clipboard {
                req.add_task(ExportTask::COPY);
            }
            if t.raw {
                req.add_task(ExportTask::PRINT_RAW);
            }
            if let Some(path) = &t.path {
                req.add_save_task(Some(path.clone()));
            }
            if !req.has_any_output() {
                req.add_save_task(None);
            }
            Ok(req)
        }
        CliCommand::Screen(s) => {
            if let Some(region) = s.region {
                if region.screen_index().is_some() {
                    return Err(err(
                        "The 'screen' command does not support '--region screen<N>'.\nSee flameshot --help.",
                    ));
                }
            }
            let mut req = if s.edit {
                let mut r = CaptureRequest::new(CaptureMode::Graphical, s.delay_ms);
                if s.number >= 0 {
                    r.set_selected_monitor(s.number);
                }
                r
            } else {
                CaptureRequest::screen(s.delay_ms, s.number)
            };
            if let Some(region) = s.region {
                if region.is_concrete() {
                    req.set_initial_selection(region);
                }
            }
            if s.clipboard {
                req.add_task(ExportTask::COPY);
            }
            if s.raw {
                req.add_task(ExportTask::PRINT_RAW);
            }
            if let Some(path) = &s.path {
                req.add_save_task(Some(path.clone()));
            }
            if s.pin {
                req.add_pin_task(Region::default());
            }
            if !s.edit && !req.has_any_output() {
                req.add_save_task(None);
            }
            Ok(req)
        }
        _ => Err(err("Not a capture command")),
    }
}
