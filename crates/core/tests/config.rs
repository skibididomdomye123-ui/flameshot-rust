use flameshot_core::{Config, ToolType};

#[test]
fn defaults_match_original_schema() {
    let c = Config::default();
    assert_eq!(c.draw_thickness(), 3);
    assert_eq!(c.contrast_opacity(), 190);
    assert_eq!(c.undo_limit(), 100);
    assert_eq!(c.jpeg_quality(), 75);
    assert_eq!(c.upload_history_max(), 25);
    assert_eq!(c.draw_font_size(), 8);
    assert_eq!(c.draw_marker_size(), 5);
    assert_eq!(c.draw_rectangle_size(), 1);
    assert_eq!(c.draw_pixelate_size(), 2);
    assert!(c.show_help());
    assert!(c.check_for_updates());
    assert!(!c.disabled_tray_icon());
    assert_eq!(c.ui_color(), Some((116, 0, 150)));
    assert_eq!(c.contrast_ui_color(), Some((39, 0, 50)));
    assert_eq!(c.draw_color(), Some((255, 0, 0)));
    assert_eq!(c.filename_pattern(), "%F_%H-%M");
    assert_eq!(c.ui_language(), "auto");
}

#[test]
fn ini_round_trip_preserves_values_and_groups() {
    let mut c = Config::default();
    c.set_general("savePath", ".");
    c.set_general("drawThickness", "7");
    c.set_shortcut("TYPE_PENCIL", "P");
    let text = c.to_ini();
    let back = Config::parse_ini(&text);
    assert_eq!(back.save_path(), Some("."));
    assert_eq!(back.draw_thickness(), 7);
    assert_eq!(back.shortcut("TYPE_PENCIL"), "P");
    assert!(back.validate().is_empty(), "{:?}", back.validate());
}

#[test]
fn parses_original_example_ini_shape() {
    let ini = "; comment line\n[General]\ndrawThickness=9\nshowHelp=false\n\n[Shortcuts]\nTYPE_COPY=Ctrl+C\n";
    let c = Config::parse_ini(ini);
    assert_eq!(c.draw_thickness(), 9);
    assert!(!c.show_help());
    assert_eq!(c.shortcut("TYPE_COPY"), "Ctrl+C");
}

#[test]
fn validation_flags_unknown_and_out_of_range_keys() {
    let ini = "[General]\nnoSuchKey=1\ndrawThickness=0\ncontrastOpacity=999\njpegQuality=-3\n";
    let c = Config::parse_ini(ini);
    let issues = c.validate();
    let keys: Vec<&str> = issues.iter().map(|i| i.key.as_str()).collect();
    assert!(keys.contains(&"noSuchKey"), "{keys:?}");
    assert!(keys.contains(&"drawThickness"), "{keys:?}");
    assert!(keys.contains(&"contrastOpacity"), "{keys:?}");
    assert!(keys.contains(&"jpegQuality"), "{keys:?}");
    assert!(!c.is_valid());
}

#[test]
fn invalid_typed_values_fall_back_like_value_handler() {
    // ValueHandler::value returns the fallback when check() fails.
    let c = Config::parse_ini("[General]\ndrawThickness=bogus\nshowHelp=maybe\n");
    assert_eq!(c.draw_thickness(), 3);
    assert!(c.show_help());
    assert!(!c.is_valid());
}

#[test]
fn default_buttons_exclude_size_tools_and_are_priority_sorted() {
    // Original ButtonList::fallback removes TYPE_SIZEINCREASE/DECREASE from
    // the iterable list and sorts by buttonTypeOrder.
    let c = Config::default();
    let buttons = c.buttons();
    assert!(!buttons.contains(&ToolType::SizeIncrease));
    assert!(!buttons.contains(&ToolType::SizeDecrease));
    assert!(buttons.contains(&ToolType::Pencil));
    assert!(buttons.contains(&ToolType::Accept));
    let order = ToolType::button_priority_order();
    let mut sorted = buttons.clone();
    sorted.sort_by_key(|t| order.iter().position(|o| o == t).unwrap_or(usize::MAX));
    assert_eq!(buttons, sorted);
}

#[test]
fn buttons_parse_comma_ids_and_drop_unknown() {
    let c = Config::parse_ini("[General]\nbuttons=2,0,7,999\n");
    // 7 (hole) and 999 are not creatable tools and are dropped; the rest
    // come back priority-sorted (Pencil before Arrow).
    assert_eq!(c.buttons(), vec![ToolType::Pencil, ToolType::Arrow]);
}

#[test]
fn shortcut_defaults_cover_tools() {
    let c = Config::default();
    assert_eq!(c.shortcut("TYPE_PENCIL"), "P");
    assert_eq!(c.shortcut("TYPE_COPY"), "Ctrl+C");
    assert_eq!(c.shortcut("TYPE_CANCEL"), "Ctrl+Backspace");
    assert_eq!(c.shortcut("TYPE_TOGGLE_PANEL"), "Space");
    assert_eq!(c.shortcut("TYPE_OPEN_APP"), "Ctrl+O");
}

#[test]
fn duplicate_shortcut_sequences_are_conflicts() {
    let c = Config::parse_ini("[Shortcuts]\nTYPE_PENCIL=X\nTYPE_ARROW=X\n");
    let issues = c.validate();
    assert!(issues.iter().any(|i| i.key.contains('X')), "{issues:?}");
}

#[test]
fn user_colors_default_palette_and_picker() {
    let c = Config::default();
    let colors = c.user_colors();
    assert!(colors.len() >= 3);
    // Example palette starts with the "picker" slot, then #800000.
    assert_eq!(colors.first(), Some(&None));
    assert_eq!(colors.get(1), Some(&Some((128, 0, 0))));
    let c2 = Config::parse_ini("[General]\nuserColors=picker, #ff0000, blue\n");
    assert_eq!(
        c2.user_colors(),
        vec![None, Some((255, 0, 0)), Some((0, 0, 255))]
    );
}

#[test]
fn bool_values_are_strict_true_false() {
    // Original Bool handler accepts only true/false (QSettings booleans).
    let c = Config::parse_ini("[General]\nshowHelp=1\n");
    assert!(c.show_help()); // falls back to default true, but is flagged
    assert!(!c.is_valid());
    let c = Config::parse_ini("[General]\nshowHelp=false\n");
    assert!(c.is_valid());
    assert!(!c.show_help());
}

#[test]
fn insecure_pixelate_key_is_recognised() {
    let c = Config::parse_ini("[General]\ninsecurePixelate=true\n");
    assert!(c.validate().is_empty(), "{:?}", c.validate());
    assert!(c.insecure_pixelate());
}

#[test]
fn config_colours_require_long_hex_or_name() {
    // Config colour handler (unlike the CLI checker) rejects #RGB shorthand
    // and accepts #RRGGBBAA.
    let short = Config::parse_ini("[General]\nuiColor=#f00\n");
    assert!(!short.is_valid());
    assert_eq!(short.ui_color(), Some((116, 0, 150))); // default fallback
    let alpha = Config::parse_ini("[General]\nuiColor=#11223380\n");
    assert!(alpha.is_valid(), "{:?}", alpha.validate());
    assert_eq!(alpha.ui_color(), Some((0x11, 0x22, 0x33)));
}

#[test]
fn save_extension_strips_leading_dot() {
    let c = Config::parse_ini("[General]\nsaveAsFileExtension=.jpg\n");
    assert_eq!(c.save_as_file_extension(), "jpg");
    let empty = Config::default();
    assert_eq!(empty.save_as_file_extension(), "png");
}
