//! Annotation tool kinds, mirroring `CaptureTool::Type` in the original
//! (`src/tools/capturetool.h`).
//!
//! IMPORTANT: numeric IDs are persisted in user configuration as button
//! lists (`buttons` key). The original deliberately skips ID 7 and the
//! maintainer comment forbids renumbering: "Add new entries to the BOTTOM
//! so existing user configurations don't get messed up." This enum keeps
//! that contract exactly. `None` (-1) is a sentinel, not a creatable tool,
//! so it is intentionally absent from [`ToolType`]'s ID mapping.

/// A capture/editor tool kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ToolType {
    /// Freehand pencil (`TYPE_PENCIL` = 0).
    Pencil,
    /// Straight line (`TYPE_DRAWER` = 1).
    Drawer,
    /// Arrow (`TYPE_ARROW` = 2).
    Arrow,
    /// Rectangular selection tool (`TYPE_SELECTION` = 3).
    Selection,
    /// Rectangle outline (`TYPE_RECTANGLE` = 4).
    Rectangle,
    /// Circle outline (`TYPE_CIRCLE` = 5).
    Circle,
    /// Highlight marker (`TYPE_MARKER` = 6).
    Marker,
    /// Move the current selection (`TYPE_MOVESELECTION` = 8).
    MoveSelection,
    /// Undo (`TYPE_UNDO` = 9).
    Undo,
    /// Copy to clipboard (`TYPE_COPY` = 10).
    Copy,
    /// Save to file (`TYPE_SAVE` = 11).
    Save,
    /// Exit the editor (`TYPE_EXIT` = 12).
    Exit,
    /// Upload to Imgur (`TYPE_IMAGEUPLOADER` = 13, only in Imgur builds).
    ImageUploader,
    /// Open with another application (`TYPE_OPEN_APP` = 14, not on macOS).
    OpenApp,
    /// Pixelate/blur region (`TYPE_PIXELATE` = 15).
    Pixelate,
    /// Redo (`TYPE_REDO` = 16).
    Redo,
    /// Pin to screen (`TYPE_PIN` = 17).
    Pin,
    /// Text annotation (`TYPE_TEXT` = 18).
    Text,
    /// Numbered circle marker (`TYPE_CIRCLECOUNT` = 19).
    CircleCount,
    /// Increase tool size (`TYPE_SIZEINCREASE` = 20).
    SizeIncrease,
    /// Decrease tool size (`TYPE_SIZEDECREASE` = 21).
    SizeDecrease,
    /// Invert colours (`TYPE_INVERT` = 22).
    Invert,
    /// Accept/commit (`TYPE_ACCEPT` = 23).
    Accept,
    /// Cancel selection (`TYPE_CANCEL` = 24; shortcut action, not a button).
    Cancel,
}

impl ToolType {
    /// Original numeric ID stored in configuration.
    #[must_use]
    pub const fn to_id(self) -> i32 {
        match self {
            Self::Pencil => 0,
            Self::Drawer => 1,
            Self::Arrow => 2,
            Self::Selection => 3,
            Self::Rectangle => 4,
            Self::Circle => 5,
            Self::Marker => 6,
            Self::MoveSelection => 8,
            Self::Undo => 9,
            Self::Copy => 10,
            Self::Save => 11,
            Self::Exit => 12,
            Self::ImageUploader => 13,
            Self::OpenApp => 14,
            Self::Pixelate => 15,
            Self::Redo => 16,
            Self::Pin => 17,
            Self::Text => 18,
            Self::CircleCount => 19,
            Self::SizeIncrease => 20,
            Self::SizeDecrease => 21,
            Self::Invert => 22,
            Self::Accept => 23,
            Self::Cancel => 24,
        }
    }

    /// Tool for a persisted ID; `None` for the -1 sentinel and the
    /// deliberately skipped 7, exactly like the original factory default.
    #[must_use]
    pub const fn from_id(id: i32) -> Option<Self> {
        Some(match id {
            0 => Self::Pencil,
            1 => Self::Drawer,
            2 => Self::Arrow,
            3 => Self::Selection,
            4 => Self::Rectangle,
            5 => Self::Circle,
            6 => Self::Marker,
            8 => Self::MoveSelection,
            9 => Self::Undo,
            10 => Self::Copy,
            11 => Self::Save,
            12 => Self::Exit,
            13 => Self::ImageUploader,
            14 => Self::OpenApp,
            15 => Self::Pixelate,
            16 => Self::Redo,
            17 => Self::Pin,
            18 => Self::Text,
            19 => Self::CircleCount,
            20 => Self::SizeIncrease,
            21 => Self::SizeDecrease,
            22 => Self::Invert,
            23 => Self::Accept,
            24 => Self::Cancel,
            _ => return None,
        })
    }

    /// All creatable button tools shown by default (original
    /// `CaptureToolButton::iterableButtonTypes`, without the Imgur entry,
    /// which only exists in `ENABLE_IMGUR` builds). `Cancel` is a shortcut
    /// action, not a button, and is excluded just like in the original.
    #[must_use]
    pub fn iterable_button_types() -> Vec<Self> {
        use ToolType as T;
        vec![
            T::Pencil,
            T::Drawer,
            T::Arrow,
            T::Selection,
            T::Rectangle,
            T::Circle,
            T::Marker,
            T::Text,
            T::CircleCount,
            T::Pixelate,
            T::Invert,
            T::MoveSelection,
            T::Undo,
            T::Redo,
            T::Copy,
            T::Save,
            T::Exit,
            T::OpenApp,
            T::Pin,
            T::SizeIncrease,
            T::SizeDecrease,
            T::Accept,
        ]
    }

    /// Display priority order (original `buttonTypeOrder` map). Tools not
    /// listed sort last, as in the original comparator.
    #[must_use]
    pub fn button_priority_order() -> Vec<Self> {
        use ToolType as T;
        vec![
            T::Pencil,
            T::Drawer,
            T::Arrow,
            T::Selection,
            T::Rectangle,
            T::Circle,
            T::Marker,
            T::Text,
            T::Pixelate,
            T::Invert,
            T::CircleCount,
            T::MoveSelection,
            T::Undo,
            T::Redo,
            T::Copy,
            T::Save,
            T::Accept,
            T::OpenApp,
            T::Exit,
            T::Pin,
            T::SizeIncrease,
            T::SizeDecrease,
        ]
    }

    /// Whether this tool draws a two-point shape (original
    /// `AbstractTwoPointTool` family), a freehand path, or performs an
    /// immediate action. Drives both editor interaction and rendering.
    #[must_use]
    pub const fn kind(self) -> ToolKind {
        match self {
            Self::Pencil => ToolKind::Path,
            Self::Drawer
            | Self::Arrow
            | Self::Rectangle
            | Self::Circle
            | Self::CircleCount
            | Self::Marker
            | Self::Pixelate
            | Self::Invert
            | Self::Selection => ToolKind::TwoPoint,
            Self::Text => ToolKind::Text,
            _ => ToolKind::Action,
        }
    }

    /// Stable machine name used in the `[Shortcuts]` config group
    /// (original `TYPE_PENCIL`, `TYPE_DRAWER`, ... table).
    #[must_use]
    pub const fn config_name(self) -> &'static str {
        match self {
            Self::Pencil => "TYPE_PENCIL",
            Self::Drawer => "TYPE_DRAWER",
            Self::Arrow => "TYPE_ARROW",
            Self::Selection => "TYPE_SELECTION",
            Self::Rectangle => "TYPE_RECTANGLE",
            Self::Circle => "TYPE_CIRCLE",
            Self::Marker => "TYPE_MARKER",
            Self::MoveSelection => "TYPE_MOVESELECTION",
            Self::Undo => "TYPE_UNDO",
            Self::Copy => "TYPE_COPY",
            Self::Save => "TYPE_SAVE",
            Self::Exit => "TYPE_EXIT",
            Self::ImageUploader => "TYPE_IMAGEUPLOADER",
            Self::OpenApp => "TYPE_OPEN_APP",
            Self::Pixelate => "TYPE_PIXELATE",
            Self::Redo => "TYPE_REDO",
            Self::Pin => "TYPE_PIN",
            Self::Text => "TYPE_TEXT",
            Self::CircleCount => "TYPE_CIRCLECOUNT",
            Self::SizeIncrease => "TYPE_SIZEINCREASE",
            Self::SizeDecrease => "TYPE_SIZEDECREASE",
            Self::Invert => "TYPE_INVERT",
            Self::Accept => "TYPE_ACCEPT",
            Self::Cancel => "TYPE_CANCEL",
        }
    }
}

/// Interaction family of a tool (original abstract base classes).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ToolKind {
    /// Freehand path through pointer points (Pencil).
    Path,
    /// Shape defined by press point and current point (`TwoPoint` family).
    TwoPoint,
    /// Text entry widget (Text).
    Text,
    /// Immediate action with no persistent drawing (buttons).
    Action,
}
