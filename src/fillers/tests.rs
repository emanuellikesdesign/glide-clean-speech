use super::*;

const SAMPLE: &[u8] = br#"{"segments":[
    {"start":0.1,"end":0.3,"text":" Um,"},
    {"start":0.4,"end":0.6,"text":"go"}
]}"#;

#[test]
fn voxtral_31_uses_text_only_and_loads_legacy_transcripts_offline() {
    let args = transcription_args();
    assert!(args.iter().any(|s| s == "model=voxtral-mini-transcribe-3-1"));
    assert!(args.iter().any(|s| s == "language=en"));
    assert!(args.iter().any(|s| s == "context_bias=you know"));
    assert!(!args.iter().any(|s| s.starts_with("timestamp_granularities=") || s.starts_with("prompt=")));

    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    let root = Path::new("test.glide");
    let legacy = legacy_transcript_path(dir, root, b"audio");
    let current = transcript_path(dir, root, b"audio");
    fs::write(&legacy, br#"{"text":"legacy"}"#).unwrap();
    assert!(!current.exists());
    let read = |offline| verbatim_words(dir, root, b"audio", offline, &|| false).unwrap();
    assert_eq!(read(true)[0].text, "legacy");
    fs::write(&current, br#"{"text":"um go","segments":[]}"#).unwrap();
    assert_eq!(read(true)[0].text, "um");
    assert_eq!(read(false).len(), 2);
}

#[test]
fn nano_omits_temperature_and_small_restores_it_on_retry() {
    let words = cleanup::verbatim("Now um we can start.");
    let mut body = cleanup::request(DEFAULT_SELECTOR, &words, 0..words.len(), &cleanup::flags(&words)).unwrap();
    let original = body.clone();
    let (used, _) = with_backup(DEFAULT_SELECTOR, |name| {
        configure_selector(&mut body, name);
        assert_eq!(body["model"], name);
        assert_eq!(body["random_seed"], 0);
        if name == DEFAULT_SELECTOR {
            assert!(body.get("temperature").is_none());
            return Err(HttpError(503).into());
        }
        assert_eq!(body["temperature"], 0);
        assert_eq!(body["response_format"], original["response_format"]);
        Ok("ok".into())
    }).unwrap();
    assert_eq!(used, BACKUP_SELECTOR);
    configure_selector(&mut body, "mistral-5-0-nano");
    assert!(body.get("temperature").is_none());
}

#[test]
fn retry_only_unavailable_default_model() {
    let mut attempts = vec![];
    let (used, _) = with_backup(DEFAULT_SELECTOR, |model| {
        attempts.push(model.to_owned());
        if model == DEFAULT_SELECTOR {
            return Err(HttpError(503).into());
        }
        Ok("ok".into())
    })
    .unwrap();
    assert_eq!(used, BACKUP_SELECTOR);
    assert_eq!(attempts, ["mistral-5-nano", "mistral-small-2603"]);
    for (model, code) in [(DEFAULT_SELECTOR, 400), (DEFAULT_SELECTOR, 401), (BACKUP_SELECTOR, 503)] {
        let mut count = 0;
        assert!(
            with_backup(model, |_| {
                count += 1;
                Err(HttpError(code).into())
            })
            .is_err()
        );
        assert_eq!(count, 1);
    }
}

#[test]
fn selector_reads_only_final_text_from_typed_chunks() {
    let response = br#"{"choices":[{"finish_reason":"stop","message":{"content":[
        {"type":"thinking","thinking":[]},
        {"type":"text","text":"{\"deletions\":"},
        {"type":"text","text":"[]}"}
    ]}}]}"#;
    assert_eq!(completion(response).unwrap(), r#"{"deletions":[]}"#);
    assert!(completion(br#"{"choices":[{"finish_reason":"stop","message":{"content":[{"type":"thinking"}]}}]}"#).is_err());
    assert_eq!(completion(br#"{"choices":[{"finish_reason":"stop","message":{"content":"ok"}}]}"#).unwrap(), "ok");
}

#[test]
fn incomplete_chat_response_is_an_error() {
    assert!(
        completion(
            br#"{"choices":[{"finish_reason":"length","message":{"content":"partial"}}]}"#
        )
        .is_err()
    );
    assert!(completion(br#"{"choices":[]}"#).is_err());
}

#[test]
fn converts_seconds_and_rejects_unusable_times() {
    let words = parse(SAMPLE, 600.).unwrap();
    assert_eq!((words[0].start, words[0].end), (100., 300.));
    assert_eq!(candidates(&words), [(0, 1, "filler")]);
    assert!(parse(SAMPLE, 500.).is_err());
    for data in [
        r#"{"segments":[]}"#,
        r#"{"segments":[{"text":"Um go","start":0,"end":1}]}"#,
        r#"{"segments":[{"text":"go","start":1,"end":0.9}]}"#,
        r#"{"segments":[{"text":"go","start":0,"end":1},{"text":"on","start":0.9,"end":2}]}"#,
    ] {
        assert!(parse(data.as_bytes(), 2000.).is_err());
    }
}

#[test]
fn point_timestamps_preserve_context_without_proposing_empty_cuts() {
    let words = parse(
        br#"{"segments":[
        {"text":"um","start":0.4,"end":0.4},
        {"text":" you_know,","start":0.6,"end":1.0}
    ]}"#,
        1000.,
    )
    .unwrap();
    assert_eq!(words.len(), 2);
    assert_eq!(candidates(&words), [(1, 2, "possible filler")]);
}

#[test]
fn flags_only_the_first_copy_and_labels_uncertain_words() {
    let words = "I- we can we can you know start."
        .split_whitespace()
        .enumerate()
        .map(|(i, s)| Word {
            text: s.into(),
            start: i as f64 * 100.,
            end: i as f64 * 100. + 100.,
        })
        .collect::<Vec<_>>();
    assert_eq!(
        candidates(&words),
        [
            (0, 1, "possible restart"),
            (1, 3, "repeat"),
            (5, 7, "possible filler")
        ]
    );
    assert!(candidates(&words[3..5]).is_empty());
}

#[test]
fn caches_only_valid_results_by_project_and_audio() {
    let temp = tempfile::tempdir().unwrap();
    let key = |project: &str, audio: &[u8]| transcript_path(temp.path(), Path::new(project), audio);
    let path = key("one", b"audio");
    assert_ne!(path, key("two", b"audio"));
    assert_ne!(path, key("one", b"changed"));
    let decode = |data: &[u8]| parse(data, 600.);
    assert!(cached(&path, || anyhow::bail!("offline"), decode).is_err());
    assert!(cached(&path, || Ok(vec![]), decode).is_err());
    assert!(!path.exists());
    let first = cached(&path, || Ok(SAMPLE.into()), decode).unwrap();
    assert_eq!(
        first,
        cached(&path, || panic!("unexpected request"), decode).unwrap()
    );
}
