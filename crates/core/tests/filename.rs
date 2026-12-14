use flameshot_core::{expand_filename_pattern, proper_screenshot_path, DateTimeParts};

fn fixed() -> DateTimeParts {
    // 2026-12-14 09:05:03, a Monday.
    DateTimeParts::from_civil(2026, 12, 14, 9, 5, 3)
}

#[test]
fn expands_strftime_subset() {
    let out = expand_filename_pattern("%F_%H-%M", fixed());
    assert_eq!(out, "2026-12-14_09-05");
}

#[test]
fn expands_time_and_literal_percent() {
    let out = expand_filename_pattern("%T %% %Y/%m/%d", fixed());
    // '/' and ':' are sanitised for the filesystem like the original
    // (parseFilename replaces '/' with U+2044 and ':' with '-').
    assert_eq!(out, "09-05-03 % 2026\u{2044}12\u{2044}14");
}

#[test]
fn empty_pattern_uses_default() {
    assert_eq!(expand_filename_pattern("", fixed()), "2026-12-14_09-05");
    // The original's trailing-% chop is dead code (overwritten by the
    // strftime pass over the raw name), so a trailing % survives.
    assert_eq!(
        expand_filename_pattern("%F_%H-%M%", fixed()),
        "2026-12-14_09-05%"
    );
}

#[test]
fn proper_path_for_directory_generates_pattern_name() {
    let exists = |_: &str| false;
    let p = proper_screenshot_path("/tmp/shots", "", "%F_%H-%M", fixed(), &exists, true);
    assert_eq!(p, "/tmp/shots/2026-12-14_09-05.png");
}

#[test]
fn proper_path_for_file_keeps_existing_shell_and_extension_rules() {
    let exists = |_: &str| false;
    // Explicit file without suffix -> .png added (original behaviour).
    let p = proper_screenshot_path("/tmp/shots/shot", "", "%F", fixed(), &exists, false);
    assert_eq!(p, "/tmp/shots/shot.png");
    // Explicit file with suffix and no configured format -> suffix kept.
    let p = proper_screenshot_path("/tmp/shots/shot.jpg", "", "%F", fixed(), &exists, false);
    assert_eq!(p, "/tmp/shots/shot.jpg");
    // Configured format overrides the suffix.
    let p = proper_screenshot_path("/tmp/shots/shot.jpg", "png", "%F", fixed(), &exists, false);
    assert_eq!(p, "/tmp/shots/shot.png");
}

#[test]
fn proper_path_autonumerates_duplicates() {
    let exists = |p: &str| p.ends_with("/shot.png") || p.ends_with("/shot_1.png");
    let p = proper_screenshot_path("/tmp/shots/shot", "", "%F", fixed(), &exists, false);
    assert_eq!(p, "/tmp/shots/shot_2.png");
}
