//! Editor GUI: a pure, headless-testable state machine (`editor`,
//! `annotation`) plus the thin egui shell built on top of it (`app`,
//! `windows`).
//!
//! The original editor is a fullscreen overlay `QWidget`. This port's
//! shell is a windowed editor over the captured image (documented
//! difference in `docs/PARITY.md`); all interaction semantics — region
//! drags, tool gestures, undo/redo, keyboard actions — live in the pure
//! layer so they are verified by unit tests rather than by clicking.

#![forbid(unsafe_code)]

pub mod annotation;
pub mod app;
pub mod daemon;
pub mod editor;
pub mod windows;

pub use annotation::Annotation;
pub use app::{run_editor, EditorApp, EditorOutcome};
pub use daemon::{
    capture_allowed, outcome_disposition, run_daemon, DaemonHooks, OutcomeDisposition,
};
pub use editor::{
    action_for_pressed, magnifier_uv, map_pointer, snap_to_grid, EditorState, KeyboardAction,
};
pub use windows::{
    run_config_window, run_confirm_window, run_info_window, run_launcher_window, run_pin_window,
    run_save_dialog, ConfigApp, InfoApp, LauncherApp, LauncherAppEntry, PinApp,
};
