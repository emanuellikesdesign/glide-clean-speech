use super::*;

#[test]
fn parse_script_preserves_spans_and_strips_punctuation() {
    let s = Script::parse("Hello, world!\nThis is Glide—fast.");
    assert_eq!(s.len(), 5);
    assert_eq!(s.line_count, 2);
    assert_eq!(&s.text[s.words[0].start..s.words[0].end], "Hello,");
    assert_eq!(s.words[0].norm, "hello");
    assert_eq!(s.words[0].line, 0);
    assert_eq!(s.words[1].norm, "world");
    assert_eq!(s.words[2].line, 1);
    assert_eq!(s.words[4].norm, "glidefast");
}

#[test]
fn parse_empty_and_whitespace_script() {
    let s = Script::parse("   \n\t  ");
    assert!(s.is_empty());
    assert_eq!(s.len(), 0);
    assert_eq!(s.estimated_duration_secs(150.0), 0.0);
}

#[test]
fn voice_gate_starts_on_speech_and_pauses_after_hang_time() {
    let mut g = VoiceGate::default();
    assert!(!g.update(0.002, 0.05));
    assert!(!g.is_speaking());

    // Loud voice starts immediately.
    assert!(g.update(0.12, 0.05));
    assert!(g.is_speaking());

    // Brief breath (< 0.42s) stays speaking.
    assert!(g.update(0.002, 0.15));
    assert!(g.update(0.002, 0.15));

    // Sustained silence pauses.
    assert!(!g.update(0.002, 0.20));
    assert!(!g.is_speaking());
}

#[test]
fn tracker_scrolls_when_speaking_and_pauses_when_silent() {
    let mut t = Tracker::new("one two three four five six seven eight", 180.0, true);
    // Silent: should not advance.
    for _ in 0..20 {
        t.update(0.05, 0.001, false);
    }
    assert_eq!(t.word_index(), 0);

    // Speaking at 180 WPM (3 words/sec): advances.
    for _ in 0..30 {
        t.update(0.05, 0.15, false);
    }
    let after_speech = t.word_index();
    assert!(after_speech > 0, "expected tracker to advance while speaking");

    // Recording paused: never advances even with voice.
    t.update(0.2, 0.2, true);
    assert_eq!(t.word_index(), after_speech);

    // Stop speaking long enough for hang time to expire.
    for _ in 0..15 {
        t.update(0.05, 0.001, false);
    }
    let after_pause = t.word_index();
    for _ in 0..20 {
        t.update(0.05, 0.001, false);
    }
    assert_eq!(t.word_index(), after_pause, "expected tracker to stay paused in silence");

    // Reset returns to word 0.
    t.reset();
    assert_eq!(t.word_index(), 0);
    assert!(!t.is_speaking());
}

#[test]
fn apply_spoken_words_tracks_fuzzy_and_punctuation_without_jumping() {
    let text = "Welcome back to Glide. Today we are going to record a quick product demo and share it with the team. Welcome back later.";
    let mut t = Tracker::new(text, 150.0, true);
    assert!(t.apply_spoken_words("welcome back to glide"));
    assert_eq!(t.word_index(), 3);

    // Mild skip + punctuation.
    assert!(t.apply_spoken_words("today we're going to record"));
    assert_eq!(t.word_index(), 9);

    // Out-of-window noise should not jump to the end.
    assert!(!t.apply_spoken_words("supercalifragilistic xyz"));
    assert_eq!(t.word_index(), 9);
}

#[test]
fn grid_placements_round_trip_and_follow_screen_order() {
    let screen = ScreenRect::new(100., 40., 1200., 900.);
    for (i, p) in Placement::GRID.into_iter().enumerate() {
        assert_eq!(Placement::parse(p.as_str()), p);
        let rect = panel_rect(p, screen, screen, 0., (400., 200.), None);
        assert_eq!(rect.x, [116., 500., 884.][i % 3]);
        assert_eq!(rect.y, if p == Placement::Notch { 732. } else { [724., 390., 56.][i / 3] });
    }
}

#[test]
fn panel_rect_positions_notch_corners_and_floating() {
    let full = ScreenRect::new(0.0, 0.0, 1512.0, 982.0);
    let vis = ScreenRect::new(0.0, 70.0, 1512.0, 874.0);

    let notch = panel_rect(Placement::Notch, full, vis, 32.0, (560.0, 200.0), None);
    assert_eq!(notch.x, (1512.0 - 560.0) / 2.0);
    assert_eq!(notch.y, 982.0 - 32.0 - 200.0 - 4.0);

    let tl = panel_rect(Placement::TopLeft, full, vis, 0.0, (420.0, 220.0), None);
    assert_eq!(tl.x, 16.0);
    assert_eq!(tl.y, vis.y + vis.h - 220.0 - 16.0);

    let br = panel_rect(Placement::BottomRight, full, vis, 0.0, (420.0, 220.0), None);
    assert_eq!(br.x, vis.w - 420.0 - 16.0);
    assert_eq!(br.y, vis.y + 16.0);

    // Floating clamps out-of-bounds coordinates back onto screen.
    let fl = panel_rect(Placement::Floating, full, vis, 0.0, (500.0, 240.0), Some([9999.0, -200.0]));
    assert_eq!(fl.x, 1512.0 - 500.0 - 4.0);
    assert_eq!(fl.y, 4.0);
}

#[test]
fn scroll_target_keeps_active_line_near_eye_line() {
    // Line far down in a tall script.
    let y = target_scroll_y(400.0, 28.0, 180.0, 900.0, 0.35);
    assert!((y - (400.0 - (63.0 - 14.0))).abs() < 1e-6);

    // Clamped at top and bottom.
    assert_eq!(target_scroll_y(0.0, 28.0, 180.0, 900.0, 0.35), 0.0);
    assert_eq!(target_scroll_y(900.0, 28.0, 180.0, 900.0, 0.35), 720.0);
}
