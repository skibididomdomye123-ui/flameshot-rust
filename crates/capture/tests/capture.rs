use flameshot_capture::{
    crop_to_monitor, select_monitor_at, CaptureError, MockCapture, MonitorInfo, ScreenCapture,
};
use flameshot_core::{Region, Rgb};
use flameshot_pixels::ImageBuffer;

fn two_monitors() -> Vec<MonitorInfo> {
    vec![
        MonitorInfo {
            name: "LEFT".into(),
            geometry: Region {
                x: 0,
                y: 0,
                width: 100,
                height: 50,
            },
            scale_factor: 1.0,
        },
        MonitorInfo {
            name: "RIGHT".into(),
            geometry: Region {
                x: 100,
                y: 0,
                width: 100,
                height: 50,
            },
            scale_factor: 1.0,
        },
    ]
}

#[test]
fn mock_lists_monitors_and_captures_each() {
    let cap = MockCapture::new(two_monitors());
    let monitors = cap.monitors().unwrap();
    assert_eq!(monitors.len(), 2);
    assert_eq!(monitors[1].geometry.x, 100);
    let img = cap.capture_monitor(1).unwrap();
    assert_eq!((img.width(), img.height()), (100, 50));
    // Deterministic pattern: pixel (0,0) encodes monitor index in blue.
    let p0 = img.pixel(0, 0);
    assert_eq!(p0.b, 80);
    let img0 = cap.capture_monitor(0).unwrap();
    assert_eq!(img0.pixel(0, 0).b, 0);
}

#[test]
fn mock_full_composite_places_monitors_side_by_side() {
    let cap = MockCapture::new(two_monitors());
    let full = cap.capture_full().unwrap();
    assert_eq!((full.width(), full.height()), (200, 50));
    assert_eq!(full.pixel(150, 0).b, 80);
}

#[test]
fn out_of_range_monitor_is_an_error_not_a_panic() {
    let cap = MockCapture::new(two_monitors());
    assert!(matches!(
        cap.capture_monitor(5),
        Err(CaptureError::MonitorOutOfRange(5))
    ));
    let empty = MockCapture::new(vec![]);
    assert!(matches!(
        empty.capture_full(),
        Err(CaptureError::NoMonitors)
    ));
}

#[test]
fn select_monitor_at_uses_geometry_with_negative_origins() {
    let monitors = vec![
        MonitorInfo {
            name: "A".into(),
            geometry: Region {
                x: -100,
                y: 0,
                width: 100,
                height: 50,
            },
            scale_factor: 1.0,
        },
        MonitorInfo {
            name: "B".into(),
            geometry: Region {
                x: 0,
                y: 0,
                width: 100,
                height: 50,
            },
            scale_factor: 1.0,
        },
    ];
    assert_eq!(select_monitor_at(&monitors, -50, 10), Some(0));
    assert_eq!(select_monitor_at(&monitors, 50, 10), Some(1));
    assert_eq!(select_monitor_at(&monitors, 5000, 10), None);
}

#[test]
fn crop_to_monitor_scales_logical_to_physical() {
    // Full desktop pixmap 400x100 for a 200x50 logical desktop (scale 2).
    let mut full = ImageBuffer::filled(400, 100, Rgb::new(10, 10, 10));
    full.set_pixel(250, 10, Rgb::new(255, 0, 0)); // inside right monitor
                                                  // Pixmap scale is 2, so the monitors report DPR 2.0 (a mismatch with
                                                  // DPR 1.0 would rescale the crop down to logical size instead).
    let monitors: Vec<MonitorInfo> = two_monitors()
        .into_iter()
        .map(|mut m| {
            m.scale_factor = 2.0;
            m
        })
        .collect();
    let cropped = crop_to_monitor(&full, &monitors, 1).unwrap();
    assert_eq!((cropped.width(), cropped.height()), (200, 100));
    assert_eq!(cropped.pixel(50, 10), Rgb::new(255, 0, 0));
    let left = crop_to_monitor(&full, &monitors, 0).unwrap();
    assert_eq!(left.pixel(50, 10), Rgb::new(10, 10, 10));
}

#[test]
fn crop_to_monitor_rescales_when_scale_differs_from_dpr() {
    // Logical 200x100, pixmap 300x200 (non-uniform scale), right monitor
    // reports DPR 2 -> output must be 200x200 physical pixels.
    let full = ImageBuffer::filled(300, 200, Rgb::new(1, 2, 3));
    let monitors = vec![
        MonitorInfo {
            name: "L".into(),
            geometry: Region {
                x: 0,
                y: 0,
                width: 100,
                height: 100,
            },
            scale_factor: 1.0,
        },
        MonitorInfo {
            name: "R".into(),
            geometry: Region {
                x: 100,
                y: 0,
                width: 100,
                height: 100,
            },
            scale_factor: 2.0,
        },
    ];
    let cropped = crop_to_monitor(&full, &monitors, 1).unwrap();
    assert_eq!((cropped.width(), cropped.height()), (200, 200));
}

#[test]
fn composite_mixed_dpi_side_by_side_uses_physical_sizes() {
    use flameshot_capture::composite_monitors;
    // Left monitor at scale 1 (100px wide), right at scale 2 (200px wide):
    // canvas must be 300 wide — the right monitor starts after the left
    // monitor's *physical* width, not at logical_dx * its own scale.
    let left = ImageBuffer::filled(100, 50, Rgb::new(255, 0, 0));
    let right = ImageBuffer::filled(200, 100, Rgb::new(0, 0, 255));
    let monitors = vec![
        MonitorInfo {
            name: "L".into(),
            geometry: Region {
                x: 0,
                y: 0,
                width: 100,
                height: 50,
            },
            scale_factor: 1.0,
        },
        MonitorInfo {
            name: "R".into(),
            geometry: Region {
                x: 100,
                y: 0,
                width: 100,
                height: 50,
            },
            scale_factor: 2.0,
        },
    ];
    let canvas = composite_monitors(&[left, right], &monitors);
    assert_eq!((canvas.width(), canvas.height()), (300, 100));
    assert_eq!(canvas.pixel(50, 10), Rgb::new(255, 0, 0));
    assert_eq!(canvas.pixel(150, 10), Rgb::new(0, 0, 255));
    assert_eq!(canvas.pixel(299, 99), Rgb::new(0, 0, 255));
}

#[test]
fn unsupported_backend_reports_platform() {
    let cap = flameshot_capture::unsupported_capture();
    match cap.capture_full() {
        Err(CaptureError::UnsupportedPlatform) => {}
        other => panic!("expected UnsupportedPlatform, got {other:?}"),
    }
}
