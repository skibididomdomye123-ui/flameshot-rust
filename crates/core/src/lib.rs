//! Core domain types and behaviour migrated from the original Flameshot
//! C++/Qt code base. This crate intentionally has no GUI, OS or I/O
//! dependencies beyond the standard library: every type here is pure and
//! deterministically testable.
//!
//! The semantics reproduced here are taken from the original sources in
//! `flameshot-original` (`src/utils/valuehandler.cpp`,
//! `src/core/capturerequest.h`, `src/tools/capturetool.h`,
//! `src/utils/confighandler.cpp` and `src/main.cpp`). Where the original
//! relies on Qt types (`QRect`, `QVariant`, `QKeySequence`) this crate
//! defines the smallest equivalent value types.

#![forbid(unsafe_code)]

pub mod capture;
pub mod cli;
pub mod color;
pub mod config;
pub mod filename;
pub mod history;
pub mod logger;
pub mod region;
pub mod tool;

pub use capture::{CaptureMode, CaptureRequest, ExportTask};
pub use cli::{
    os_args_to_strings, parse_args, request_from_command, CliCommand, CliError, ConfigArgs,
    GuiArgs, ScreenArgs, TransferArgs, VERSION,
};
pub use color::{parse_color, Rgb};
pub use config::{Config, ConfigIssue};
pub use filename::{expand_filename_pattern, proper_screenshot_path, DateTimeParts};
pub use logger::{Channel as LogChannel, Delivery, LogTarget};
pub use region::Region;
pub use tool::{ToolKind, ToolType};
