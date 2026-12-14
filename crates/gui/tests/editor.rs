use flameshot_core::{Config, Region, Rgb, ToolType};
use flameshot_gui::{action_for_pressed, EditorState, KeyboardAction};
use flameshot_pixels::ImageBuffer;

const WHITE: Rgb = Rgb::new(255, 255, 255);
const RED: Rgb = Rgb::new(255, 0, 0);

fn editor() -> EditorState {
    let mut cfg = Config::default();
    cfg.set_general("drawColor", "#ff0000");
    EditorState::new(ImageBuffer::filled(100, 80, WHITE), &cfg)
}

#[test]
fn drag_with_selection_tool_sets_normalized_region() {
    let mut e = editor();
    e.set_tool(ToolType::Selection);
    e.pointer_press(60, 50);
    e.pointer_move(20, 10);
    e.pointer_release(20, 10);
    assert_eq!(
        e.selection(),
        Some(Region {
            x: 20,
            y: 10,
            width: 40,
            height: 40
        })
    );
}

#[test]
fn line_annotation_renders_into_cropped_result() {
    let mut e = editor();
    e.pointer_press(0, 0);
    e.pointer_release(99, 79);
    e.set_selection(Region {
        x: 0,
        y: 0,
        width: 100,
        height: 80,
    });
    e.set_tool(ToolType::Drawer);
    e.pointer_press(10, 10);
    e.pointer_release(10, 70);
    let out = e.cropped_result().unwrap();
    assert_eq!(out.pixel(10, 40), RED);
}

#[test]
fn pencil_path_and_undo_redo() {
    let mut e = editor();
    e.set_tool(ToolType::Pencil);
    e.pointer_press(5, 5);
    e.pointer_move(20, 5);
    e.pointer_move(20, 20);
    e.pointer_release(20, 20);
    assert_eq!(e.annotations().len(), 1);
    let rendered = e.render();
    assert_eq!(rendered.pixel(20, 12), RED);

    assert!(e.undo());
    assert_eq!(e.annotations().len(), 0);
    assert_eq!(e.render().pixel(20, 12), WHITE);
    assert!(e.redo());
    assert_eq!(e.render().pixel(20, 12), RED);
    assert!(!e.redo());
}

#[test]
fn rectangle_negative_drag_normalizes() {
    let mut e = editor();
    e.set_tool(ToolType::Rectangle);
    e.pointer_press(80, 60);
    e.pointer_release(20, 10);
    let a = &e.annotations()[0];
    assert_eq!(
        a.bounding_region(),
        Region {
            x: 20,
            y: 10,
            width: 60,
            height: 50
        }
    );
}

#[test]
fn circle_count_increments() {
    let mut e = editor();
    e.set_tool(ToolType::CircleCount);
    e.pointer_press(30, 30);
    e.pointer_release(30, 30);
    e.pointer_press(60, 30);
    e.pointer_release(60, 30);
    assert_eq!(e.annotations().len(), 2);
    let rendered = e.render();
    // Disc edge (centre is covered by the white digit glyph).
    assert_eq!(rendered.pixel(30, 17), RED);
    assert_eq!(rendered.pixel(30, 30), WHITE);
}

#[test]
fn pixelate_and_invert_annotations_apply() {
    let mut e = editor();
    e.set_tool(ToolType::Invert);
    e.pointer_press(10, 10);
    e.pointer_release(30, 30);
    assert_eq!(e.render().pixel(20, 20), Rgb::new(0, 0, 0));

    let mut e2 = EditorState::new(ImageBuffer::filled(40, 40, WHITE), &Config::default());
    e2.set_pixelate_size(4);
    e2.set_tool(ToolType::Pixelate);
    e2.pointer_press(0, 0);
    e2.pointer_release(40, 40);
    assert_eq!(e2.annotations().len(), 1);
}

#[test]
fn selection_can_be_moved_and_resized_by_steps() {
    let mut e = editor();
    e.set_selection(Region {
        x: 10,
        y: 10,
        width: 20,
        height: 20,
    });
    e.move_selection(1, 0);
    assert_eq!(e.selection().unwrap().x, 11);
    e.resize_selection(5, -3);
    let s = e.selection().unwrap();
    assert_eq!((s.width, s.height), (25, 17));
    e.resize_selection(-1000, 0);
    assert_eq!(e.selection().unwrap().width, 1); // clamped, never inverts
}

#[test]
fn keyboard_actions_follow_original_defaults() {
    let cfg = Config::default();
    assert_eq!(
        action_for_pressed("P", &cfg),
        Some(KeyboardAction::SetTool(ToolType::Pencil))
    );
    assert_eq!(
        action_for_pressed("Ctrl+C", &cfg),
        Some(KeyboardAction::Copy)
    );
    assert_eq!(
        action_for_pressed("Ctrl+S", &cfg),
        Some(KeyboardAction::Save)
    );
    assert_eq!(
        action_for_pressed("Ctrl+Z", &cfg),
        Some(KeyboardAction::Undo)
    );
    assert_eq!(
        action_for_pressed("Ctrl+Shift+Z", &cfg),
        Some(KeyboardAction::Redo)
    );
    assert_eq!(
        action_for_pressed("Ctrl+Q", &cfg),
        Some(KeyboardAction::Exit)
    );
    assert_eq!(
        action_for_pressed("Escape", &cfg),
        Some(KeyboardAction::Exit)
    );
    assert_eq!(
        action_for_pressed("Return", &cfg),
        Some(KeyboardAction::Accept)
    );
    assert_eq!(
        action_for_pressed("Space", &cfg),
        Some(KeyboardAction::TogglePanel)
    );
    assert_eq!(
        action_for_pressed("Right", &cfg),
        Some(KeyboardAction::MoveSelection(1, 0))
    );
    assert_eq!(
        action_for_pressed("Shift+Right", &cfg),
        Some(KeyboardAction::ResizeSelection(1, 0))
    );
    assert_eq!(
        action_for_pressed("Ctrl+Shift+Right", &cfg),
        Some(KeyboardAction::SymResizeSelection(2, 0))
    );
    assert_eq!(
        action_for_pressed("Ctrl+Backspace", &cfg),
        Some(KeyboardAction::CancelSelection)
    );
}

#[test]
fn custom_shortcut_binding_is_honoured() {
    let mut cfg = Config::default();
    cfg.set_shortcut("TYPE_PENCIL", "F9");
    assert_eq!(
        action_for_pressed("F9", &cfg),
        Some(KeyboardAction::SetTool(ToolType::Pencil))
    );
    assert_eq!(action_for_pressed("P", &cfg), None);
}

#[test]
fn map_pointer_clamps_to_image() {
    let (x, y) = flameshot_gui::map_pointer((150.0, -20.0), (0.0, 0.0), 2.0, 100, 80);
    assert_eq!((x, y), (75, 0));
    let (x, y) = flameshot_gui::map_pointer((10.0, 10.0), (100.0, 100.0), 2.0, 100, 80);
    assert_eq!((x, y), (0, 0));
}

#[test]
fn accept_on_select_auto_accepts_after_drag() {
    let mut e = editor();
    e.set_accept_on_select(true);
    assert!(!e.should_auto_accept());
    e.pointer_press(10, 10);
    e.pointer_release(40, 30);
    assert!(e.should_auto_accept());
    // Without the flag (default), selection alone does not auto-accept.
    let mut plain = editor();
    plain.pointer_press(10, 10);
    plain.pointer_release(40, 30);
    assert!(!plain.should_auto_accept());
}

#[test]
fn move_selection_tool_drags_existing_selection() {
    let mut e = editor();
    e.set_selection(Region {
        x: 10,
        y: 10,
        width: 20,
        height: 20,
    });
    e.set_tool(ToolType::MoveSelection);
    e.pointer_press(15, 15);
    e.pointer_move(35, 25);
    e.pointer_release(35, 25);
    assert_eq!(
        e.selection(),
        Some(Region {
            x: 30,
            y: 20,
            width: 20,
            height: 20
        })
    );
}

#[test]
fn undo_limit_from_config_caps_annotations() {
    let cfg = Config::parse_ini("[General]\nundoLimit=2\n");
    let mut e = EditorState::new(ImageBuffer::filled(50, 50, WHITE), &cfg);
    e.set_tool(ToolType::Pencil);
    for i in 0..3 {
        e.pointer_press(5 + i * 10, 5);
        e.pointer_release(5 + i * 10, 5);
    }
    assert_eq!(e.annotations().len(), 2);
}

#[test]
fn marker_and_text_sizes_come_from_config() {
    let cfg = Config::parse_ini("[General]\ndrawMarkerSize=9\ndrawFontSize=20\n");
    let mut e = EditorState::new(ImageBuffer::filled(80, 40, WHITE), &cfg);
    e.set_tool(ToolType::Marker);
    e.pointer_press(5, 5);
    e.pointer_release(30, 5);
    match &e.annotations()[0] {
        flameshot_gui::Annotation::Marker { thickness, .. } => assert_eq!(*thickness, 9),
        other => panic!("expected Marker, got {other:?}"),
    }
    e.add_text(5, 20, "HI");
    match &e.annotations()[1] {
        flameshot_gui::Annotation::Text { size, .. } => assert_eq!(*size, 20),
        other => panic!("expected Text, got {other:?}"),
    }
}

#[test]
fn circle_drag_creates_inscribed_ellipse() {
    let mut e = editor();
    e.set_tool(ToolType::Circle);
    e.pointer_press(10, 10);
    e.pointer_release(50, 30);
    match &e.annotations()[0] {
        flameshot_gui::Annotation::Ellipse { .. } => {}
        other => panic!("expected Ellipse, got {other:?}"),
    }
    assert_eq!(
        e.annotations()[0].bounding_region(),
        Region {
            x: 10,
            y: 10,
            width: 40,
            height: 20
        }
    );
    let img = e.render();
    assert_eq!(img.pixel(10, 20), RED);
    assert_eq!(img.pixel(30, 20), WHITE);
}

#[test]
fn selected_annotation_moves_and_deletes() {
    let mut e = editor();
    e.set_selection(Region {
        x: 0,
        y: 0,
        width: 100,
        height: 80,
    });
    e.set_tool(ToolType::Rectangle);
    e.pointer_press(10, 10);
    e.pointer_release(30, 30);
    assert_eq!(e.annotations().len(), 1);
    // Clicking inside the rectangle with the Selection tool selects and
    // drags the object itself (original object-selection behaviour).
    e.set_tool(ToolType::Selection);
    e.pointer_press(20, 20);
    assert_eq!(e.selected_annotation(), Some(0));
    e.pointer_move(35, 30);
    e.pointer_release(35, 30);
    assert_eq!(
        e.annotations()[0].bounding_region(),
        Region {
            x: 25,
            y: 20,
            width: 20,
            height: 20
        }
    );
    assert!(e.delete_current());
    assert_eq!(e.annotations().len(), 0);
}

#[test]
fn layers_delete_at_and_reorder() {
    let mut e = editor();
    e.set_tool(ToolType::Pencil);
    e.pointer_press(5, 5);
    e.pointer_release(5, 5);
    e.pointer_press(50, 50);
    e.pointer_release(50, 50);
    assert_eq!(e.annotations().len(), 2);
    assert!(e.move_annotation(0, 1));
    // After swap, index 0 is the second drawn pencil (x=50).
    match &e.annotations()[0] {
        flameshot_gui::Annotation::Pencil { points, .. } => assert_eq!(points[0], (50, 50)),
        other => panic!("expected Pencil, got {other:?}"),
    }
    assert!(!e.move_annotation(0, -1));
    assert!(e.delete_at(0));
    assert_eq!(e.annotations().len(), 1);
    assert!(!e.delete_at(5));
}

#[test]
fn snap_and_magnifier_helpers() {
    use flameshot_gui::{magnifier_uv, snap_to_grid};
    assert_eq!(snap_to_grid(24, 10), 20);
    assert_eq!(snap_to_grid(25, 10), 30);
    assert_eq!(snap_to_grid(-3, 10), 0);
    assert_eq!(snap_to_grid(7, 1), 7);
    // Centre near the corner clamps the UV window into the image.
    assert_eq!(magnifier_uv(5, 5, 25, 100, 80), (0.0, 0.0, 0.3, 0.375));
    assert_eq!(
        magnifier_uv(50, 40, 25, 100, 80),
        (0.25, 0.1875, 0.75, 0.8125)
    );
}

#[test]
fn text_annotation_added_via_api() {
    let mut e = editor();
    e.add_text(5, 5, "HELLO");
    assert_eq!(e.annotations().len(), 1);
    let rendered = e.render();
    let mut painted = 0;
    for y in 0..80 {
        for x in 0..100 {
            if rendered.pixel(x, y) == RED {
                painted += 1;
            }
        }
    }
    // Default drawFontSize=8 renders at scale 1 (3x5 glyphs).
    assert!(painted > 25, "painted={painted}");
}
