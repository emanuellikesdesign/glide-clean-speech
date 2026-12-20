//! Build an isolated project draft. Only the caller can commit the edits.
use super::{Selected, cache_dir, read_track, selection};
use crate::engine::cleanup::cuts::{self, Cut};
use crate::engine::timemap::TimeMap;
use crate::project::{
    Package,
    model::{Project, SpeechMark},
    recording::Word,
};
use crate::transcribe::{downsample, wav};
use anyhow::{Context, Result, ensure};
use std::path::PathBuf;
use std::process::Command;
use std::{env, fs};

pub struct Draft {
    pub project: Project,
    /// Voice-over ID (None for a live microphone), and file-relative cut.
    pub cuts: Vec<(Option<u64>, Cut)>,
    pub skipped: Vec<String>,
    pub saved_ms: f64,
}

fn align(audio: &[u8], selected: &Selected) -> Result<Vec<(f64, f64, bool)>> {
    let root = PathBuf::from(env::var_os("HOME").context("HOME is unset")?)
        .join("Library/Application Support/Glide/alignment-v1");
    let python = root.join("venv/bin/python");
    let model = root.join("wav2vec2.onnx");
    ensure!(
        python.is_file() && model.is_file(),
        "run sh scripts/setup-alignment.sh to install local speech alignment"
    );
    let dir = tempfile::tempdir()?;
    fs::write(dir.path().join("track.wav"), audio)?;
    let words: Vec<_> = selected.words.iter().map(|w| &w.text).collect();
    fs::write(dir.path().join("words.json"), serde_json::to_vec(&words)?)?;
    let output = Command::new(python)
        .current_dir(dir.path())
        .env_remove("MISTRAL_API_KEY")
        .args(["-I", "-c", include_str!("../align.py")])
        .arg(model)
        .output()
        .context("starting local speech alignment")?;
    ensure!(
        output.status.success(),
        "local speech alignment failed: {}",
        String::from_utf8_lossy(&output.stderr)
            .lines()
            .last()
            .unwrap_or("no diagnostic")
    );
    let anchors: Vec<(f64, f64, bool)> = serde_json::from_slice(&output.stdout)?;
    ensure!(
        anchors.len() == words.len()
            && anchors.iter().all(|&(a, b, _)| 0. <= a && a < b)
            && anchors.windows(2).all(|w| w[0].1 <= w[1].0),
        "invalid alignment timestamps"
    );
    Ok(anchors)
}

pub fn prepare(pkg: &Package, base: &Project, model: &str) -> Result<Draft> {
    prepare_until(pkg, base, model, &|| false)
}

pub(crate) fn prepare_until(
    pkg: &Package,
    base: &Project,
    model: &str,
    canceled: &dyn Fn() -> bool,
) -> Result<Draft> {
    ensure!(!model.trim().is_empty(), "missing selection model name");
    ensure!(
        base.timeline.speech.is_empty(),
        "speech cleanup is already applied"
    );
    let root = pkg.root.canonicalize()?;
    let dir = cache_dir()?;
    let rec = pkg.load_recording()?;
    let duration = rec.meta.duration_ms;
    let mut draft = Draft {
        project: base.clone(),
        cuts: vec![],
        skipped: vec![],
        saved_ms: 0.,
    };
    let mut tracks: Vec<_> = base
        .timeline
        .voiceovers
        .iter()
        .enumerate()
        .map(|(i, vo)| (Some(i), &vo.file, 0))
        .collect();
    if tracks.is_empty() {
        let mic = rec
            .meta
            .mic
            .as_ref()
            .context("no microphone or voice-over")?;
        tracks.push((None, &mic.file, mic.track));
    }
    for (voice, file, track) in tracks {
        let stereo = read_track(pkg, file, track)?;
        let audio = wav(&downsample(&stereo));
        let selected = selection(&dir, &root, &audio, model, None, canceled)?;
        ensure!(!canceled(), "cleanup canceled");
        if !selected.removed.contains(&true) {
            continue;
        }
        let anchors = align(&audio, &selected)?;
        let words: Vec<_> = selected
            .words
            .into_iter()
            .zip(&anchors)
            .map(|(token, &(start, end, _))| Word {
                text: token.text,
                start,
                end,
            })
            .collect();
        let tl = &mut draft.project.timeline;
        let mut i = 0;
        while i < words.len() {
            if !selected.removed[i] {
                i += 1;
                continue;
            }
            let first = i;
            while i < words.len() && selected.removed[i] {
                i += 1;
            }
            let label = format!(
                "{} words {first}..={}",
                voice.map_or_else(
                    || "mic".into(),
                    |v| format!("voice-over {}", tl.voiceovers[v].id)
                ),
                i - 1
            );
            if [
                first.saturating_sub(1),
                first,
                i - 1,
                i.min(words.len() - 1),
            ]
            .iter()
            .any(|&j| !anchors[j].2)
            {
                draft.skipped.push(format!("{label}: uncertain alignment"));
                continue;
            }
            let Some(mut cut) = cuts::plan(&stereo, &words, first..i) else {
                draft.skipped.push(format!("{label}: no safe boundaries"));
                continue;
            };
            // AAC priming and capture clocks can put the last sample a
            // little beyond the screen duration or the voice recorder timer.
            if i == words.len() {
                let limit = voice.map_or(duration, |v| tl.voiceovers[v].duration);
                cut.end = cut.end.min(limit);
            }
            let applied = if let Some(index) = voice {
                let vo = &mut tl.voiceovers[index];
                let before = vo.playback_ms();
                cuts::apply_voice(vo, &cut).then(|| (Some(vo.id), before - vo.playback_ms()))
            } else {
                let before = TimeMap::new(&tl.slices, duration).duration();
                cuts::apply(tl, duration, &cut)
                    .then(|| (None, before - TimeMap::new(&tl.slices, duration).duration()))
            };
            if let Some((id, saved)) = applied {
                tl.speech.push(SpeechMark {
                    voice_id: id,
                    start: cut.start,
                    end: cut.end,
                    words: cut.words.clone(),
                });
                draft.cuts.push((id, cut));
                draft.saved_ms += saved;
            } else {
                draft.skipped.push(format!(
                    "{label}: intersects an edit or leaves a fragment under 100 ms"
                ));
            }
        }
    }
    Ok(draft)
}
