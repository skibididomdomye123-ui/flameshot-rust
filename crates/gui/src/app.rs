//! egui shell for the editor: a thin translation layer from egui pointer
//! and keyboard events to the pure [`EditorState`] calls. All behaviour
//! (selection geometry, tool gestures, undo, shortcut map) lives in the
//! pure layer and is unit-tested there; this file only draws pixels and
//! forwards events.
//!
//! Differences from the original `CaptureWidget` overlay (documented in
//! `docs/PARITY.md`): the editor is a window showing the captured image
//! rather than a fullscreen transparent overlay over the live desktop.

use crate::editor::{EditorState, KeyboardAction};
use flameshot_core::{Config, Region, Rgb, ToolType};
use flameshot_pixels::ImageBuffer;
use std::sync::{Arc, Mutex};

/// Result handed back by the editor to the binary layer, which applies
/// the original export tasks (CLI `-p/-c/--pin/--raw` plus these flags,
/// OR-ed together exactly like editor tool buttons in the original).
#[derive(Debug, Clone)]
pub struct EditorOutcome {
    /// Annotated, cropped capture.
    pub image: ImageBuffer,
    /// Selection that was cropped (desktop logical coordinates when the
    /// editor ran over a single monitor, image coordinates otherwise).
    pub selection: Region,
    /// User pressed Save/Ctrl+S inside the editor.
    pub save: bool,
    /// User pressed Copy/Ctrl+C inside the editor.
    pub copy: bool,
    /// User pressed Pin inside the editor.
    pub pin: bool,
    /// User asked to open the capture in another app (Ctrl+O).
    pub open_app: bool,
    /// User asked to upload the capture (Imgur tool button / shortcut).
    pub upload: bool,
    /// User cancelled (Esc/Ctrl+Q); `image` is meaningless then.
    pub cancelled: bool,
}

/// Rendered-image change signature: (annotation count, selection,
/// gesture signature, colour, thickness).
type TextureSignature = (usize, Option<Region>, Option<(usize, (i32, i32))>, Rgb, i32);

/// egui application hosting one [`EditorState`].
pub struct EditorApp {
    state: EditorState,
    config: Config,
    texture: Option<egui::TextureHandle>,
    last_signature: Option<TextureSignature>,
    pending_text: String,
    text_focused: bool,
    status: String,
    show_layers: bool,
    grid_enabled: bool,
    /// True when embedded in the daemon app (no viewport close on finish).
    pub embedded: bool,
    /// Set when the editor has produced its outcome.
    pub finished: bool,
    /// The produced outcome, once finished.
    pub outcome: Option<EditorOutcome>,
    slot: Option<Arc<Mutex<Option<EditorOutcome>>>>,
}

impl EditorApp {
    /// New editor app over a captured image.
    #[must_use]
    pub fn new(capture: ImageBuffer, config: Config, initial_selection: Option<Region>) -> Self {
        let mut state = EditorState::new(capture, &config);
        if let Some(sel) = initial_selection {
            state.set_selection(sel);
        }
        let status = if config.show_help() {
            "Drag to select. P pencil, D line, A arrow, R rectangle, C circle, \
             M marker, T text, B pixelate. Ctrl+C copy, Ctrl+S save, Esc exit."
                .to_string()
        } else {
            String::new()
        };
        Self {
            state,
            config,
            texture: None,
            last_signature: None,
            pending_text: String::new(),
            text_focused: false,
            status,
            show_layers: false,
            grid_enabled: false,
            embedded: false,
            finished: false,
            outcome: None,
            slot: None,
        }
    }

    // Outcome flags mirror EditorOutcome fields one-to-one.
    #[allow(clippy::fn_params_excessive_bools, clippy::too_many_arguments)]
    fn finish(
        &mut self,
        ctx: &egui::Context,
        save: bool,
        copy: bool,
        pin: bool,
        open_app: bool,
        cancelled: bool,
        upload: bool,
    ) {
        if self.finished {
            return;
        }
        let image = if cancelled {
            self.state.render()
        } else {
            self.state
                .cropped_result()
                .unwrap_or_else(|| self.state.render())
        };
        let selection = self.state.selection_or_full();
        let outcome = EditorOutcome {
            image,
            selection,
            save,
            copy,
            pin,
            open_app,
            upload,
            cancelled,
        };
        if let Some(slot) = &self.slot {
            if let Ok(mut guard) = slot.lock() {
                *guard = Some(outcome.clone());
            }
        }
        self.outcome = Some(outcome);
        self.finished = true;
        if !self.embedded {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }

    fn handle_action(&mut self, ctx: &egui::Context, action: KeyboardAction) {
        match action {
            KeyboardAction::SetTool(tool) => match tool {
                // Original Pin/Size tools act immediately on press.
                ToolType::Pin => self.finish(ctx, false, false, true, false, false, false),
                ToolType::SizeIncrease => {
                    let t = self.state.thickness() + 1;
                    self.state.set_thickness(t);
                }
                ToolType::SizeDecrease => {
                    let t = self.state.thickness() - 1;
                    self.state.set_thickness(t);
                }
                other => self.state.set_tool(other),
            },
            KeyboardAction::Undo => {
                self.state.undo();
            }
            KeyboardAction::Redo => {
                self.state.redo();
            }
            KeyboardAction::Copy => self.finish(ctx, false, true, false, false, false, false),
            KeyboardAction::Save => self.finish(ctx, true, false, false, false, false, false),
            KeyboardAction::Accept => self.finish(ctx, false, false, false, false, false, false),
            KeyboardAction::Exit => self.finish(ctx, false, false, false, false, true, false),
            KeyboardAction::CancelSelection => self.state.cancel_selection(),
            KeyboardAction::MoveSelection(dx, dy) => self.state.move_selection(dx, dy),
            KeyboardAction::ResizeSelection(dw, dh) => self.state.resize_selection(dw, dh),
            KeyboardAction::SymResizeSelection(dw, dh) => self.state.sym_resize_selection(dw, dh),
            KeyboardAction::SelectAll => {
                let full = self.state.selection_or_full();
                self.state.set_selection(full);
            }
            KeyboardAction::TogglePanel => {
                self.show_layers = !self.show_layers;
            }
            KeyboardAction::GrabColor => {
                self.status = "use the colour picker in the toolbar".into();
            }
            KeyboardAction::DeleteCurrent => {
                self.state.delete_current();
            }
            KeyboardAction::OpenApp => self.finish(ctx, false, false, false, true, false, false),
            KeyboardAction::Upload => self.finish(ctx, false, false, false, false, false, true),
        }
    }

    fn pressed_keys(ctx: &egui::Context) -> Vec<String> {
        ctx.input(|input| {
            let mut out = Vec::new();
            for key in egui::Key::ALL {
                if input.key_pressed(*key) {
                    out.push(canonical_key(*key, input.modifiers));
                }
            }
            out
        })
    }

    fn toolbar(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        ui.horizontal_wrapped(|ui| {
            for tool in self.config.buttons() {
                let label = format!("{tool:?}");
                if ui
                    .selectable_label(self.state.active_tool() == tool, label)
                    .clicked()
                {
                    self.state.set_tool(tool);
                }
            }
        });
        ui.horizontal(|ui| {
            let current = self.state.colour();
            let mut srgb = [current.r, current.g, current.b];
            if ui.color_edit_button_srgb(&mut srgb).changed() {
                self.state.set_colour(Rgb::new(srgb[0], srgb[1], srgb[2]));
            }
            let mut thickness = self.state.thickness();
            if ui
                .add(egui::Slider::new(&mut thickness, 1..=40).text("size"))
                .changed()
            {
                self.state.set_thickness(thickness);
            }
            if ui.button("Undo").clicked() {
                self.state.undo();
            }
            if ui.button("Redo").clicked() {
                self.state.redo();
            }
            if ui.button("Copy").clicked() {
                self.finish(ctx, false, true, false, false, false, false);
            }
            if ui.button("Save").clicked() {
                self.finish(ctx, true, false, false, false, false, false);
            }
            if ui.button("Pin").clicked() {
                self.finish(ctx, false, false, true, false, false, false);
            }
            if ui.button("Upload").clicked() {
                self.finish(ctx, false, false, false, false, false, true);
            }
            if ui.button("Layers").clicked() {
                self.show_layers = !self.show_layers;
            }
            ui.checkbox(&mut self.grid_enabled, "Grid");
            if let Some(sel) = self.state.selection() {
                ui.label(format!("{}x{}+{}+{}", sel.width, sel.height, sel.x, sel.y));
            }
            if ui.button("Accept").clicked() {
                self.finish(ctx, false, false, false, false, false, false);
            }
            if ui.button("Cancel").clicked() {
                self.finish(ctx, false, false, false, false, true, false);
            }
            if !self.status.is_empty() {
                ui.label(&self.status);
            }
        });
    }

    /// One egui frame. Used both standalone and embedded in the daemon.
    #[allow(clippy::too_many_lines)] // one frame: keyboard, toolbar, canvas, gestures
    pub fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        if self.finished {
            return;
        }
        let ctx = ui.ctx().clone();

        // Keyboard (unless composing text; Ctrl+Return commits text,
        // mirroring the original TYPE_COMMIT_CURRENT_TOOL binding).
        let pressed = Self::pressed_keys(&ctx);
        for key in &pressed {
            let committing_text =
                self.state.pending_text_at.is_some() && key.eq_ignore_ascii_case("ctrl+return");
            if committing_text {
                if let Some((x, y)) = self.state.pending_text_at {
                    let text = self.pending_text.clone();
                    self.state.add_text(x, y, &text);
                    self.pending_text.clear();
                }
                continue;
            }
            if self.text_focused {
                continue;
            }
            if let Some(action) = crate::editor::action_for_pressed(key, &self.config) {
                self.handle_action(&ctx, action);
                if self.finished {
                    return;
                }
            }
        }

        // --accept-on-select with a preset/initial selection finishes
        // immediately (original: geometrySettled closes the capture).
        if self.state.should_auto_accept() {
            self.finish(&ctx, false, false, false, false, false, false);
            return;
        }

        ui.vertical(|ui| {
            self.toolbar(ui, &ctx);

            if self.show_layers {
                #[derive(Clone, Copy)]
                enum LayerAction {
                    Delete(usize),
                    Move(usize, i32),
                }
                let mut pending: Option<LayerAction> = None;
                ui.vertical(|ui| {
                    ui.label("Layers (topmost first):");
                    for (idx, ann) in self.state.annotations().iter().enumerate().rev() {
                        ui.horizontal(|ui| {
                            ui.label(format!("#{} {:?}", idx + 1, ann.tool_type()));
                            if ui.button("Del").clicked() {
                                pending = Some(LayerAction::Delete(idx));
                            }
                            if ui.button("Up").clicked() {
                                pending = Some(LayerAction::Move(idx, 1));
                            }
                            if ui.button("Down").clicked() {
                                pending = Some(LayerAction::Move(idx, -1));
                            }
                        });
                    }
                });
                match pending {
                    Some(LayerAction::Delete(i)) => {
                        self.state.delete_at(i);
                    }
                    Some(LayerAction::Move(i, d)) => {
                        self.state.move_annotation(i, d);
                    }
                    None => {}
                }
            }

            if self.state.pending_text_at.is_some() {
                ui.horizontal(|ui| {
                    ui.label("Text:");
                    let resp = ui.add(egui::TextEdit::singleline(&mut self.pending_text));
                    self.text_focused = resp.has_focus();
                    if ui.button("Add").clicked() {
                        if let Some((x, y)) = self.state.pending_text_at {
                            let text = self.pending_text.clone();
                            self.state.add_text(x, y, &text);
                            self.pending_text.clear();
                        }
                    }
                });
            }

            let available = ui.available_size();
            let (rect, response) = ui.allocate_exact_size(available, egui::Sense::drag());
            let img_w = self.state.capture().width().max(1);
            let img_h = self.state.capture().height().max(1);
            let scale = (rect.width() / img_w as f32)
                .min(rect.height() / img_h as f32)
                .max(0.01);
            let display_size = egui::vec2(img_w as f32 * scale, img_h as f32 * scale);
            let origin = rect.center() - display_size / 2.0;
            let display_rect = egui::Rect::from_min_size(origin, display_size);
            let grid_on = self.grid_enabled;
            let snap = |x: i32, y: i32| {
                if grid_on {
                    (
                        crate::editor::snap_to_grid(x, 10),
                        crate::editor::snap_to_grid(y, 10),
                    )
                } else {
                    (x, y)
                }
            };

            // Texture refresh when the rendered image changed.
            let gesture_sig = self.state.gesture_signature();
            let signature = (
                self.state.annotations().len(),
                self.state.selection(),
                gesture_sig,
                self.state.colour(),
                self.state.thickness(),
            );
            if self.last_signature != Some(signature) {
                self.last_signature = Some(signature);
                let rendered = self.state.render();
                let color_image = egui::ColorImage::from_rgba_unmultiplied(
                    [img_w as usize, img_h as usize],
                    &rendered.to_rgba_bytes(),
                );
                match &mut self.texture {
                    Some(handle) => handle.set(color_image, egui::TextureOptions::default()),
                    None => {
                        self.texture = Some(ctx.load_texture(
                            "flameshot-capture",
                            color_image,
                            egui::TextureOptions::default(),
                        ));
                    }
                }
            }
            if let Some(texture) = &self.texture {
                ui.painter().image(
                    texture.id(),
                    display_rect,
                    egui::Rect::from_min_max(egui::Pos2::ZERO, egui::Pos2::new(1.0, 1.0)),
                    egui::Color32::WHITE,
                );
            }

            // Selection outline.
            if let Some(sel) = self.state.selection() {
                let p1 = egui::Pos2::new(
                    origin.x + sel.x as f32 * scale,
                    origin.y + sel.y as f32 * scale,
                );
                let p2 = egui::Pos2::new(
                    origin.x + (sel.x + sel.width) as f32 * scale,
                    origin.y + (sel.y + sel.height) as f32 * scale,
                );
                let r = egui::Rect::from_min_max(p1, p2);
                ui.painter().rect_stroke(
                    r,
                    egui::CornerRadius::ZERO,
                    egui::Stroke::new(1.5, egui::Color32::RED),
                    egui::StrokeKind::Inside,
                );
            }

            // Pointer gestures -> pure editor.
            if response.drag_started() {
                if let Some(pos) = response.interact_pointer_pos() {
                    let p = to_image(pos, origin, scale, img_w, img_h);
                    let (x, y) = snap(p.0, p.1);
                    self.state.pointer_press(x, y);
                }
            } else if response.dragged() {
                if let Some(pos) = response.interact_pointer_pos() {
                    let p = to_image(pos, origin, scale, img_w, img_h);
                    let (x, y) = snap(p.0, p.1);
                    self.state.pointer_move(x, y);
                }
            } else if response.drag_stopped() {
                if let Some(pos) = response.interact_pointer_pos() {
                    let p = to_image(pos, origin, scale, img_w, img_h);
                    let (x, y) = snap(p.0, p.1);
                    self.state.pointer_release(x, y);
                }
            }
            if self.state.should_auto_accept() {
                self.finish(&ctx, false, false, false, false, false, false);
            }

            // In-progress two-point preview shapes.
            if let Some((a, b)) = self.state.gesture_preview() {
                let pa = to_display(a, origin, scale);
                let pb = to_display(b, origin, scale);
                let colour = egui::Color32::from_rgb(
                    self.state.colour().r,
                    self.state.colour().g,
                    self.state.colour().b,
                );
                let stroke = egui::Stroke::new(self.state.thickness() as f32, colour);
                match self.state.active_tool() {
                    ToolType::Rectangle
                    | ToolType::Pixelate
                    | ToolType::Invert
                    | ToolType::Selection => {
                        let r = egui::Rect::from_two_pos(pa, pb);
                        ui.painter().rect_stroke(
                            r,
                            egui::CornerRadius::ZERO,
                            stroke,
                            egui::StrokeKind::Inside,
                        );
                    }
                    ToolType::Circle => {
                        let centre = egui::Pos2::new((pa.x + pb.x) / 2.0, (pa.y + pb.y) / 2.0);
                        let radius = ((pb.x - pa.x).abs().min((pb.y - pa.y).abs())) / 2.0;
                        ui.painter().circle_stroke(centre, radius, stroke);
                    }
                    _ => {
                        ui.painter().line_segment([pa, pb], stroke);
                    }
                }
            }

            // Magnifier: zoomed patch of the same texture at the cursor
            // (original magnifier widget, simplified to a fixed 2x patch).
            if response.hovered() {
                if let (Some(pos), Some(texture)) = (response.interact_pointer_pos(), &self.texture)
                {
                    let (ix, iy) = to_image(pos, origin, scale, img_w, img_h);
                    let (u0, v0, u1, v1) = crate::editor::magnifier_uv(ix, iy, 24, img_w, img_h);
                    let size = egui::vec2(120.0, 120.0);
                    let min = egui::Pos2::new(
                        (pos.x + 16.0).clamp(rect.min.x, (rect.max.x - size.x).max(rect.min.x)),
                        (pos.y + 16.0).clamp(rect.min.y, (rect.max.y - size.y).max(rect.min.y)),
                    );
                    let dest = egui::Rect::from_min_size(min, size);
                    ui.painter().image(
                        texture.id(),
                        dest,
                        egui::Rect::from_min_max(egui::Pos2::new(u0, v0), egui::Pos2::new(u1, v1)),
                        egui::Color32::WHITE,
                    );
                    ui.painter().rect_stroke(
                        dest,
                        egui::CornerRadius::ZERO,
                        egui::Stroke::new(1.0, egui::Color32::WHITE),
                        egui::StrokeKind::Inside,
                    );
                }
            }
        });
    }
}

fn to_image(
    pos: egui::Pos2,
    origin: egui::Pos2,
    scale: f32,
    width: u32,
    height: u32,
) -> (i32, i32) {
    crate::editor::map_pointer(
        (f64::from(pos.x), f64::from(pos.y)),
        (f64::from(origin.x), f64::from(origin.y)),
        f64::from(scale),
        width,
        height,
    )
}

fn to_display(p: (i32, i32), origin: egui::Pos2, scale: f32) -> egui::Pos2 {
    egui::Pos2::new(origin.x + p.0 as f32 * scale, origin.y + p.1 as f32 * scale)
}

/// Canonical pressed-key string for the pure shortcut map
/// (e.g. `Ctrl+Shift+Z`, `Shift+Left`, `Return`).
fn canonical_key(key: egui::Key, modifiers: egui::Modifiers) -> String {
    let base = match key {
        egui::Key::ArrowLeft => "Left".to_string(),
        egui::Key::ArrowRight => "Right".to_string(),
        egui::Key::ArrowUp => "Up".to_string(),
        egui::Key::ArrowDown => "Down".to_string(),
        egui::Key::Enter => "Return".to_string(),
        egui::Key::Num0 => "0".to_string(),
        egui::Key::Num1 => "1".to_string(),
        egui::Key::Num2 => "2".to_string(),
        egui::Key::Num3 => "3".to_string(),
        egui::Key::Num4 => "4".to_string(),
        egui::Key::Num5 => "5".to_string(),
        egui::Key::Num6 => "6".to_string(),
        egui::Key::Num7 => "7".to_string(),
        egui::Key::Num8 => "8".to_string(),
        egui::Key::Num9 => "9".to_string(),
        other => format!("{other:?}"),
    };
    let mut parts: Vec<String> = Vec::new();
    if modifiers.ctrl {
        parts.push("Ctrl".into());
    }
    if modifiers.alt {
        parts.push("Alt".into());
    }
    if modifiers.shift {
        parts.push("Shift".into());
    }
    if modifiers.mac_cmd {
        parts.push("Meta".into());
    }
    parts.push(base);
    parts.join("+")
}

impl eframe::App for EditorApp {
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        EditorApp::ui(self, ui, frame);
    }
}

/// Enable `--accept-on-select` handling on the editor state.
/// (Inherent helper used by the daemon and standalone runner.)
impl EditorApp {
    /// Arm accept-on-select (finish as soon as a selection exists).
    pub fn set_accept_on_select(&mut self, accept: bool) {
        self.state.set_accept_on_select(accept);
    }
}

/// Run the editor as its own window; returns the outcome, or `None`
/// when the window was closed without a decision.
pub fn run_editor(
    capture: ImageBuffer,
    config: Config,
    initial_selection: Option<Region>,
    accept_on_select: bool,
) -> Result<Option<EditorOutcome>, String> {
    let slot = Arc::new(Mutex::new(None::<EditorOutcome>));
    let slot_clone = Arc::clone(&slot);
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Flameshot")
            .with_decorations(false)
            .with_fullscreen(true)
            .with_inner_size([980.0, 760.0]),
        ..Default::default()
    };
    let result = eframe::run_native(
        "Flameshot",
        options,
        Box::new(move |_cc| {
            let mut app = EditorApp::new(capture, config, initial_selection);
            app.set_accept_on_select(accept_on_select);
            app.slot = Some(slot_clone);
            Ok(Box::new(app) as Box<dyn eframe::App>)
        }),
    );
    match result {
        Ok(()) => Ok(slot
            .lock()
            .map_err(|_| "outcome lock poisoned".to_string())?
            .take()),
        Err(e) => Err(format!("GUI failed to start: {e}")),
    }
}
