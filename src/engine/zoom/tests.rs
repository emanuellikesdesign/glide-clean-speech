use super::*;
use crate::project::model::Style;
use crate::project::recording::MouseKind;

fn click(t: f64, x: f64, y: f64) -> MouseEvent {
    MouseEvent { t, x, y, kind: MouseKind::Down, button: 0, cursor: 0 }
}

#[test]
fn auto_zoom_merges_nearby_clicks() {
    let mut tl = Timeline::default();
    let clicks = [click(1000.0, 0.0, 0.0), click(4000.0, 0.0, 0.0), click(12_000.0, 0.0, 0.0)];
    let z = auto_zooms(&clicks, 20_000.0, 2.0, &mut tl);
    assert_eq!(z.len(), 2);
    assert_eq!((z[0].start, z[0].end), (700.0, 6500.0));
    assert_eq!((z[1].start, z[1].end), (11_700.0, 14_500.0));
    // Clicks in the final second never zoom.
    assert!(auto_zooms(&[click(19_500.0, 0.0, 0.0)], 20_000.0, 2.0, &mut tl).is_empty());
}

#[test]
fn unzoomed_window_does_not_move() {
    let sizes = Sizes::new(&Style::default(), v2(1920.0, 1080.0));
    let (scale, off) = place(&sizes, Focus { point: v2(10.0, 10.0), zoom: 1.0, snap: 0.5 });
    assert_eq!(scale, 1.0);
    assert!(off.length() < 1e-9);
}

#[test]
fn zoom_on_corner_aligns_window_edge() {
    let mut style = Style::default();
    style.padding = 0.0;
    let sizes = Sizes::new(&style, v2(1920.0, 1080.0));
    // Top-left focus: zoomed window's top-left stays at the frame's top-left.
    let (scale, off) = place(&sizes, Focus { point: v2(0.0, 0.0), zoom: 2.0, snap: 0.25 });
    assert_eq!(scale, 2.0);
    assert!(off.length() < 1e-6, "{off:?}");
    // Bottom-right focus: the window is shifted left/up by its overflow.
    let (_, off) = place(&sizes, Focus { point: v2(1920.0, 1080.0), zoom: 2.0, snap: 0.25 });
    assert!((off.x + 1920.0).abs() < 1.0 && (off.y + 1080.0).abs() < 1.0, "{off:?}");
    // Centre focus: overflow split evenly.
    let (_, off) = place(&sizes, Focus { point: v2(960.0, 540.0), zoom: 2.0, snap: 0.25 });
    assert!((off.x + 960.0).abs() < 1.0, "{off:?}");
}

#[test]
fn clusters_split_far_apart_clicks() {
    let events = Events::new(vec![click(100.0, 100.0, 100.0), click(200.0, 120.0, 110.0), click(900.0, 1800.0, 900.0)]);
    let sizes = Sizes::new(&Style::default(), v2(1920.0, 1080.0));
    let z = Zoom { start: 0.0, end: 3000.0, ..Default::default() };
    let early = auto_focus(&z, &events, &sizes, 300.0).unwrap();
    assert_eq!(early, v2(110.0, 105.0));
    let late = auto_focus(&z, &events, &sizes, 1000.0).unwrap();
    assert_eq!(late, v2(1800.0, 900.0));
}
