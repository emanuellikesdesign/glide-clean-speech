use super::*;

fn fixture(text: &str, raw: &str) -> Selection {
    let words = verbatim(text);
    select(raw, 0..words.len(), &flags(&words))
}

#[test]
fn fillers_stutter_and_restart_keep_the_fluent_words() {
    for (text, a, b, expected) in [
        ("Please um open this window.", 1, 1, "Please open this window."),
        ("We we can share the recording.", 0, 0, "we can share the recording."),
        ("Let's change— let's keep the current layout for now.", 0, 1, "let's keep the current layout for now."),
    ] {
        let raw = json!({"deletions":[{"start_idx":a,"end_idx":b}]}).to_string();
        let selection = fixture(text, &raw);
        assert_eq!(selection.rejected, None);
        let kept = text
            .split_whitespace()
            .enumerate()
            .filter(|(i, _)| !selection.spans.iter().any(|r| r.contains(i)))
            .map(|(_, w)| w)
            .collect::<Vec<_>>()
            .join(" ");
        assert_eq!(kept, expected);
    }
}

#[test]
fn meaningful_like_and_you_know_survive_even_on_fallback() {
    for raw in [r#"{"deletions":[]}"#, "broken"] {
        assert!(fixture("I like the tools you know how to use.", raw).spans.is_empty());
    }
}

#[test]
fn shared_openings_do_not_erase_distinct_clauses() {
    for text in [
        "and I'm a product designer in the uh design team and I'm using this tool",
        "I want to show the demo um while I want to explain it",
    ] {
        let words = verbatim(text);
        let candidates = options(&(0..words.len()), &flags(&words));
        assert_eq!(candidates.len(), 1);
        assert_eq!(candidates[0].kind, Kind::Filler);
    }
}

#[test]
fn hesitation_after_a_dangling_connector_allows_a_restart() {
    let words = verbatim("we record a lot of um what is it called we record a lot here");
    let candidates = options(&(0..words.len()), &flags(&words));
    assert_eq!(candidates, vec![Flag { span: 0..10, kind: Kind::PossibleRestart }]);
}

#[test]
fn hints_cover_repeats_fillers_and_pauses_without_removing_adjacent_words() {
    let tokens = verbatim("We can we can [pause] um click here.");
    assert_eq!(
        flags(&tokens),
        vec![
            Flag { span: 0..2, kind: Kind::Repeat },
            Flag { span: 4..4, kind: Kind::Pause },
            Flag { span: 4..5, kind: Kind::Filler },
        ]
    );
    let words =
        [Word { text: "First".into(), start: 0., end: 200. }, Word { text: "Second".into(), start: 900., end: 1100. }];
    let tokens = timed(&words);
    assert_eq!(flags(&tokens), vec![Flag { span: 1..1, kind: Kind::Pause }]);
    assert!(select("bad", 0..2, &flags(&tokens)).spans.is_empty());
}

#[test]
fn reject_whole_chunk_and_use_only_safe_flags() {
    for invalid in [
        r#"{"deletions":[{"start_idx":3,"end_idx":2}]}"#,
        r#"{"deletions":[{"start_idx":2,"end_idx":2},{"start_idx":2,"end_idx":3}]}"#,
        r#"{"deletions":[{"start_idx":6,"end_idx":6},{"start_idx":3,"end_idx":3}]}"#,
        r#"{"deletions":[{"start_idx":8,"end_idx":8}]}"#,
        r#"{"deletions":[{"start_idx":1,"end_idx":2},{"start_idx":5,"end_idx":5}]}"#,
        r#"{"deletions":[{"start_idx":-1,"end_idx":0}]}"#,
        r#"{"deletions":[{"start_idx":0,"end_idx":0,"replacement":"rewrite"}]}"#,
        r#"{"deletions":[],"text":"rewrite"}"#,
    ] {
        let selection = fixture("Um I like to use the pen tool.", invalid);
        assert!(selection.rejected.is_some(), "{invalid}");
        assert_eq!(selection.spans, vec![0..1]);
    }
    assert!(fixture("um uh hi", "invalid").spans.is_empty());
}

#[test]
fn exact_quarter_and_global_chunk_indices() {
    let raw = r#"{"deletions":[{"start_idx":201,"end_idx":202}]}"#;
    let flags = [Flag { span: 201..203, kind: Kind::Repeat }];
    assert_eq!(select(raw, 200..208, &flags), Selection { spans: vec![201..203], rejected: None });
    assert!(select(raw, 202..210, &[]).rejected.is_some());
    assert!(select(raw, 200..207, &[]).rejected.is_some());
}

#[test]
fn sentence_boundaries_and_long_sentences_cover_every_word_once() {
    let mut words = verbatim(&"word ".repeat(1300));
    words[318].text.push('.');
    assert_eq!(chunks(&words)[0], 0..319);
    for n in [0, 1, 151, 200, 399, 400, 401, 599, 600, 801, 1300] {
        let ranges = chunks(&words[..n]);
        assert!(ranges.iter().all(|r| r.len() <= 400 && (n < 200 || r.len() >= 200)));
        assert!(ranges.into_iter().flatten().eq(0..n));
    }
}

#[test]
fn request_limits_data_and_hints_to_chunk() {
    let words = verbatim("Um earlier. [pause] Now uh open this window.");
    let body = request("test", &words, 2..7, &flags(&words)).unwrap();
    let input: Value = serde_json::from_str(body["messages"][1]["content"].as_str().unwrap()).unwrap();
    assert_eq!(input["words"][0], json!([2, "Now"]));
    assert_eq!(input["pause_before"], json!([2]));
    assert_eq!(input["candidates"], json!([{"kind":"filler","start_idx":3,"end_idx":3,"text":"uh"}]));
    assert_eq!(body["response_format"]["json_schema"]["strict"], true);
}

#[test]
fn reject_a_shift_to_the_word_before_a_filler() {
    let result = fixture("Here is the uh new menu.", r#"{"deletions":[{"start_idx":2,"end_idx":2}]}"#);
    assert_eq!(result.rejected, Some("indices do not match a candidate"));
    assert_eq!(result.spans, vec![3..4]);
}

#[test]
fn stutter_fragments_and_hesitation_separated_repeats_are_repeat_candidates() {
    let words = verbatim("th- thanks I- I think we go um go now.");
    let f = flags(&words);
    assert!(f.contains(&Flag { span: 0..1, kind: Kind::Repeat }), "{f:?}");
    assert!(f.contains(&Flag { span: 2..3, kind: Kind::Repeat }), "{f:?}");
    assert!(f.contains(&Flag { span: 6..8, kind: Kind::Repeat }), "{f:?}");
    // A hyphenated fragment that is not a prefix of the next word stays a
    // restart candidate, not a fallback deletion.
    let words = verbatim("Let's change— let's keep it.");
    assert!(flags(&words).iter().any(|x| x.kind == Kind::PossibleRestart));
    assert!(!flags(&words).iter().any(|x| x.kind == Kind::Repeat && x.span.start == 1));
    // The stutter fragment is a selectable candidate on its own.
    let selection = fixture("th- thanks for joining.", r#"{"deletions":[{"start_idx":0,"end_idx":0}]}"#);
    assert_eq!(selection.rejected, None);
    assert_eq!(selection.spans, vec![0..1]);
}

#[test]
fn repeats_across_hesitations_delete_first_copy_and_hesitation() {
    for (text, span) in [
        ("so we uhm we can go now and finish this today ok.", 1..3),
        ("the uhm the screen is really red right now today ok.", 0..2),
        ("we can uhm we can ship it to everyone right now today ok.", 0..3),
    ] {
        let words = verbatim(text);
        let f = flags(&words);
        assert!(f.contains(&Flag { span: span.clone(), kind: Kind::Repeat }), "{text}: {f:?}");
        let raw = json!({"deletions":[{"start_idx":span.start,"end_idx":span.end-1}]}).to_string();
        let selection = fixture(text, &raw);
        assert_eq!(selection.rejected, None, "{text}");
        assert_eq!(selection.spans, vec![span.clone()], "{text}");
    }
}

#[test]
fn common_hesitation_sounds_are_filler_candidates() {
    let words = verbatim("So ahm I think uhm we should ah go.");
    let f = flags(&words);
    for span in [1..2, 4..5, 7..8] {
        assert!(f.contains(&Flag { span: span.clone(), kind: Kind::Filler }), "{f:?}");
    }
    // Thoughtful hums are offered to the model but never fallback deletions.
    let words = verbatim("Hmm that is a good point.");
    let f = flags(&words);
    assert!(
        f.iter().any(|x| x.span.start == 0 && x.span.end == 1 && x.kind == Kind::PossibleFiller),
        "{f:?}"
    );
    assert!(!f.iter().any(|x| x.kind == Kind::Filler), "{f:?}");
    assert!(select("bad", 0..words.len(), &f).spans.is_empty());
}

#[test]
fn prefer_the_whole_abandoned_phrase_but_keep_it_out_of_fallback() {
    let words = verbatim("We are looking um we are making a new demo with the latest version of this tool.");
    let flags = flags(&words);
    assert_eq!(options(&(0..words.len()), &flags), vec![Flag { span: 0..4, kind: Kind::PossibleRestart }]);
    assert_eq!(select("bad", 0..words.len(), &flags).spans, vec![3..4]);
}
