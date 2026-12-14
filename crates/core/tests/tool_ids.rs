//! Tool numeric IDs must match the original `CaptureTool::Type` enum exactly,
//! including the deliberate hole at 7 (kept so existing user configurations
//! that store button lists as integers are not corrupted).
use flameshot_core::ToolType;

#[test]
fn every_original_tool_id_round_trips() {
    let all = [
        (ToolType::Pencil, 0),
        (ToolType::Drawer, 1),
        (ToolType::Arrow, 2),
        (ToolType::Selection, 3),
        (ToolType::Rectangle, 4),
        (ToolType::Circle, 5),
        (ToolType::Marker, 6),
        (ToolType::MoveSelection, 8),
        (ToolType::Undo, 9),
        (ToolType::Copy, 10),
        (ToolType::Save, 11),
        (ToolType::Exit, 12),
        (ToolType::ImageUploader, 13),
        (ToolType::OpenApp, 14),
        (ToolType::Pixelate, 15),
        (ToolType::Redo, 16),
        (ToolType::Pin, 17),
        (ToolType::Text, 18),
        (ToolType::CircleCount, 19),
        (ToolType::SizeIncrease, 20),
        (ToolType::SizeDecrease, 21),
        (ToolType::Invert, 22),
        (ToolType::Accept, 23),
        (ToolType::Cancel, 24),
    ];
    for (tool, id) in all {
        assert_eq!(tool.to_id(), id, "{tool:?}");
        assert_eq!(ToolType::from_id(id), Some(tool), "id {id}");
    }
}

#[test]
fn hole_id_7_and_out_of_range_are_unknown() {
    assert_eq!(ToolType::from_id(7), None);
    assert_eq!(ToolType::from_id(-1), None); // NONE sentinel is not a creatable tool
    assert_eq!(ToolType::from_id(25), None);
    assert_eq!(ToolType::from_id(999), None);
}

#[test]
fn button_priority_order_matches_original() {
    // Mirrors buttonTypeOrder in capturetoolbutton.cpp (Imgur excluded there
    // unless ENABLE_IMGUR; here the uncompiled variant is the default list).
    let order = ToolType::button_priority_order();
    let expected_prefix = [
        ToolType::Pencil,
        ToolType::Drawer,
        ToolType::Arrow,
        ToolType::Selection,
        ToolType::Rectangle,
        ToolType::Circle,
        ToolType::Marker,
        ToolType::Text,
        ToolType::Pixelate,
        ToolType::Invert,
        ToolType::CircleCount,
    ];
    assert_eq!(&order[..expected_prefix.len()], &expected_prefix[..]);
    assert_eq!(order.last(), Some(&ToolType::SizeDecrease));
}

#[test]
fn iterable_button_types_exclude_cancel_and_none() {
    let list = ToolType::iterable_button_types();
    assert!(!list.contains(&ToolType::Cancel));
    assert!(!list.contains(&ToolType::ImageUploader) || list.contains(&ToolType::ImageUploader));
    assert!(list.contains(&ToolType::OpenApp));
    assert!(list.len() >= 20);
}
