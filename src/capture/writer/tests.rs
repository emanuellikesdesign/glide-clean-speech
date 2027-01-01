use super::Pauses;

#[test]
fn no_pauses_means_no_offset() {
    let p = Pauses::default();
    assert_eq!(p.offset_at(0.0), Some(0));
    assert_eq!(p.offset_at(1e6), Some(0));
    assert!(!p.is_paused());
}

#[test]
fn pause_drops_span_and_shifts_later_captures() {
    let mut p = Pauses::default();
    assert!(p.pause(100));
    assert!(!p.pause(120), "double pause is a no-op");
    assert!(p.is_paused());
    assert_eq!(p.offset_at(99.9), Some(0));
    assert_eq!(p.offset_at(100.0), None);
    assert_eq!(p.offset_at(5000.0), None, "open span drops everything after it");
    assert!(p.resume(160));
    assert_eq!(p.offset_at(159.5), None);
    assert_eq!(p.offset_at(160.0), Some(60));
    assert_eq!(p.total(), 60);
    assert!(p.pause(200));
    assert!(p.resume(230));
    assert_eq!(p.offset_at(180.0), Some(60));
    assert_eq!(p.offset_at(231.0), Some(90));
    assert_eq!(p.total(), 90);
}

#[test]
fn output_slots_stay_contiguous_across_pauses() {
    let mut p = Pauses::default();
    p.pause(10);
    p.resume(25);
    p.pause(30);
    p.resume(31);
    let out: Vec<i64> = (0..40).filter_map(|s| p.offset_at(s as f64).map(|o| s - o)).collect();
    assert_eq!(out, (0..out.len() as i64).collect::<Vec<_>>());
    assert_eq!(out.len(), 40 - 15 - 1);
}

#[test]
fn keep_cuts_captures_at_pause_boundaries() {
    let mut p = Pauses::default();
    assert_eq!(p.keep(1.0, 2.0), Some((1.0, 2.0, 0)));
    p.pause(10);
    assert_eq!(p.keep(9.4, 10.6), Some((9.4, 10.0, 0)), "tail inside the pause is cut");
    assert_eq!(p.keep(10.0, 11.0), None);
    p.resume(20);
    assert_eq!(p.keep(19.5, 20.7), Some((20.0, 20.7, 10)), "head inside the pause is cut");
    assert_eq!(p.keep(30.0, 31.0), Some((30.0, 31.0, 10)));
    // A capture spanning a whole pause keeps its longer side.
    assert_eq!(p.keep(9.0, 20.5), Some((9.0, 10.0, 0)));
}

#[test]
fn instant_resume_cancels_the_pause() {
    let mut p = Pauses::default();
    p.pause(50);
    assert!(p.resume(50));
    assert!(!p.is_paused());
    assert_eq!(p.offset_at(60.0), Some(0));
    assert!(!p.resume(70), "resume without pause is a no-op");
}
