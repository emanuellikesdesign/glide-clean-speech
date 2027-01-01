use super::*;
use crate::project::recording::MouseEvent;

fn ev(t: f64, x: f64, kind: MouseKind) -> MouseEvent {
    MouseEvent { t, x, y: 100.0, kind, button: 0, cursor: 0 }
}

fn model<'a>(events: &'a Events, style: &'a CursorStyle) -> CursorModel<'a> {
    CursorModel { events, style, slices: &[], source_start: 0.0, source_end: 10_000.0 }
}

#[test]
fn glides_onto_upcoming_click() {
    let events = Events::new(vec![
        ev(0.0, 0.0, MouseKind::Move),
        ev(100.0, 50.0, MouseKind::Move),
        ev(400.0, 300.0, MouseKind::Down),
        ev(450.0, 300.0, MouseKind::Up),
    ]);
    let style = CursorStyle::default();
    let m = model(&events, &style);
    // 0 ms: the click at 400 ms is within 500 ms, so head to it.
    assert_eq!(m.target(0.0).unwrap().x, 300.0);
    // Without smoothing, follow the raw position.
    let raw = CursorStyle { smoothing: None, ..style };
    assert_eq!(model(&events, &raw).target(150.0).unwrap().x, 50.0);
}

#[test]
fn tilt_follows_horizontal_travel() {
    let events = Events::new(vec![ev(0.0, 0.0, MouseKind::Move), ev(500.0, 400.0, MouseKind::Move)]);
    let style = CursorStyle { click_snap_ms: 0.0, ..Default::default() };
    let m = model(&events, &style);
    let a = m.tilt(600.0);
    assert!(a > 0.0 && a <= 20.0, "{a}");
    assert_eq!(m.tilt(2000.0), 0.0);
}

#[test]
fn press_and_idle() {
    let events = Events::new(vec![
        ev(0.0, 0.0, MouseKind::Move),
        ev(1000.0, 0.0, MouseKind::Down),
        ev(1100.0, 0.0, MouseKind::Up),
    ]);
    let style = CursorStyle { hide_idle_ms: Some(2000.0), ..Default::default() };
    let m = model(&events, &style);
    assert_eq!(m.fade(900.0)[1], PRESS_SCALE);
    assert_eq!(m.fade(1050.0)[1], PRESS_SCALE);
    assert_eq!(m.fade(500.0), VISIBLE);
    assert_eq!(m.fade(4000.0), HIDDEN);
}

#[test]
fn circle_effect_lifecycle() {
    let events = Events::new(vec![ev(1000.0, 10.0, MouseKind::Down)]);
    assert!(circle_effects(&events, 990.0).is_empty());
    let mid = circle_effects(&events, 1060.0);
    assert_eq!(mid.len(), 1);
    assert!(mid[0].alpha > 0.1 && mid[0].scale > 0.5, "{:?}", mid[0]);
    assert!(circle_effects(&events, 1500.0).is_empty());
}
