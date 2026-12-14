use flameshot_core::{Region, Rgb};
use flameshot_gui::{capture_allowed, outcome_disposition, EditorOutcome, OutcomeDisposition};
use flameshot_pixels::ImageBuffer;

fn outcome(pin: bool, cancelled: bool) -> EditorOutcome {
    EditorOutcome {
        image: ImageBuffer::filled(2, 2, Rgb::new(1, 2, 3)),
        selection: Region::default(),
        save: false,
        copy: false,
        pin,
        open_app: false,
        upload: false,
        cancelled,
    }
}

#[test]
fn pin_outcome_still_exports_before_pinning() {
    // Regression: daemon pin path must not discard save/copy export.
    assert_eq!(
        outcome_disposition(&outcome(true, false)),
        OutcomeDisposition::ExportThenPin
    );
    assert_eq!(
        outcome_disposition(&outcome(false, false)),
        OutcomeDisposition::ExportOnly
    );
    assert_eq!(
        outcome_disposition(&outcome(true, true)),
        OutcomeDisposition::Ignore
    );
}

#[test]
fn capture_is_blocked_while_editing() {
    assert!(capture_allowed(false));
    assert!(!capture_allowed(true));
}
