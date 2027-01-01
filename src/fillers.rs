//! Read-only inspection of raw narration. Keep cloud transcripts separate
//! from editable captions, even when the same recording supplies both.
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::{env, fs, thread, time::Duration};

use anyhow::{Context, Result, ensure};
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tempfile::NamedTempFile;

use crate::engine::cleanup::{self, Kind};
use crate::project::{Package, recording::Word};
use crate::transcribe::{downsample, wav};

const MODEL: &str = "voxtral-mini-transcribe-3-1";
const BIAS: [&str; 10] = ["uhm", "ahm", "uh", "ah", "um", "er", "erm", "hmm", "like", "you know"];
// Only used to locate pre-3.1 responses on disk.
const LEGACY_BIAS: &[u8] = b"uhm\0ahm\0uh\0ah\0um\0er\0erm\0hmm\0like\0you_know";

pub const DEFAULT_SELECTOR: &str = "mistral-5-nano";
const BACKUP_SELECTOR: &str = "mistral-small-2603";

pub fn report(pkg: &Package, selector: Option<&str>) -> Result<()> {
    if let Some(model) = selector {
        ensure!(!model.trim().is_empty(), "missing selection model name");
    }
    let project = pkg.load_project()?;
    let voices = &project.timeline.voiceovers;
    if voices.is_empty() {
        let rec = pkg.load_recording()?;
        let mic = rec
            .meta
            .mic
            .context("no voice-over or microphone track in this project")?;
        inspect(pkg, &mic.file, mic.track, "microphone", selector)?;
    } else {
        for vo in voices {
            inspect(pkg, &vo.file, 0, &format!("voice-over {}", vo.id), selector)?;
        }
    }
    Ok(())
}

fn inspect(
    pkg: &Package,
    file: &str,
    track: usize,
    label: &str,
    selector: Option<&str>,
) -> Result<()> {
    let root = pkg.root.canonicalize()?;
    let stereo = read_track(pkg, file, track)?;
    let mono = downsample(&stereo);
    let audio = wav(&mono);
    let dir = cache_dir()?;
    if let Some(model) = selector {
        selection(&dir, &root, &audio, model, Some(label), &|| false)?;
        return Ok(());
    }
    let legacy = legacy_word_path(&dir, &root, &audio);
    let words = if legacy.try_exists()? && !transcript_path(&dir, &root, &audio).try_exists()? {
        parse(&fs::read(legacy)?, mono.len() as f64 / 16.0)?
    } else {
        timed_mono(&root, &mono, &|| false)?
    };
    print_timed(&words, label);
    Ok(())
}

/// Voxtral's transcript of a track, with word timings from the local tool.
/// The transcript is cached per recording, so audio is uploaded only once.
pub fn timed_mono(root: &Path, mono: &[f32], canceled: &dyn Fn() -> bool) -> Result<Vec<Word>> {
    let audio = wav(mono);
    let dir = cache_dir()?;
    let tokens = verbatim_words(&dir, root, &audio, false, canceled)?;
    let anchors = alignment::align(&audio, &tokens)?;
    Ok(tokens
        .into_iter()
        .zip(anchors)
        .map(|(token, (start, end, _))| Word { text: token.text, start, end })
        .collect())
}

fn cache_dir() -> Result<PathBuf> {
    Ok(PathBuf::from(env::var_os("HOME").context("HOME is unset")?)
        .join("Library/Caches/Glide/fillers"))
}

fn read_track(pkg: &Package, file: &str, track: usize) -> Result<Vec<[f32; 2]>> {
    let root = pkg.root.canonicalize()?;
    let path = pkg
        .rec(file)
        .canonicalize()
        .context("cannot locate narration")?;
    ensure!(
        path.starts_with(root.join("recording")),
        "voice file outside recording directory"
    );
    let samples = crate::media::read_audio(&path, track)?;
    ensure!(
        samples
            .iter()
            .any(|s| ((s[0] + s[1]) * 0.5).abs() > crate::export::audio::SILENT_PEAK),
        "narration is silent"
    );
    Ok(samples)
}

fn print_timed(words: &[Word], label: &str) {
    println!("{label}: {} words (seconds from track start)", words.len());
    let points = words.iter().filter(|w| w.start == w.end).count();
    if points > 0 {
        println!("{points} zero-duration words excluded from candidate cuts");
    }
    for (i, w) in words.iter().enumerate() {
        println!(
            "{i:4}  {:.3}..{:.3}  {:?}",
            w.start / 1000.,
            w.end / 1000.,
            w.text
        );
    }
    let cuts = candidates(words);
    println!("{} candidate cuts (dry run)", cuts.len());
    for (i, end, reason) in cuts {
        let text = words[i..end]
            .iter()
            .map(|w| w.text.as_str())
            .collect::<Vec<_>>()
            .join(" ");
        println!(
            "{:.3}..{:.3}  {reason}: {text:?}",
            words[i].start / 1000.,
            words[end - 1].end / 1000.
        );
    }
}

fn legacy_word_path(dir: &Path, project: &Path, audio: &[u8]) -> PathBuf {
    let mut hash = Sha256::new();
    hash.update(project.as_os_str().as_encoded_bytes());
    hash.update(b"\0word\0");
    hash.update("voxtral-mini-latest");
    hash.update(LEGACY_BIAS);
    hash.update(audio);
    dir.join(format!("{:x}.json", hash.finalize()))
}

fn transcript_path(dir: &Path, project: &Path, audio: &[u8]) -> PathBuf {
    let mut hash = Sha256::new();
    hash.update(project.as_os_str().as_encoded_bytes());
    hash.update(b"\0transcription\0");
    hash.update(transcription_args().join("\0"));
    hash.update(audio);
    dir.join(format!("{:x}.json", hash.finalize()))
}

fn cached<T>(
    path: &Path,
    fetch: impl FnOnce() -> Result<Vec<u8>>,
    decode: impl Fn(&[u8]) -> Result<T>,
) -> Result<T> {
    if path.try_exists()? {
        return decode(&fs::read(path)?).context("invalid cached Mistral response");
    }
    let data = fetch()?;
    let value = decode(&data)?;
    let dir = path.parent().context("missing cache directory")?;
    fs::create_dir_all(dir)?;
    let mut temp = NamedTempFile::new_in(dir)?;
    temp.write_all(&data)?;
    temp.persist(path)?;
    Ok(value)
}

fn transcription_args() -> Vec<String> {
    let mut args = vec![
        "-F".to_owned(),
        "file=@voice.wav;type=audio/wav".to_owned(),
        "-F".to_owned(),
        "language=en".to_owned(),
        "-F".to_owned(),
        format!("model={MODEL}"),
    ];
    for hint in BIAS {
        args.push("-F".to_owned());
        args.push(format!("context_bias={hint}"));
    }
    args
}

fn transcribe(audio: &[u8], canceled: &dyn Fn() -> bool) -> Result<Vec<u8>> {
    let dir = tempfile::tempdir()?;
    fs::write(dir.path().join("voice.wav"), audio)?;
    send(dir.path(), &transcription_args(), "audio/transcriptions", canceled)
}

fn curl(dir: &Path) -> Command {
    let mut cmd = Command::new("/usr/bin/curl");
    cmd.current_dir(dir).env_remove("MISTRAL_API_KEY").args([
        "-q",
        "--silent",
        "--max-time",
        "120",
        "--connect-timeout",
        "10",
        "--header",
        "@-",
        "--write-out",
        "%{http_code}",
    ]);
    cmd
}

#[derive(Debug)]
struct HttpError(u16);
impl std::fmt::Display for HttpError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Mistral request failed (HTTP {})", self.0)
    }
}
impl std::error::Error for HttpError {}

// Retry transient throttling (429) and server errors with backoff. A 429 can
// also mean a deterministic per-request size limit; that just fails after the
// last attempt.
const RETRY_DELAYS: [u64; 3] = [2, 5, 15];

fn send(dir: &Path, args: &[String], endpoint: &str, canceled: &dyn Fn() -> bool) -> Result<Vec<u8>> {
    ensure!(!canceled(), "cleanup canceled");
    let key = crate::mistral_key::key()?;
    let url = format!("https://api.mistral.ai/v1/{endpoint}");
    for attempt in 0..RETRY_DELAYS.len() + 1 {
        // Pass the authorization header through a pipe, never argv or curl diagnostics.
        let mut cmd = curl(dir);
        cmd.args(args);
        let mut child = cmd
            .arg(&url)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()?;
        let header = writeln!(
            child.stdin.take().unwrap(),
            "Authorization: Bearer {}",
            std::str::from_utf8(&key)?
        );
        let output = child.wait_with_output()?;
        header.context("could not send Mistral authorization")?;
        ensure!(
            output.status.success(),
            "Mistral connection failed (curl {})",
            output.status
        );
        let mut body = output.stdout;
        ensure!(body.len() >= 3, "missing Mistral HTTP status");
        let status = body.split_off(body.len() - 3);
        let code = std::str::from_utf8(&status)?.parse::<u16>()?;
        if code == 200 {
            return Ok(body);
        }
        if attempt == RETRY_DELAYS.len() || !(code == 429 || (500..=599).contains(&code)) {
            return Err(HttpError(code).into());
        }
        eprintln!(
            "Mistral HTTP {code}; retrying in {}s (attempt {}/{})",
            RETRY_DELAYS[attempt],
            attempt + 1,
            RETRY_DELAYS.len()
        );
        for _ in 0..RETRY_DELAYS[attempt] * 10 {
            thread::sleep(Duration::from_millis(100));
            ensure!(!canceled(), "cleanup canceled");
        }
    }
    unreachable!()
}

fn completion(data: &[u8]) -> Result<String> {
    let response: Value = serde_json::from_slice(data).context("invalid Mistral chat response")?;
    let choice = &response["choices"][0];
    ensure!(
        choice["finish_reason"] == "stop",
        "Mistral returned an incomplete completion"
    );
    let text = match &choice["message"]["content"] {
        Value::String(text) => text.clone(),
        // Reasoning models can return typed chunks. Only the final answer
        // belongs in the structured deletion list.
        Value::Array(parts) => {
            let mut answer = String::new();
            for part in parts.iter().filter(|p| p["type"] == "text") {
                answer.push_str(part["text"].as_str().context("invalid Mistral text chunk")?);
            }
            answer
        }
        _ => anyhow::bail!("Mistral returned no text"),
    };
    ensure!(!text.trim().is_empty(), "Mistral returned empty content");
    Ok(text)
}

fn chat(dir: &Path, project: &Path, body: Value, offline: bool, canceled: &dyn Fn() -> bool) -> Result<String> {
    let data = serde_json::to_vec(&body)?;
    let mut hash = Sha256::new();
    hash.update(project.as_os_str().as_encoded_bytes());
    hash.update(b"\0chat\0");
    hash.update(&data);
    let path = dir.join(format!("{:x}.json", hash.finalize()));
    cached(
        &path,
        || {
            ensure!(
                !offline,
                "No cached transcript for this recording. No audio was uploaded."
            );
            let temp = tempfile::tempdir()?;
            fs::write(temp.path().join("request.json"), data)?;
            let args = vec![
                "-H".to_owned(),
                "Content-Type: application/json".to_owned(),
                "--data-binary".to_owned(),
                "@request.json".to_owned(),
            ];
            send(temp.path(), &args, "chat/completions", canceled)
        },
        completion,
    )
}

fn with_backup<'a>(
    model: &'a str,
    mut call: impl FnMut(&str) -> Result<String>,
) -> Result<(&'a str, String)> {
    match call(model) {
        Ok(text) => Ok((model, text)),
        Err(e)
            if model == DEFAULT_SELECTOR
                && matches!(
                    e.downcast_ref::<HttpError>(),
                    Some(HttpError(404 | 429 | 500..=599))
                ) =>
        {
            eprintln!("{model}: {e}; trying {BACKUP_SELECTOR}");
            Ok((BACKUP_SELECTOR, call(BACKUP_SELECTOR)?))
        }
        Err(e) => Err(e),
    }
}

struct Selected {
    words: Vec<cleanup::Token>,
    removed: Vec<bool>,
}

fn selection(
    dir: &Path,
    root: &Path,
    audio: &[u8],
    model: &str,
    report: Option<&str>,
    canceled: &dyn Fn() -> bool,
) -> Result<Selected> {
    ensure!(!canceled(), "cleanup canceled");
    let words = verbatim_words(dir, root, audio, false, canceled)?;
    select_words(dir, root, words, model, report, canceled)
}

#[derive(Deserialize)]
struct TextResponse {
    text: String,
}

fn legacy_transcript_path(dir: &Path, root: &Path, audio: &[u8]) -> PathBuf {
    let prompt = "Produce only a verbatim English transcript of the recording. Keep every audible filled pause and hesitation sound (uh, um, uhm, ahm, ah, erm, hmm) exactly where heard, plus every repeated word, partial word, stutter and abandoned phrase. Write a stutter fragment as its own hyphenated word before the fluent word (w- wait, I- I think, th- thanks). Do not smooth, infer or add speech. Mark silence lasting at least half a second with [pause].";
    let mut hash = Sha256::new();
    hash.update(root.as_os_str().as_encoded_bytes());
    hash.update(b"\0verbatim\0");
    hash.update("voxtral-mini-latest");
    hash.update(LEGACY_BIAS);
    hash.update(prompt);
    hash.update(audio);
    dir.join(format!("{:x}.json", hash.finalize()))
}

fn verbatim_words(
    dir: &Path,
    root: &Path,
    audio: &[u8],
    offline: bool,
    canceled: &dyn Fn() -> bool,
) -> Result<Vec<cleanup::Token>> {
    let mut path = transcript_path(dir, root, audio);
    if offline && !path.try_exists()? {
        path = legacy_transcript_path(dir, root, audio);
    }
    if offline && !path.try_exists()? {
        // Reconstruct the old cache key only. Never send base64 narration to chat.
        use base64::{Engine, engine::general_purpose::STANDARD};
        let prompt = "Produce only a verbatim English transcript of the recording. Keep every audible filled pause, hesitation sound, repeated word, partial word, stutter and abandoned phrase exactly where heard. Do not smooth, infer or add speech. Mark silence lasting at least half a second with [pause].";
        let text = chat(dir, root, json!({
            "model":"voxtral-small-latest","temperature":0,
            "messages":[{"role":"user","content":[{"type":"text","text":prompt},
                {"type":"input_audio","input_audio":STANDARD.encode(audio)}]}]
        }), true, canceled)?;
        let words = cleanup::verbatim(&text);
        ensure!(!words.is_empty(), "no speech in cached transcript");
        return Ok(words);
    }
    cached(
        &path,
        || {
            ensure!(
                !offline,
                "No cached transcript for this recording. No audio was uploaded."
            );
            transcribe(audio, canceled)
        },
        |data| {
            let response: TextResponse =
                serde_json::from_slice(data).context("invalid Voxtral transcription")?;
            let words = cleanup::verbatim(&response.text);
            ensure!(!words.is_empty(), "no speech in Voxtral transcript");
            Ok(words)
        },
    )
    .context("Voxtral transcription failed")
}

fn configure_selector(body: &mut Value, name: &str) {
    body["model"] = json!(name);
    // Nano controls temperature through reasoning_effort. Restore the
    // original setting when the same request is retried with Small 4.
    if matches!(name, DEFAULT_SELECTOR | "mistral-5-0-nano") {
        body.as_object_mut().unwrap().remove("temperature");
    } else {
        body["temperature"] = json!(0);
    }
}

fn select_words(
    dir: &Path,
    root: &Path,
    words: Vec<cleanup::Token>,
    model: &str,
    report: Option<&str>,
    canceled: &dyn Fn() -> bool,
) -> Result<Selected> {
    let flags = cleanup::flags(&words);
    if let Some(label) = report {
        println!(
            "{label}: {} words (zero-based, inclusive indices; dry run)",
            words.len()
        );
    }
    let mut removed = vec![false; words.len()];
    for chunk in cleanup::chunks(&words) {
        let Some(mut body) = cleanup::request(model, &words, chunk.clone(), &flags) else {
            continue;
        };
        let (used, answer) = with_backup(model, |name| {
            ensure!(!canceled(), "cleanup canceled");
            configure_selector(&mut body, name);
            chat(dir, root, body.clone(), false, canceled)
        })
        .with_context(|| format!("selection failed for words {chunk:?}"))?;
        let selection = cleanup::select(&answer, chunk.clone(), &flags);
        if report.is_some() {
            println!("{used}: words {}..={}", chunk.start, chunk.end - 1);
        }
        if let Some(reason) = selection.rejected {
            eprintln!("Rejected model response ({reason}); using code flags only");
        }
        for span in selection.spans {
            if report.is_some() {
                let phrase = words[span.clone()]
                    .iter()
                    .map(|w| w.text.as_str())
                    .collect::<Vec<_>>()
                    .join(" ");
                println!("{}..={}  {phrase:?}", span.start, span.end - 1);
            }
            removed[span].fill(true);
        }
    }
    if report.is_some() {
        let kept = words
            .iter()
            .zip(&removed)
            .filter(|(_, drop)| !**drop)
            .map(|(w, _)| w.text.as_str())
            .collect::<Vec<_>>();
        println!(
            "{} words selected. Preview: {}",
            words.len() - kept.len(),
            kept.join(" ")
        );
    }
    Ok(Selected { words, removed })
}

mod alignment;
pub use alignment::load_transcript;
pub(crate) use alignment::prepare_until;
pub use alignment::{Draft, prepare, reanalyze};

#[derive(Deserialize)]
struct Response {
    segments: Vec<Segment>,
}

#[derive(Deserialize)]
struct Segment {
    start: f64,
    end: f64,
    text: String,
}

fn parse(data: &[u8], duration_ms: f64) -> Result<Vec<Word>> {
    let response: Response =
        serde_json::from_slice(data).context("invalid Voxtral transcription")?;
    ensure!(
        !response.segments.is_empty(),
        "Voxtral returned no timed words"
    );
    let mut words = Vec::new();
    let mut previous = 0.;
    for s in response.segments {
        ensure!(
            s.text.split_whitespace().count() == 1,
            "Voxtral did not return individual word timestamps"
        );
        let (start, end) = (s.start * 1000., s.end * 1000.);
        ensure!(
            start >= previous && end >= start && end <= duration_ms,
            "invalid Voxtral word timing at index {}",
            words.len()
        );
        words.push(Word {
            start,
            end,
            text: s.text.trim().into(),
        });
        previous = end;
    }
    Ok(words)
}

// Half-open word ranges. Ambiguous phrases are for manual inspection only.
fn candidates(words: &[Word]) -> Vec<(usize, usize, &'static str)> {
    cleanup::flags(&cleanup::timed(words))
        .into_iter()
        .filter_map(|f| {
            let reason = match f.kind {
                Kind::Pause => return None,
                Kind::Filler => "filler",
                Kind::Repeat => "repeat",
                Kind::PossibleFiller => "possible filler",
                Kind::PossibleRestart => "possible restart",
            };
            words[f.span.clone()]
                .iter()
                .all(|w| w.end > w.start)
                .then_some((f.span.start, f.span.end, reason))
        })
        .collect()
}

#[cfg(test)]
mod tests {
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
}
