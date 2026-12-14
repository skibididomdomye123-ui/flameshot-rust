//! Capture request value, mirroring `CaptureRequest`
//! (`src/core/capturerequest.h`): a mode, a delay, an optional data payload
//! (screen number for SCREEN mode) and a bitmask of export tasks.

use crate::region::Region;

/// Capture mode (`CaptureRequest::CaptureMode` in the original).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CaptureMode {
    /// All monitors at once (`full`).
    Fullscreen,
    /// Interactive region selection with the editor (`gui`).
    Graphical,
    /// One monitor (`screen`).
    Screen,
}

/// Export tasks as a bitmask; bit values match the original
/// `CaptureRequest::ExportTask` enum exactly so persisted/CLI semantics
/// are identical.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct ExportTask(pub u16);

impl ExportTask {
    /// No task.
    pub const NO_TASK: Self = Self(0);
    /// Copy to clipboard.
    pub const COPY: Self = Self(1);
    /// Save to a file.
    pub const SAVE: Self = Self(2);
    /// Print raw PNG bytes to stdout.
    pub const PRINT_RAW: Self = Self(4);
    /// Print `WxH+X+Y` geometry to stdout.
    pub const PRINT_GEOMETRY: Self = Self(8);
    /// Pin the capture on screen.
    pub const PIN: Self = Self(16);
    /// Upload (Imgur when compiled in; documented unsupported — see PARITY).
    pub const UPLOAD: Self = Self(32);
    /// Accept as soon as a selection is made.
    pub const ACCEPT_ON_SELECT: Self = Self(64);

    /// Raw bit representation.
    #[must_use]
    pub const fn bits(self) -> u16 {
        self.0
    }

    /// True when every bit of `other` is present in this mask
    /// (standard bitflags `contains` semantics).
    #[must_use]
    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }

    /// True when this mask shares at least one bit with `other`.
    #[must_use]
    pub const fn intersects(self, other: Self) -> bool {
        self.0 & other.0 != 0
    }

    /// Add a task bit.
    pub fn insert(&mut self, task: Self) {
        self.0 |= task.0;
    }

    /// Remove a task bit.
    pub fn remove(&mut self, task: Self) {
        self.0 &= !task.0;
    }
}

impl std::ops::BitOr for ExportTask {
    type Output = Self;

    fn bitor(self, rhs: Self) -> Self {
        Self(self.0 | rhs.0)
    }
}

impl std::ops::BitOrAssign for ExportTask {
    fn bitor_assign(&mut self, rhs: Self) {
        self.0 |= rhs.0;
    }
}

/// A single capture job: mode + delay + tasks + optional payloads.
#[derive(Debug, Clone, PartialEq)]
pub struct CaptureRequest {
    mode: CaptureMode,
    delay_ms: u32,
    /// Screen number for Screen mode (data payload in the original).
    screen_number: i32,
    path: Option<String>,
    tasks: ExportTask,
    initial_selection: Option<Region>,
    selected_monitor: Option<i32>,
    pin_geometry: Option<Region>,
}

impl CaptureRequest {
    /// New request with no tasks yet.
    #[must_use]
    pub fn new(mode: CaptureMode, delay_ms: u32) -> Self {
        Self {
            mode,
            delay_ms,
            screen_number: -1,
            path: None,
            tasks: ExportTask::NO_TASK,
            initial_selection: None,
            selected_monitor: None,
            pin_geometry: None,
        }
    }

    /// Request for a specific monitor in Screen mode (`-1` = monitor
    /// under the cursor, mirroring the original default).
    #[must_use]
    pub fn screen(delay_ms: u32, screen_number: i32) -> Self {
        let mut req = Self::new(CaptureMode::Screen, delay_ms);
        req.screen_number = screen_number;
        req
    }

    /// Capture mode.
    #[must_use]
    pub fn mode(&self) -> CaptureMode {
        self.mode
    }

    /// Delay before capturing, in milliseconds.
    #[must_use]
    pub fn delay_ms(&self) -> u32 {
        self.delay_ms
    }

    /// Screen number payload (Screen mode).
    #[must_use]
    pub fn screen_number(&self) -> i32 {
        self.screen_number
    }

    /// Current task mask.
    #[must_use]
    pub fn tasks(&self) -> ExportTask {
        self.tasks
    }

    /// Save destination attached by [`Self::add_save_task`].
    #[must_use]
    pub fn save_path(&self) -> Option<&str> {
        self.path.as_deref()
    }

    /// Add a task bit.
    pub fn add_task(&mut self, task: ExportTask) {
        self.tasks.insert(task);
    }

    /// Remove a task bit.
    pub fn remove_task(&mut self, task: ExportTask) {
        self.tasks.remove(task);
    }

    /// Mark SAVE and remember the destination (empty = ask/default in GUI).
    pub fn add_save_task(&mut self, path: Option<String>) {
        self.tasks.insert(ExportTask::SAVE);
        self.path = path;
    }

    /// Mark PIN and remember where the pinned window should appear.
    pub fn add_pin_task(&mut self, geometry: Region) {
        self.tasks.insert(ExportTask::PIN);
        self.pin_geometry = Some(geometry);
    }

    /// Geometry for the pin window, if pinned.
    #[must_use]
    pub fn pin_geometry(&self) -> Option<Region> {
        self.pin_geometry
    }

    /// Pre-selected region (`--region` / `--last-region`).
    #[must_use]
    pub fn initial_selection(&self) -> Option<Region> {
        self.initial_selection
    }

    /// Set the pre-selected region.
    pub fn set_initial_selection(&mut self, region: Region) {
        self.initial_selection = Some(region);
    }

    /// Monitor chosen in the editor's monitor picker, if any.
    #[must_use]
    pub fn selected_monitor(&self) -> Option<i32> {
        self.selected_monitor
    }

    /// Set the chosen monitor index.
    pub fn set_selected_monitor(&mut self, monitor: i32) {
        self.selected_monitor = Some(monitor);
    }

    /// Original behaviour (`main.cpp`): `full`/`screen`/`gui` invocations
    /// that selected no output at all fall back to saving a file.
    /// Returns true when this request had no output task at all.
    #[must_use]
    pub fn has_any_output(&self) -> bool {
        self.tasks.intersects(
            ExportTask::COPY
                | ExportTask::SAVE
                | ExportTask::PRINT_RAW
                | ExportTask::PRINT_GEOMETRY
                | ExportTask::PIN
                | ExportTask::UPLOAD,
        )
    }
}
