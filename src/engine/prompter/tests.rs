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

fn paces(s: &Script) -> Vec<Pace> {
    s.words.iter().map(|w| w.pace).collect()
}

fn labels(s: &Script) -> Vec<String> {
    s.marks().iter().map(|m| m.label()).collect()
}

#[test]
fn script_markup_becomes_badges_without_leaving_the_saved_text() {
    let text = "It's one payment. [pause 2] No subscription.\n[slow] And every update [fast] is included. [/fast] [/slow] *Thanks.*";
    let s = Script::parse(text);
    assert_eq!(s.text, text, "the script is saved as plain text");
    let words: Vec<_> = s.words.iter().map(|w| &text[w.start..w.end]).collect();
    assert_eq!(words, ["It's", "one", "payment.", "No", "subscription.", "And", "every", "update", "is", "included.", "Thanks."]);
    assert_eq!(s.len(), 11, "badge text is not counted as words");
    assert_eq!(s.line_count, 2);
    assert_eq!(labels(&s), ["PAUSE 2", "SLOW", "FAST", "END", "END"]);
    let spans: Vec<_> = s.marks().iter().map(|m| &text[m.start..m.end]).collect();
    assert_eq!(spans, ["[pause 2]", "[slow]", "[fast]", "[/fast]", "[/slow]"]);
    assert_eq!(s.marks().iter().map(|m| m.word).collect::<Vec<_>>(), [3, 5, 8, 10, 10]);
    assert_eq!(paces(&s), [Pace::Normal; 5].into_iter().chain([Pace::Slow; 3]).chain([Pace::Fast; 2]).chain([Pace::Normal]).collect::<Vec<_>>());
    let e = s.emphasis();
    assert_eq!(e.len(), 1);
    assert_eq!(&text[e[0].start..e[0].end], "Thanks.");
}

#[test]
fn unknown_and_unclosed_markup_stays_plain_text() {
    let s = Script::parse("[foo] [pause two] [pause -1] [pause 2 [slow] later [/slow");
    assert!(s.marks().is_empty(), "{:?}", s.marks());
    let words: Vec<_> = s.words.iter().map(|w| w.norm.as_str()).collect();
    assert_eq!(words, ["foo", "pause", "two", "pause", "1", "pause", "2", "slow", "later", "slow"]);
    assert!(s.emphasis().is_empty());

    // A closing tag with nothing to close is text too.
    let s = Script::parse("[/slow] [/fast] [/pause] [Slow]");
    assert!(s.marks().is_empty());
    // Tags don't depend on case.
    assert_eq!(labels(&Script::parse("[Pause 2] [SLOW] x [/Slow]")), ["PAUSE 2", "SLOW", "END"]);

    // Spacing, case and units are tolerated.
    let s = Script::parse("[pause] [ PAUSE 2.5s ] [pause 3 seconds] [pause 0] [pause 60 sec]");
    assert_eq!(labels(&s), ["PAUSE 1", "PAUSE 2.5", "PAUSE 3", "PAUSE 0", "PAUSE 60"]);
    assert_eq!(s.pause_secs(0), 66.5);
    assert!(s.words.is_empty());

    // A pause separates words like a space.
    let s = Script::parse("pay[pause 2]ment");
    assert_eq!(s.len(), 2);
    assert_eq!(s.words[1].norm, "ment");
    assert_eq!(s.marks()[0].word, 1);
}

#[test]
fn nested_passages_follow_their_closing_tags() {
    use Pace::{Fast, Normal, Slow};
    let s = Script::parse("[slow] a [fast] b [/fast] c [/slow] d");
    assert_eq!(labels(&s), ["SLOW", "FAST", "END", "END"]);
    assert_eq!(paces(&s), [Slow, Fast, Slow, Normal]);

    // The same kind inside itself closes from the inside out.
    let s = Script::parse("[slow] a [slow] b [/slow] c [/slow] d");
    assert_eq!(paces(&s), [Slow, Slow, Slow, Normal]);

    // Tags that cross are not markup: the fast passage ends at its own tag.
    let s = Script::parse("[slow] a [fast] b [/slow] c [/fast] d");
    assert_eq!(labels(&s), ["FAST", "END"]);
    // Both stray tags are still words.
    assert_eq!(s.words.iter().map(|w| w.norm.as_str()).collect::<Vec<_>>(), ["slow", "a", "b", "slow", "c", "d"]);
    assert_eq!(paces(&s), [Normal, Normal, Fast, Fast, Fast, Normal]);

    // An inner passage left open doesn't close the outer one either.
    let s = Script::parse("[slow] a [fast] b [/slow]");
    assert!(s.marks().is_empty());
    assert_eq!(paces(&s), [Pace::Normal; 5]);
}

#[test]
fn emphasis_needs_a_word_between_its_asterisks() {
    let words = |text: &str| Script::parse(text).words.iter().map(|w| w.norm.clone()).collect::<Vec<_>>();
    fn ranges(text: &str) -> Vec<&str> {
        let s = Script::parse(text);
        s.emphasis().iter().map(|e| &text[e.start..e.end]).collect()
    }
    assert_eq!(ranges("*word*"), ["word"]);
    assert_eq!(ranges("a *two words* b"), ["two words"]);
    assert_eq!(ranges("*don't* *well-known*"), ["don't", "well-known"]);
    for plain in ["a*b*c", "2 * 3 * 4", "* word*", "*word *", "*word\nbreak*", "just * here", "*"] {
        assert!(ranges(plain).is_empty(), "{plain:?}");
    }
    assert_eq!(words("*word*"), ["word"]);
    assert_eq!(words("a *b* c"), ["a", "b", "c"]);
    assert_eq!(words("2 * 3"), ["2", "3"]);
}

#[test]
fn estimate_counts_words_speed_and_pauses() {
    // Six words at 150 words a minute take 2.4 seconds; the pause adds 4.
    let s = Script::parse("one two three four five six [pause 4]");
    assert!((s.estimated_duration_secs(150.0) - 6.4).abs() < 1e-9);
    assert!((s.estimated_duration_secs(300.0) - 5.2).abs() < 1e-9);
    assert_eq!(Script::parse("[pause 3] [pause 1.5]").estimated_duration_secs(150.0), 4.5);
    assert!((Script::parse("one two three").estimated_duration_secs(150.0) - 1.2).abs() < 1e-9);

    // A slow passage takes longer, a fast one less.
    let slow = Script::parse("[slow] one two [/slow] three");
    assert!((slow.estimated_duration_secs(150.0) - (0.8 / 0.75 + 0.4)).abs() < 1e-9);
    let fast = Script::parse("[fast] one two [/fast] three");
    assert!((fast.estimated_duration_secs(150.0) - (0.8 / 1.3 + 0.4)).abs() < 1e-9);
}

fn speak_until(t: &mut Tracker, word: usize) -> u32 {
    for tick in 0..200 {
        if t.word_index() >= word {
            return tick;
        }
        t.update(0.05, 0.15, false);
    }
    panic!("never reached word {word}");
}

#[test]
fn pause_holds_scrolling_until_it_elapses_or_speech_starts_again() {
    // Five words a second: "four" is reached in under a second.
    let mut t = Tracker::new("one two three [pause 2] four five six seven eight nine", 300.0, true);
    assert_eq!(t.pause_remaining(), 0.0);
    let reached = speak_until(&mut t, 3);
    assert_eq!(t.pause_remaining(), 2.0);
    let left = t.remaining_secs();

    // The reader keeps talking: the full pause is waited out.
    for _ in 0..19 {
        t.update(0.05, 0.15, false);
    }
    assert_eq!(t.word_index(), 3);
    assert!((t.pause_remaining() - 1.05).abs() < 1e-9, "{:?}", t.pause_remaining());
    assert!(t.remaining_secs() > left - 1.0, "the wait stays in the time left");
    let mut waited = 0;
    while t.word_index() == 3 {
        t.update(0.05, 0.15, false);
        waited += 1;
        assert!(waited < 30, "scrolling never resumed");
    }
    assert_eq!(t.pause_remaining(), 0.0);

    // Speech that starts again after a silence ends the wait sooner.
    let mut t = Tracker::new("one two three [pause 2] four five six seven eight nine", 300.0, true);
    speak_until(&mut t, 3);
    for _ in 0..12 {
        t.update(0.05, 0.001, false);
    }
    assert!(!t.is_speaking());
    assert!((t.pause_remaining() - 1.4).abs() < 1e-9, "time passes in the pause while the reader is silent");
    assert!(!t.update(0.05, 0.15, false), "the new speech ends the wait");
    assert_eq!(t.pause_remaining(), 0.0);
    let mut ticks = 1;
    while t.word_index() == 3 {
        t.update(0.05, 0.15, false);
        ticks += 1;
        assert!(ticks * 5 < reached * 5 + 40, "scrolling stayed held by the pause");
    }

    // A paused recording holds the pause too.
    let mut t = Tracker::new("[pause 2] one two three", 300.0, true);
    assert_eq!(t.pause_remaining(), 2.0);
    t.update(0.25, 0.15, true);
    assert_eq!(t.pause_remaining(), 2.0);
}

fn ticks_to_reach(script: &str, word: usize) -> usize {
    let mut t = Tracker::new(script, 180.0, true);
    let mut ticks = 0;
    while t.word_index() < word {
        t.update(0.05, 0.15, false);
        ticks += 1;
        assert!(ticks < 400, "never reached word {word}");
    }
    ticks
}

#[test]
fn slow_and_fast_passages_change_how_long_words_take() {
    let words = "one two three four five six seven eight nine ten";
    let normal = ticks_to_reach(words, 9);
    let slow = ticks_to_reach(&format!("[slow] {words} [/slow]"), 9);
    let fast = ticks_to_reach(&format!("[fast] {words} [/fast]"), 9);
    assert!(slow > normal && normal > fast, "slow={slow} normal={normal} fast={fast}");
    assert!((slow as f64 / fast as f64 - 1.3 / 0.75).abs() < 0.1, "slow={slow} fast={fast}");
    // Only the passage between the tags changes pace.
    let until_slow = ticks_to_reach(&format!("{words} [slow] {words} [/slow]"), 9);
    assert_eq!(until_slow, normal);
    let after_slow = ticks_to_reach(&format!("{words} [slow] {words} [/slow]"), 19);
    assert!(after_slow > normal * 2, "after_slow={after_slow} normal={normal}");
}

#[test]
fn manual_steps_and_script_edits_never_wait_at_a_pause() {
    let mut t = Tracker::new("one two [pause 5] three four", 150.0, false);
    t.update(0.25, 0.9, false);
    assert_eq!(t.word_index(), 0, "manual scrolling ignores the microphone");
    t.step_word(4);
    assert_eq!(t.word_index(), 3);
    assert_eq!(t.pause_remaining(), 0.0);
    assert!((t.remaining_secs() - t.script().reading_secs(3, 150.0)).abs() < 1e-9);

    t.jump_to_word(2);
    assert_eq!(t.pause_remaining(), 0.0);
    t.reset();
    t.set_auto_scroll(true);
    t.set_script("[pause 1] one two three");
    assert_eq!(t.pause_remaining(), 0.0, "editing the script doesn't make the reader wait");
    t.reset();
    assert_eq!(t.snapshot().pause_remaining, 1.0, "a pause at the start waits when reading begins");
}
