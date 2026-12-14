use flameshot_core::{parse_color, Rgb as CoreRgb};
use flameshot_pixels::Rgb;

#[test]
fn parses_short_and_long_hex() {
    assert_eq!(parse_color("#f00"), Some(Rgb::new(255, 0, 0)));
    assert_eq!(parse_color("#FF0000"), Some(Rgb::new(255, 0, 0)));
    assert_eq!(parse_color("#740096"), Some(Rgb::new(116, 0, 150)));
}

#[test]
fn parses_12_digit_and_9_digit_hex_by_scaling() {
    // #RRRGGGBBB form: each component is scaled from 0..4095.
    assert_eq!(parse_color("#fff000000"), Some(Rgb::new(255, 0, 0)));
    // #RRRRGGGGBBBB: full-scale components stay 255.
    assert_eq!(parse_color("#ffff00000000"), Some(Rgb::new(255, 0, 0)));
}

#[test]
fn parses_named_colours_case_insensitively() {
    assert_eq!(parse_color("blue"), Some(Rgb::new(0, 0, 255)));
    assert_eq!(parse_color("RED"), Some(Rgb::new(255, 0, 0)));
    assert_eq!(CoreRgb::new(1, 2, 3).to_hex(), "#010203");
}

#[test]
fn rejects_invalid_colours() {
    for bad in ["", "notacolor", "#12", "#12345", "#gggggg", "transparent"] {
        assert_eq!(parse_color(bad), None, "{bad}");
    }
}

#[test]
fn non_ascii_colour_input_does_not_panic() {
    // Byte-lengths landing on non-char-boundaries must reject, not panic.
    for bad in ["#aé", "#ééé", "#éé", "#ααα", "#12é"] {
        assert_eq!(parse_color(bad), None, "{bad}");
    }
}

#[test]
fn darkness_decides_icon_polarity() {
    assert!(Rgb::new(0, 0, 0).is_dark());
    assert!(!Rgb::new(255, 255, 255).is_dark());
    assert!(Rgb::new(116, 0, 150).is_dark()); // original default uiColor
}
