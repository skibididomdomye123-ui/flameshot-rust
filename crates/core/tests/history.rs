use flameshot_core::{history, logger, LogTarget};

#[test]
fn pack_and_unpack_three_part_names() {
    let packed = history::pack_file_name("imgur", "tok123", "shot.png");
    assert_eq!(packed, "imgur-tok123-shot.png");
    let u = history::unpack_file_name(&packed);
    assert_eq!(u.storage_type, "imgur");
    assert_eq!(u.delete_token, "tok123");
    assert_eq!(u.file, "shot.png");
}

#[test]
fn pack_without_token_and_unpack_with_directory_prefix() {
    let packed = history::pack_file_name("imgur", "", "shot.png");
    assert_eq!(packed, "imgur-shot.png");
    let u = history::unpack_file_name(&format!("/home/u/.cache/flameshot/history/{packed}"));
    assert_eq!(u.storage_type, "imgur");
    assert_eq!(u.delete_token, "");
    assert_eq!(u.file, "shot.png");

    let bare = history::unpack_file_name("plain.png");
    assert_eq!(bare.file, "plain.png");
    assert_eq!(bare.storage_type, "");
}

#[test]
fn thumbnail_size_preserves_aspect_within_250x100() {
    assert_eq!(history::thumbnail_size(1000, 1000), (100, 100));
    assert_eq!(history::thumbnail_size(2000, 100), (250, 13));
    assert_eq!(history::thumbnail_size(100, 50), (100, 50)); // never upscales
    assert_eq!(history::thumbnail_size(0, 0), (0, 0));
}

#[test]
fn logger_default_targets_route_to_notification_stderr_and_logfile() {
    let deliveries = logger::route(LogTarget::DEFAULT, logger::Channel::Error, "boom", None);
    let kinds: Vec<&str> = deliveries
        .iter()
        .map(flameshot_core::Delivery::kind)
        .collect();
    assert_eq!(kinds, vec!["notification", "stderr", "logfile"]);
    let only_stdout = logger::route(LogTarget::STDOUT, logger::Channel::Info, "hi", None);
    assert_eq!(only_stdout.len(), 1);
    assert_eq!(only_stdout[0].kind(), "stdout");
    assert!(only_stdout[0].text().contains("hi"));
}
