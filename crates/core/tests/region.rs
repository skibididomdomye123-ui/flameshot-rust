//! Region parsing must mirror the original `Region` `ValueHandler`:
//! `WxH+X+Y`, `all`, and `screen<N>` are accepted, everything else is not.
use flameshot_core::{CaptureRequest, Region};

#[test]
fn parses_wxh_plus_xy() {
    let r = Region::parse("800x600+10+20").unwrap();
    assert_eq!(r.width, 800);
    assert_eq!(r.height, 600);
    assert_eq!(r.x, 10);
    assert_eq!(r.y, 20);
}

#[test]
fn parses_negative_origin() {
    let r = Region::parse("100x100-5-7").unwrap();
    assert_eq!((r.x, r.y), (-5, -7));
}

#[test]
fn rejects_malformed_regions() {
    for bad in [
        "",
        "800x600",
        "800X600+1+2",
        "0x10+0+0",
        "10x0+0+0",
        "abc",
        "100x100+",
    ] {
        assert!(Region::parse(bad).is_none(), "must reject {bad:?}");
    }
}

#[test]
fn parses_all_and_screen_sentinels() {
    assert_eq!(Region::parse("all"), Some(Region::ALL));
    assert_eq!(Region::parse("screen0"), Some(Region::screen_monitor(0)));
    assert_eq!(Region::parse("screen12"), Some(Region::screen_monitor(12)));
    assert!(Region::parse("screen").is_none());
    assert!(Region::parse("screenx").is_none());
}

#[test]
fn screen_index_overflow_is_rejected() {
    assert_eq!(
        Region::parse("screen2147483647").unwrap().screen_index(),
        Some(i32::MAX as u32)
    );
    assert!(Region::parse("screen2147483648").is_none());
    assert!(Region::parse("screen99999999999999999999").is_none());
}

#[test]
fn normalize_swaps_negative_size() {
    let r = Region {
        x: 50,
        y: 60,
        width: -20,
        height: -10,
    };
    let n = r.normalized();
    assert_eq!(
        n,
        Region {
            x: 30,
            y: 50,
            width: 20,
            height: 10
        }
    );
}

#[test]
fn intersect_clamps_to_other() {
    let a = Region {
        x: -10,
        y: 0,
        width: 100,
        height: 50,
    };
    let b = Region {
        x: 0,
        y: 0,
        width: 80,
        height: 50,
    };
    assert_eq!(
        a.intersected(b),
        Region {
            x: 0,
            y: 0,
            width: 80,
            height: 50
        }
    );
}

#[test]
fn display_round_trips_wxh_xy() {
    let r = Region {
        x: 3,
        y: 4,
        width: 5,
        height: 6,
    };
    assert_eq!(r.to_string(), "5x6+3+4");
    assert_eq!(Region::parse(&r.to_string()), Some(r));
}

#[test]
fn capture_request_tasks_use_original_bit_values() {
    use flameshot_core::ExportTask;
    let mut req = CaptureRequest::new(flameshot_core::CaptureMode::Graphical, 250);
    req.add_task(ExportTask::COPY);
    req.add_save_task(Some("/tmp/shots".into()));
    req.add_task(ExportTask::PRINT_RAW);
    assert_eq!(req.tasks().bits(), 1 | 2 | 4);
    assert_eq!(req.delay_ms(), 250);
    assert_eq!(req.save_path(), Some("/tmp/shots"));
    req.remove_task(ExportTask::COPY);
    assert_eq!(req.tasks().bits(), 2 | 4);
    assert!(!req.tasks().contains(ExportTask::COPY));
    assert!(req.tasks().contains(ExportTask::SAVE));
}
