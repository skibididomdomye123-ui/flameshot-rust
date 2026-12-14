use flameshot_platform::{
    parse_desktop_entry, parse_desktop_entry_with_locale, split_command_line,
};

#[test]
fn split_command_line_handles_quotes_and_windows_paths() {
    assert_eq!(
        split_command_line(r#"prog.exe "C:\Program Files\app.exe" --flag"#),
        vec!["prog.exe", r"C:\Program Files\app.exe", "--flag"]
    );
    assert_eq!(
        split_command_line("/usr/bin/gimp -f 'my file.png'"),
        vec!["/usr/bin/gimp", "-f", "my file.png"]
    );
    assert_eq!(split_command_line(""), Vec::<String>::new());
}

#[test]
fn parses_desktop_entry_fields() {
    let text = "[Desktop Entry]\nName=GIMP\nGenericName=Image Editor\nExec=/usr/bin/gimp %U\nIcon=gimp\nTerminal=false\nCategories=Graphics;\n";
    let app = parse_desktop_entry(text).unwrap();
    assert_eq!(app.name, "GIMP");
    assert_eq!(app.exec, "/usr/bin/gimp %U");
    assert_eq!(app.icon, "gimp");
    assert!(!app.terminal);
    assert!(app.categories.iter().any(|c| c == "Graphics"));
}

#[test]
fn terminal_and_hidden_entries_are_flagged() {
    let text = "[Desktop Entry]\nName=Top\nExec=top\nTerminal=true\nNoDisplay=true\n";
    let app = parse_desktop_entry(text).unwrap();
    assert!(app.terminal);
    assert!(app.no_display);
}

#[test]
fn rejects_non_desktop_and_missing_name_or_exec() {
    assert!(parse_desktop_entry("[Other]\nName=X\nExec=y\n").is_none());
    assert!(parse_desktop_entry("[Desktop Entry]\nExec=y\n").is_none());
    assert!(parse_desktop_entry("[Desktop Entry]\nName=X\n").is_none());
}

#[test]
fn localized_name_preferred_by_locale() {
    let text = "[Desktop Entry]\nName=Screenshot\nName[de]=Bildschirmfoto\nExec=flameshot\n";
    let app = parse_desktop_entry_with_locale(text, "de").unwrap();
    assert_eq!(app.name, "Bildschirmfoto");
    let app = parse_desktop_entry_with_locale(text, "fr").unwrap();
    assert_eq!(app.name, "Screenshot");
}
