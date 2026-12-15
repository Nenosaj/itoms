use super::{Status, valid_date};

#[test]
fn deadline_requires_a_real_calendar_date() {
    for valid in ["0001-01-01", "2000-02-29", "2028-02-29", "9999-12-31"] {
        assert!(valid_date(valid), "{valid}");
    }
    for invalid in [
        "",
        "today",
        "0000-01-01",
        "2026-12-15T00:00:00Z",
        "2026-2-01",
        "1900-02-29",
        "2026-02-29",
        "2026-04-31",
        "2026-13-01",
        "2026-12-00",
        "２026-12-15",
    ] {
        assert!(!valid_date(invalid), "{invalid}");
    }
}

#[test]
fn lifecycle_matrix_covers_all_current_and_requested_status_pairs() {
    use Status::{Cancelled, Done, InProgress, OnHold, Open};
    let statuses = [Open, InProgress, OnHold, Done, Cancelled];
    let expected = [
        [true, true, true, true, true],
        [false, true, true, true, true],
        [false, true, true, true, true],
        [true, false, false, true, false],
        [false, false, false, false, false],
    ];
    for (current, row) in statuses.into_iter().zip(expected) {
        for (next, allowed) in statuses.into_iter().zip(row) {
            assert_eq!(
                current.allowed().contains(&next),
                allowed,
                "{current:?} -> {next:?}"
            );
        }
    }
}
