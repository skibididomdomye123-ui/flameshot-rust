use flameshot_core::{parse_args, request_from_command, CaptureMode, CliCommand, ExportTask};

fn args(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| (*s).to_string()).collect()
}

#[test]
fn parses_gui_with_tasks() {
    let cmd = parse_args(&args(&["gui", "-p", "/tmp", "-c", "-d", "2000", "-r"])).unwrap();
    let req = request_from_command(&cmd).unwrap();
    assert_eq!(req.mode(), CaptureMode::Graphical);
    assert_eq!(req.delay_ms(), 2000);
    assert!(req.tasks().contains(ExportTask::COPY));
    assert!(req.tasks().contains(ExportTask::SAVE));
    assert!(req.tasks().contains(ExportTask::PRINT_RAW));
}

#[test]
fn parses_screen_number_and_edit() {
    let cmd = parse_args(&args(&["screen", "-n", "1", "-c"])).unwrap();
    let req = request_from_command(&cmd).unwrap();
    assert_eq!(req.mode(), CaptureMode::Screen);
    assert_eq!(req.screen_number(), 1);

    let cmd = parse_args(&args(&["screen", "-n", "0", "-e"])).unwrap();
    let req = request_from_command(&cmd).unwrap();
    assert_eq!(req.mode(), CaptureMode::Graphical);
    assert_eq!(req.selected_monitor(), Some(0));
}

#[test]
fn full_without_output_defaults_to_save() {
    let cmd = parse_args(&args(&["full"])).unwrap();
    let req = request_from_command(&cmd).unwrap();
    assert!(req.tasks().contains(ExportTask::SAVE));
}

#[test]
fn gui_accept_on_select_without_output_defaults_to_save() {
    let cmd = parse_args(&args(&["gui", "--accept-on-select"])).unwrap();
    let req = request_from_command(&cmd).unwrap();
    assert!(req.tasks().contains(ExportTask::ACCEPT_ON_SELECT));
    assert!(req.tasks().contains(ExportTask::SAVE));
}

#[test]
fn region_option_sets_initial_selection() {
    let cmd = parse_args(&args(&["gui", "--region", "100x50+10+20"])).unwrap();
    let req = request_from_command(&cmd).unwrap();
    let sel = req.initial_selection().unwrap();
    assert_eq!((sel.width, sel.height, sel.x, sel.y), (100, 50, 10, 20));
}

#[test]
fn checkers_reject_bad_values() {
    for bad in [
        &["gui", "-d", "-1"][..],
        &["gui", "-d", "abc"][..],
        &["gui", "--region", "banana"][..],
        &["screen", "-n", "-2"][..],
        &["config", "--maincolor", "notacolor"][..],
        &["config", "--autostart", "yes"][..],
        &["gui", "--unknown-option"][..],
        &["frobnicate"][..],
    ] {
        assert!(parse_args(&args(bad)).is_err(), "must reject {bad:?}");
    }
}

#[test]
fn config_flags_parse() {
    let cmd = parse_args(&args(&[
        "config",
        "--autostart",
        "true",
        "--filename",
        "%F_%H",
    ]))
    .unwrap();
    match cmd {
        CliCommand::Config(cfg) => {
            assert_eq!(cfg.autostart, Some(true));
            assert_eq!(cfg.filename_pattern.as_deref(), Some("%F_%H"));
        }
        other => panic!("expected Config, got {other:?}"),
    }
}

#[test]
fn help_and_version() {
    assert!(matches!(
        parse_args(&args(&["--help"])).unwrap(),
        CliCommand::Help(_)
    ));
    assert!(matches!(
        parse_args(&args(&["-h"])).unwrap(),
        CliCommand::Help(_)
    ));
    match parse_args(&args(&["--version"])).unwrap() {
        CliCommand::Version(v) => assert!(v.starts_with('v'), "{v}"),
        other => panic!("expected Version, got {other:?}"),
    }
    let CliCommand::Help(help) = parse_args(&args(&["--help"])).unwrap() else {
        panic!("expected Help");
    };
    for needle in [
        "gui", "full", "screen", "launcher", "config", "--raw", "--region",
    ] {
        assert!(help.contains(needle), "help must mention {needle}");
    }
}

#[test]
fn rejects_numbers_overflowing_original_int_range() {
    // Original QString::toInt checker rejects values outside i32 range.
    for bad in [
        &["screen", "-n", "2147483648"][..],
        &["screen", "-n", "4294967296"][..],
        &["gui", "-d", "5000000000"][..],
        &["gui", "-d", "99999999999999999999"][..],
    ] {
        assert!(parse_args(&args(bad)).is_err(), "must reject {bad:?}");
    }
    // i32::MAX itself still parses.
    assert!(parse_args(&args(&["screen", "-n", "2147483647"])).is_ok());
}

#[test]
fn help_is_not_swallowed_as_option_value() {
    // --help as a *value* must not trigger help (original restricts position).
    let cmd = parse_args(&args(&["config", "--filename", "--help"])).unwrap();
    match cmd {
        CliCommand::Config(cfg) => assert_eq!(cfg.filename_pattern.as_deref(), Some("--help")),
        other => panic!("expected Config, got {other:?}"),
    }
    // Options before the subcommand are an error, not silently dropped.
    assert!(parse_args(&args(&["-r", "full"])).is_err());
    assert!(parse_args(&args(&["--raw", "gui"])).is_err());
}

#[test]
fn short_v_is_version_and_repeated_options_are_last_wins_documented() {
    assert!(matches!(
        parse_args(&args(&["-v"])).unwrap(),
        CliCommand::Version(_)
    ));
    // Documented divergence from the original (first-wins): ours is last-wins.
    let cmd = parse_args(&args(&["gui", "-d", "100", "-d", "200"])).unwrap();
    assert_eq!(request_from_command(&cmd).unwrap().delay_ms(), 200);
}

#[test]
fn screen_region_screen_n_is_rejected_at_request_stage() {
    let cmd = parse_args(&args(&["screen", "--region", "screen0"])).unwrap();
    assert!(request_from_command(&cmd).is_err());
    // ...but the parser itself accepts the region form (gui accepts it).
    assert!(parse_args(&args(&["gui", "--region", "screen0"])).is_ok());
    assert!(parse_args(&args(&["gui", "--region", "all"])).is_ok());
}

#[test]
fn os_args_conversion_rejects_invalid_utf8() {
    use flameshot_core::os_args_to_strings;
    use std::ffi::OsString;
    let ok = os_args_to_strings(vec![OsString::from("gui")]).unwrap();
    assert_eq!(ok, vec!["gui".to_string()]);
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStringExt;
        let bad = OsString::from_vec(vec![0xFF, 0xFE]);
        assert!(os_args_to_strings(vec![bad]).is_err());
    }
}

#[test]
fn combined_short_bool_flags_and_long_forms() {
    let cmd = parse_args(&args(&["full", "--clipboard", "--raw"])).unwrap();
    let req = request_from_command(&cmd).unwrap();
    assert!(req.tasks().contains(ExportTask::COPY));
    assert!(req.tasks().contains(ExportTask::PRINT_RAW));
    let cmd = parse_args(&args(&["gui", "-cr"])).unwrap();
    let req = request_from_command(&cmd).unwrap();
    assert!(req.tasks().contains(ExportTask::COPY));
    assert!(req.tasks().contains(ExportTask::PRINT_RAW));
}
