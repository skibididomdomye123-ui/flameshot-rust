//! Pure editor state machine — the headless-testable core of the GUI,
//! mirroring `CaptureWidget`'s responsibilities: selection region,
//! annotation objects, undo/redo, tool size/colour, keyboard actions.
//!
//! The egui shell (`crate::app`) is a thin translation layer from pointer
//! events to the calls here, so every behaviour below is verified without
//! a display. Coordinates are image pixels unless noted.

use crate::annotation::Annotation;
use flameshot_core::{Config, Region, Rgb, ToolType};
use flameshot_pixels::ImageBuffer;

/// Map a pointer position (in points/pixels of the window) into image
/// coordinates for an image displayed at `origin` with `scale`
/// (display pixels per image pixel), clamped to the image bounds —
/// the conversion the editor performs for every pointer event.
#[must_use]
pub fn map_pointer(
    pos: (f64, f64),
    origin: (f64, f64),
    scale: f64,
    image_width: u32,
    image_height: u32,
) -> (i32, i32) {
    let scale = if scale == 0.0 { 1.0 } else { scale };
    let x = ((pos.0 - origin.0) / scale).floor() as i32;
    let y = ((pos.1 - origin.1) / scale).floor() as i32;
    (
        x.clamp(0, image_width.saturating_sub(1).min(i32::MAX as u32) as i32),
        y.clamp(
            0,
            image_height.saturating_sub(1).min(i32::MAX as u32) as i32,
        ),
    )
}

/// Snap a coordinate to the nearest grid multiple (original grid mode).
#[must_use]
pub fn snap_to_grid(value: i32, grid: i32) -> i32 {
    if grid <= 1 {
        return value;
    }
    (value + grid / 2).div_euclid(grid).saturating_mul(grid)
}

/// UV rectangle (u0, v0, u1, v1) of the magnifier window centred at
/// image pixel `(cx, cy)` with half-size `half`, clamped to the image.
#[must_use]
pub fn magnifier_uv(cx: i32, cy: i32, half: i32, width: u32, height: u32) -> (f32, f32, f32, f32) {
    let (w, h) = (width.max(1) as i32, height.max(1) as i32);
    let x0 = (cx - half).clamp(0, w);
    let y0 = (cy - half).clamp(0, h);
    let x1 = (cx + half).clamp(0, w);
    let y1 = (cy + half).clamp(0, h);
    (
        x0 as f32 / w as f32,
        y0 as f32 / h as f32,
        x1 as f32 / w as f32,
        y1 as f32 / h as f32,
    )
}

/// In-progress pointer gesture.
#[derive(Debug, Clone)]
enum Gesture {
    /// Freehand path being drawn.
    Path { points: Vec<(i32, i32)> },
    /// Two-point shape anchored at the press point.
    TwoPoint {
        start: (i32, i32),
        current: (i32, i32),
    },
    /// Moving the selection rectangle.
    DragSelection {
        start: (i32, i32),
        current: (i32, i32),
    },
    /// Dragging an existing selection by its grab offset.
    MoveSelection { dx: i32, dy: i32 },
    /// Dragging an existing annotation object.
    MoveAnnotation { index: usize, last: (i32, i32) },
}

/// Editor state over one captured screenshot.
#[derive(Debug)]
pub struct EditorState {
    capture: ImageBuffer,
    selection: Option<Region>,
    annotations: Vec<Annotation>,
    redo_stack: Vec<Annotation>,
    active_tool: ToolType,
    colour: Rgb,
    thickness: i32,
    pixelate_size: i32,
    marker_size: i32,
    font_size: i32,
    undo_limit: i32,
    accept_on_select: bool,
    selected_annotation: Option<usize>,
    circle_count_next: u32,
    gesture: Option<Gesture>,
    /// Position at which a text annotation is being composed, if any.
    pub pending_text_at: Option<(i32, i32)>,
}

impl EditorState {
    /// New editor over `capture` with tool defaults from `config`
    /// (draw colour, shared thickness, pixelate size).
    #[must_use]
    pub fn new(capture: ImageBuffer, config: &Config) -> Self {
        let colour = config
            .draw_color()
            .map_or(Rgb::RED, |(r, g, b)| Rgb::new(r, g, b));
        Self {
            capture,
            selection: None,
            annotations: Vec::new(),
            redo_stack: Vec::new(),
            active_tool: ToolType::Selection,
            colour,
            thickness: config.draw_thickness().clamp(1, 500),
            pixelate_size: config.draw_pixelate_size().clamp(1, 256),
            marker_size: config.draw_marker_size().clamp(1, 500),
            font_size: config.draw_font_size(),
            undo_limit: config.undo_limit(),
            accept_on_select: false,
            selected_annotation: None,
            circle_count_next: 1,
            gesture: None,
            pending_text_at: None,
        }
    }

    /// The underlying screenshot.
    #[must_use]
    pub fn capture(&self) -> &ImageBuffer {
        &self.capture
    }

    /// Current selection region, if the user has made one.
    #[must_use]
    pub fn selection(&self) -> Option<Region> {
        self.selection
    }

    /// Set (or replace) the selection region.
    pub fn set_selection(&mut self, region: Region) {
        self.selection = Some(region.normalized());
    }

    /// Selection, or the whole image when nothing is selected
    /// (original: accepting with no selection exports the desktop).
    #[must_use]
    pub fn selection_or_full(&self) -> Region {
        self.selection.unwrap_or(Region {
            x: 0,
            y: 0,
            width: self.capture.width() as i32,
            height: self.capture.height() as i32,
        })
    }

    /// Drawn annotations in drawing order.
    #[must_use]
    pub fn annotations(&self) -> &[Annotation] {
        &self.annotations
    }

    /// Active tool.
    #[must_use]
    pub fn active_tool(&self) -> ToolType {
        self.active_tool
    }

    /// Select the active tool (clears any in-progress gesture).
    pub fn set_tool(&mut self, tool: ToolType) {
        self.active_tool = tool;
        self.gesture = None;
    }

    /// Current drawing colour.
    #[must_use]
    pub fn colour(&self) -> Rgb {
        self.colour
    }

    /// Set the drawing colour (applies to subsequent annotations).
    pub fn set_colour(&mut self, colour: Rgb) {
        self.colour = colour;
    }

    /// Current stroke thickness.
    #[must_use]
    pub fn thickness(&self) -> i32 {
        self.thickness
    }

    /// Set stroke thickness (clamped to a sane range; a hostile config
    /// value such as 1000000 must not hang the rasteriser).
    pub fn set_thickness(&mut self, thickness: i32) {
        self.thickness = thickness.clamp(1, 500);
    }

    /// Pixelate block size for subsequent pixelate annotations.
    pub fn set_pixelate_size(&mut self, size: i32) {
        self.pixelate_size = size.clamp(1, 256);
    }

    /// Enable `--accept-on-select`: finish as soon as a selection exists.
    pub fn set_accept_on_select(&mut self, accept: bool) {
        self.accept_on_select = accept;
    }

    /// True when accept-on-select is armed and a selection exists
    /// (the shell finishes the capture, mirroring the original).
    #[must_use]
    pub fn should_auto_accept(&self) -> bool {
        self.accept_on_select && self.selection.is_some()
    }

    /// Pointer pressed at image coordinates.
    pub fn pointer_press(&mut self, x: i32, y: i32) {
        if self.active_tool == ToolType::MoveSelection {
            if let Some(sel) = self.selection {
                self.gesture = Some(Gesture::MoveSelection {
                    dx: x - sel.x,
                    dy: y - sel.y,
                });
            }
            return;
        }
        if self.active_tool == ToolType::Selection {
            if let Some(index) = self.select_at(x, y) {
                self.gesture = Some(Gesture::MoveAnnotation {
                    index,
                    last: (x, y),
                });
                return;
            }
        }
        match self.active_tool.kind() {
            flameshot_core::ToolKind::Path => {
                self.gesture = Some(Gesture::Path {
                    points: vec![(x, y)],
                });
            }
            flameshot_core::ToolKind::TwoPoint => {
                self.gesture = Some(Gesture::TwoPoint {
                    start: (x, y),
                    current: (x, y),
                });
            }
            flameshot_core::ToolKind::Text => {
                self.pending_text_at = Some((x, y));
            }
            flameshot_core::ToolKind::Action => {}
        }
        if self.active_tool == ToolType::Selection {
            self.gesture = Some(Gesture::DragSelection {
                start: (x, y),
                current: (x, y),
            });
        }
        if self.active_tool == ToolType::CircleCount {
            // Original creates the bubble on press and numbers it.
            self.push_annotation(Annotation::CircleCount {
                x,
                y,
                radius: 14,
                count: self.circle_count_next,
                colour: self.colour,
                contrast: Rgb::new(255, 255, 255),
            });
            self.circle_count_next += 1;
        }
    }

    /// Pointer moved (during a gesture).
    pub fn pointer_move(&mut self, x: i32, y: i32) {
        if let Some(Gesture::MoveAnnotation { index, last }) = self.gesture {
            let (dx, dy) = (x - last.0, y - last.1);
            if let Some(annotation) = self.annotations.get_mut(index) {
                annotation.translate(dx, dy);
            }
            self.gesture = Some(Gesture::MoveAnnotation {
                index,
                last: (x, y),
            });
            return;
        }
        if let Some(Gesture::MoveSelection { dx, dy }) = self.gesture {
            if let Some(sel) = &mut self.selection {
                sel.x = x - dx;
                sel.y = y - dy;
            }
            return;
        }
        match &mut self.gesture {
            Some(Gesture::Path { points }) => {
                if points.last() != Some(&(x, y)) {
                    points.push((x, y));
                }
            }
            Some(Gesture::TwoPoint { current, .. } | Gesture::DragSelection { current, .. }) => {
                *current = (x, y);
            }
            // Handled by the pre-checks above.
            Some(Gesture::MoveSelection { .. } | Gesture::MoveAnnotation { .. }) | None => {}
        }
    }

    /// Pointer released: finish the gesture into a selection or annotation.
    pub fn pointer_release(&mut self, x: i32, y: i32) {
        let Some(gesture) = self.gesture.take() else {
            return;
        };
        match gesture {
            Gesture::DragSelection { start, .. } => {
                let region = Region {
                    x: start.0,
                    y: start.1,
                    width: x - start.0,
                    height: y - start.1,
                }
                .normalized();
                if region.width > 0 && region.height > 0 {
                    self.selection = Some(region);
                }
            }
            Gesture::MoveSelection { .. } | Gesture::MoveAnnotation { .. } => {}
            Gesture::Path { mut points } => {
                if points.last() != Some(&(x, y)) {
                    points.push((x, y));
                }
                if !points.is_empty() {
                    self.push_annotation(Annotation::Pencil {
                        points,
                        colour: self.colour,
                        thickness: self.thickness,
                    });
                }
            }
            Gesture::TwoPoint { start, .. } => {
                if let Some(a) = self.two_point_annotation(start, (x, y)) {
                    self.push_annotation(a);
                }
            }
        }
    }

    fn two_point_annotation(&self, a: (i32, i32), b: (i32, i32)) -> Option<Annotation> {
        let (colour, thickness) = (self.colour, self.thickness);
        Some(match self.active_tool {
            ToolType::Drawer => Annotation::Line {
                a,
                b,
                colour,
                thickness,
            },
            ToolType::Arrow => Annotation::Arrow {
                a,
                b,
                colour,
                thickness,
            },
            ToolType::Rectangle | ToolType::Selection => Annotation::Rectangle {
                x: a.0,
                y: a.1,
                width: b.0 - a.0,
                height: b.1 - a.1,
                colour,
                thickness,
            },
            ToolType::Circle => Annotation::Ellipse {
                x: a.0,
                y: a.1,
                width: b.0 - a.0,
                height: b.1 - a.1,
                colour,
                thickness,
            },
            ToolType::Marker => Annotation::Marker {
                a,
                b,
                colour,
                thickness: self.marker_size,
            },
            ToolType::Pixelate => Annotation::Pixelate {
                x: a.0,
                y: a.1,
                width: b.0 - a.0,
                height: b.1 - a.1,
                block: self.pixelate_size,
            },
            ToolType::Invert => Annotation::Invert {
                x: a.0,
                y: a.1,
                width: b.0 - a.0,
                height: b.1 - a.1,
            },
            _ => return None,
        })
    }

    fn push_annotation(&mut self, annotation: Annotation) {
        // Configured undo limit (0 = unlimited, like QUndoStack): drop
        // the oldest annotations beyond the cap.
        if self.undo_limit > 0 {
            while self.annotations.len() >= self.undo_limit as usize {
                self.annotations.remove(0);
            }
        }
        self.annotations.push(annotation);
        self.redo_stack.clear();
    }

    /// Add a text annotation at the pending position (GUI text input
    /// calls this on commit; original commits with `Ctrl+Return`).
    pub fn add_text(&mut self, x: i32, y: i32, text: &str) {
        if text.is_empty() {
            return;
        }
        self.push_annotation(Annotation::Text {
            x,
            y,
            text: text.to_string(),
            colour: self.colour,
            size: self.font_size,
        });
        self.pending_text_at = None;
    }

    /// Undo the last annotation. Returns false when nothing to undo.
    pub fn undo(&mut self) -> bool {
        match self.annotations.pop() {
            Some(a) => {
                self.redo_stack.push(a);
                true
            }
            None => false,
        }
    }

    /// Redo the last undone annotation.
    pub fn redo(&mut self) -> bool {
        match self.redo_stack.pop() {
            Some(a) => {
                self.annotations.push(a);
                true
            }
            None => false,
        }
    }

    /// Index of the currently selected annotation object, if any.
    #[must_use]
    pub fn selected_annotation(&self) -> Option<usize> {
        self.selected_annotation
    }

    /// Select the topmost annotation containing image point `(x, y)`.
    pub fn select_at(&mut self, x: i32, y: i32) -> Option<usize> {
        let found = self
            .annotations
            .iter()
            .rposition(|a| a.bounding_region().contains(x, y));
        self.selected_annotation = found;
        found
    }

    /// Delete the annotation at `index` (layers panel). Selection
    /// indices are adjusted to stay valid.
    pub fn delete_at(&mut self, index: usize) -> bool {
        if index >= self.annotations.len() {
            return false;
        }
        self.annotations.remove(index);
        self.redo_stack.clear();
        match self.selected_annotation {
            Some(sel) if sel == index => self.selected_annotation = None,
            Some(sel) if sel > index => self.selected_annotation = Some(sel - 1),
            _ => {}
        }
        true
    }

    /// Move an annotation within the layer order by `delta` positions
    /// (-1 = towards background, +1 = towards foreground).
    pub fn move_annotation(&mut self, index: usize, delta: i32) -> bool {
        if index >= self.annotations.len() || delta == 0 {
            return false;
        }
        let target = index as i32 + delta;
        if target < 0 || target as usize >= self.annotations.len() {
            return false;
        }
        self.annotations.swap(index, target as usize);
        if let Some(sel) = self.selected_annotation {
            if sel == index {
                self.selected_annotation = Some(target as usize);
            } else if sel == target as usize {
                self.selected_annotation = Some(index);
            }
        }
        true
    }

    /// Delete the selected annotation, or the most recent one when
    /// nothing is selected (original Delete-key behaviour, simplified).
    pub fn delete_current(&mut self) -> bool {
        if let Some(sel) = self.selected_annotation {
            if sel < self.annotations.len() {
                return self.delete_at(sel);
            }
            self.selected_annotation = None;
        }
        self.annotations.pop().is_some()
    }

    /// Move the selection by a pixel delta (arrow-key nudging).
    pub fn move_selection(&mut self, dx: i32, dy: i32) {
        if let Some(s) = &mut self.selection {
            s.x += dx;
            s.y += dy;
        }
    }

    /// Resize the selection by adjusting its right/bottom edges
    /// (Shift+arrows in the original), clamped to at least 1x1.
    pub fn resize_selection(&mut self, dw: i32, dh: i32) {
        if let Some(s) = &mut self.selection {
            s.width = (s.width + dw).max(1);
            s.height = (s.height + dh).max(1);
        }
    }

    /// Symmetrically resize the selection around its centre
    /// (Ctrl+Shift+arrows in the original, 2px steps there).
    pub fn sym_resize_selection(&mut self, dw: i32, dh: i32) {
        if let Some(s) = &mut self.selection {
            let half_w = dw / 2;
            let half_h = dh / 2;
            s.x -= half_w;
            s.y -= half_h;
            s.width = (s.width + dw).max(1);
            s.height = (s.height + dh).max(1);
            if dw % 2 != 0 {
                s.x -= 1;
            }
            if dh % 2 != 0 {
                s.y -= 1;
            }
        }
    }

    /// Cancel the current selection (Ctrl+Backspace in the original).
    pub fn cancel_selection(&mut self) {
        self.selection = None;
        self.gesture = None;
        self.pending_text_at = None;
    }

    /// Change signature of the in-progress gesture (for texture refresh).
    #[must_use]
    pub fn gesture_signature(&self) -> Option<(usize, (i32, i32))> {
        match &self.gesture {
            Some(Gesture::Path { points }) => points.last().map(|last| (points.len(), *last)),
            Some(Gesture::TwoPoint { current, .. } | Gesture::DragSelection { current, .. }) => {
                Some((usize::MAX, *current))
            }
            Some(Gesture::MoveSelection { .. }) => Some((usize::MAX, (0, 0))),
            Some(Gesture::MoveAnnotation { last, .. }) => Some((usize::MAX, *last)),
            None => None,
        }
    }

    /// In-progress shape preview endpoints, for the GUI overlay.
    #[must_use]
    pub fn gesture_preview(&self) -> Option<((i32, i32), (i32, i32))> {
        match &self.gesture {
            Some(
                Gesture::TwoPoint { start, current } | Gesture::DragSelection { start, current },
            ) => Some((*start, *current)),
            _ => None,
        }
    }

    /// Render the full screenshot with all annotations applied.
    #[must_use]
    pub fn render(&self) -> ImageBuffer {
        let mut img = self.capture.clone();
        for a in &self.annotations {
            a.render(&mut img);
        }
        if let Some(Gesture::Path { points }) = &self.gesture {
            img.draw_path(points, self.colour, self.thickness);
        }
        img
    }

    /// Annotated image cropped to the selection (or the full capture
    /// when nothing is selected). `None` only for an empty crop.
    #[must_use]
    pub fn cropped_result(&self) -> Option<ImageBuffer> {
        let rendered = self.render();
        let sel = self.selection_or_full();
        rendered.crop(sel.x, sel.y, sel.width, sel.height)
    }
}

/// Action bound to a keyboard shortcut in the editor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyboardAction {
    /// Activate a tool.
    SetTool(ToolType),
    /// Undo last modification.
    Undo,
    /// Redo.
    Redo,
    /// Copy selection to clipboard.
    Copy,
    /// Save selection to file.
    Save,
    /// Exit without capturing.
    Exit,
    /// Accept/capture the selection.
    Accept,
    /// Cancel the current selection.
    CancelSelection,
    /// Move selection by (dx, dy) pixels.
    MoveSelection(i32, i32),
    /// Resize selection by (dw, dh).
    ResizeSelection(i32, i32),
    /// Symmetrically resize selection by (dw, dh).
    SymResizeSelection(i32, i32),
    /// Select the whole image.
    SelectAll,
    /// Toggle the side panel.
    TogglePanel,
    /// Start the colour picker.
    GrabColor,
    /// Delete the current tool object.
    DeleteCurrent,
    /// Open with another application.
    OpenApp,
    /// Upload (unsupported in this build; see PARITY).
    Upload,
}

fn normalize_key(s: &str) -> String {
    // Modifiers are rank-sorted (ctrl, alt, shift, meta) so that e.g.
    // "Meta+Shift+x" (config) and "Shift+Meta+X" (shell) compare equal.
    let rank = |p: &str| match p {
        "ctrl" => 0,
        "alt" => 1,
        "shift" => 2,
        "meta" => 3,
        _ => 4,
    };
    let mut parts: Vec<String> = s
        .split('+')
        .map(|part| {
            let p = part.trim().to_ascii_lowercase();
            match p.as_str() {
                "ctrl" | "control" => "ctrl".to_string(),
                "alt" => "alt".to_string(),
                "shift" => "shift".to_string(),
                "meta" | "cmd" | "command" | "win" | "super" => "meta".to_string(),
                "escape" | "esc" => "escape".to_string(),
                "return" | "enter" => "return".to_string(),
                "space" => "space".to_string(),
                "backspace" => "backspace".to_string(),
                other => other.to_string(),
            }
        })
        .collect();
    parts.sort_by_key(|p| rank(p));
    parts.join("+")
}

/// Resolve a pressed key (canonical form like `Ctrl+Shift+Z`, `P`,
/// `Shift+Left`) to an editor action using the configured bindings.
/// Hard-coded original behaviour: `Escape` exits (not a configurable
/// binding in the original either — `TYPE_CANCEL` is Ctrl+Backspace).
#[must_use]
pub fn action_for_pressed(pressed: &str, config: &Config) -> Option<KeyboardAction> {
    let pressed = normalize_key(pressed);
    if pressed == "escape" {
        return Some(KeyboardAction::Exit);
    }
    let bindings: &[(&str, KeyboardAction)] = &[
        ("TYPE_UNDO", KeyboardAction::Undo),
        ("TYPE_REDO", KeyboardAction::Redo),
        ("TYPE_COPY", KeyboardAction::Copy),
        ("TYPE_SAVE", KeyboardAction::Save),
        ("TYPE_EXIT", KeyboardAction::Exit),
        ("TYPE_ACCEPT", KeyboardAction::Accept),
        ("TYPE_CANCEL", KeyboardAction::CancelSelection),
        ("TYPE_COMMIT_CURRENT_TOOL", KeyboardAction::Accept),
        ("TYPE_TOGGLE_PANEL", KeyboardAction::TogglePanel),
        ("TYPE_GRAB_COLOR", KeyboardAction::GrabColor),
        ("TYPE_DELETE_CURRENT_TOOL", KeyboardAction::DeleteCurrent),
        ("TYPE_CLOSE_ACTIVE_PIN_WINDOW", KeyboardAction::Exit),
        ("TYPE_SELECT_ALL", KeyboardAction::SelectAll),
        ("TYPE_MOVE_LEFT", KeyboardAction::MoveSelection(-1, 0)),
        ("TYPE_MOVE_RIGHT", KeyboardAction::MoveSelection(1, 0)),
        ("TYPE_MOVE_UP", KeyboardAction::MoveSelection(0, -1)),
        ("TYPE_MOVE_DOWN", KeyboardAction::MoveSelection(0, 1)),
        ("TYPE_RESIZE_LEFT", KeyboardAction::ResizeSelection(-1, 0)),
        ("TYPE_RESIZE_RIGHT", KeyboardAction::ResizeSelection(1, 0)),
        ("TYPE_RESIZE_UP", KeyboardAction::ResizeSelection(0, -1)),
        ("TYPE_RESIZE_DOWN", KeyboardAction::ResizeSelection(0, 1)),
        (
            "TYPE_SYM_RESIZE_LEFT",
            KeyboardAction::SymResizeSelection(-2, 0),
        ),
        (
            "TYPE_SYM_RESIZE_RIGHT",
            KeyboardAction::SymResizeSelection(2, 0),
        ),
        (
            "TYPE_SYM_RESIZE_UP",
            KeyboardAction::SymResizeSelection(0, -2),
        ),
        (
            "TYPE_SYM_RESIZE_DOWN",
            KeyboardAction::SymResizeSelection(0, 2),
        ),
    ];
    for (name, action) in bindings {
        if normalize_key(&config.shortcut(name)) == pressed {
            return Some(*action);
        }
    }
    // Tool bindings (TYPE_* names).
    for tool in [
        ToolType::Pencil,
        ToolType::Drawer,
        ToolType::Arrow,
        ToolType::Selection,
        ToolType::Rectangle,
        ToolType::Circle,
        ToolType::Marker,
        ToolType::Pixelate,
        ToolType::Invert,
        ToolType::Text,
        ToolType::CircleCount,
        ToolType::Pin,
        ToolType::SizeIncrease,
        ToolType::SizeDecrease,
        ToolType::MoveSelection,
    ] {
        if normalize_key(&config.shortcut(tool.config_name())) == pressed {
            return Some(if tool == ToolType::MoveSelection {
                KeyboardAction::SetTool(ToolType::MoveSelection)
            } else {
                KeyboardAction::SetTool(tool)
            });
        }
    }
    if normalize_key(&config.shortcut("TYPE_OPEN_APP")) == pressed {
        return Some(KeyboardAction::OpenApp);
    }
    if normalize_key(&config.shortcut("TYPE_IMAGEUPLOADER")) == pressed {
        return Some(KeyboardAction::Upload);
    }
    None
}
