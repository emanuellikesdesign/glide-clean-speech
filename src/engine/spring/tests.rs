use super::*;

#[test]
fn minimum_momentum_stays_bounded_at_maximum_damping() {
    for fps in [10, 25, 30, 50, 60] {
        let mut s = NumberSpring::new(0., SpringConfig::new(1500., 200., 0.1));
        s.set_target(1000.);
        for _ in 0..fps * 6 {
            s.advance(1000. / fps as f64);
            assert!((0. ..=1001.).contains(&s.value), "{fps} fps: {}", s.value);
        }
        assert!(s.is_at_rest(), "{fps} fps: {}", s.value);
    }
}

#[test]
fn reaches_target_and_rests() {
    let mut s = NumberSpring::new(0.0, SpringConfig::SCREEN_FOCUSED);
    s.set_target(100.0);
    for _ in 0..600 {
        s.advance(1000.0 / 60.0);
    }
    assert!(s.is_at_rest());
    assert_eq!(s.value, 100.0);
}

#[test]
fn frame_rate_independent() {
    let run = |fps: f64| {
        let mut s = NumberSpring::new(0.0, SpringConfig::CURSOR_SMOOTH);
        s.set_target(500.0);
        let mut t = 0.0;
        while t < 250.0 {
            s.advance(1000.0 / fps);
            t += 1000.0 / fps;
        }
        s.value
    };
    // 250 ms sampled at 60 and 120 fps lands within a pixel.
    let (a, b) = (run(60.0), run(120.0));
    assert!((a - b).abs() < 25.0, "{a} vs {b}");
}

#[test]
fn instant_snaps() {
    let mut s = NumberSpring::new(0.0, SpringConfig::INSTANT);
    s.set_target(42.0);
    s.advance(1.0);
    assert_eq!(s.value, 42.0);
}

#[test]
fn underdamped_overshoots_overdamped_does_not() {
    let peak = |c: SpringConfig| {
        let mut s = NumberSpring::new(0.0, c);
        s.set_target(1.0);
        let mut m: f64 = 0.0;
        for _ in 0..2000 {
            s.advance(1.0);
            m = m.max(s.value);
        }
        m
    };
    assert!(peak(SpringConfig::new(1000.0, 5.0, 1.0)) > 1.05);
    assert!(peak(SpringConfig::SCREEN_SMOOTH) <= 1.0 + 1e-9);
}

#[test]
fn settle_time_is_bounded() {
    let t = SpringConfig::SCREEN_FOCUSED.settle_time_ms();
    assert!(t > 100.0 && t < 3000.0, "{t}");
}
