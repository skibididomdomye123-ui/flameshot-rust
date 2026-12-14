use flameshot_platform::{
    acquire_instance_in, parse_accelerator, parse_imgur_response, parse_latest_release,
};

#[test]
fn accelerator_parsing_matches_config_strings() {
    let spec = parse_accelerator("Meta+Shift+x").unwrap();
    assert!(spec.meta && spec.shift && !spec.control && !spec.alt);
    assert_eq!(spec.key_name(), "X");

    let spec = parse_accelerator("Ctrl+Shift+X").unwrap();
    assert!(spec.control && spec.shift);

    let spec = parse_accelerator("PrintScreen").unwrap();
    assert_eq!(spec.key_name(), "PrintScreen");

    let spec = parse_accelerator("Shift+PrintScreen").unwrap();
    assert!(spec.shift);
    assert_eq!(spec.key_name(), "PrintScreen");

    assert!(parse_accelerator("").is_none());
    assert!(parse_accelerator("BogusKey").is_none());
    assert!(parse_accelerator("Ctrl+Bogus").is_none());
}

#[test]
fn latest_release_json_parsing() {
    let json = r#"{"tag_name":"v15.0.0","html_url":"https://github.com/x/y/releases/tag/v15.0.0"}"#;
    let rel = parse_latest_release(json).unwrap().unwrap();
    assert_eq!(rel.tag, "v15.0.0");
    assert!(rel.url.ends_with("/v15.0.0"));
    assert!(parse_latest_release("{}").unwrap().is_none());
    assert!(parse_latest_release("not json").is_err());
}

#[test]
fn version_comparison_for_update_checks() {
    use flameshot_platform::is_newer_version;
    assert!(is_newer_version("15.0.0-beta.1", "v15.0.0"));
    assert!(is_newer_version("15.0.0", "v15.0.1"));
    assert!(is_newer_version("15.0.0", "v15.1.0"));
    assert!(!is_newer_version("15.0.0", "v15.0.0"));
    assert!(!is_newer_version("15.1.0", "v15.0.9"));
    assert!(!is_newer_version("15.0.0-beta.2", "v15.0.0-beta.1"));
    assert!(is_newer_version("15.0.0-beta.1", "v15.0.0-beta.2"));
}

#[test]
fn imgur_response_parsing() {
    let json =
        r#"{"data":{"link":"https://i.imgur.com/abc.png","deletehash":"xyz123"},"success":true}"#;
    let up = parse_imgur_response(json).unwrap();
    assert_eq!(up.link, "https://i.imgur.com/abc.png");
    assert_eq!(up.delete_hash, "xyz123");
    assert!(parse_imgur_response(r#"{"data":{}}"#).is_err());
    assert!(parse_imgur_response("nope").is_err());
}

#[test]
fn single_instance_lock_blocks_second_acquire() {
    let dir = std::env::temp_dir().join(format!("flameshot-test-{}", std::process::id()));
    let guard = acquire_instance_in(&dir, "test-daemon").unwrap();
    let second = acquire_instance_in(&dir, "test-daemon");
    assert!(
        second.is_err(),
        "second instance must be rejected while first lives"
    );
    drop(guard);
    let third = acquire_instance_in(&dir, "test-daemon");
    assert!(third.is_ok(), "lock must be reusable after drop: {third:?}");
    drop(third);
    let _ = std::fs::remove_dir_all(&dir);
}
