//! A recording's audio reaches the editor and the export: track levels are
//! measured (and silence explained), the playback mix follows mutes while
//! the project is open, and the exported MP4 carries the sound. Playing
//! through the speakers is checked by the GUI play-test in
//! scripts/selftest.sh.

use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

use glide::app::editor::{Editor, TrackPeaks, silence_note};
use glide::export::{self, Job, Source};
use glide::project::model::{ExportSettings, Quality};
use glide::render::Gpu;

fn package(name: &str, tone: Option<f64>) -> (std::path::PathBuf, std::path::PathBuf) {
    let dir = std::env::temp_dir().join(format!("glide-audio-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("Audio.glide");
    glide::synth::write_package(&path, 2.0, 640, 400).unwrap();
    if let Some(hz) = tone {
        glide::synth::add_tone(&path, hz).unwrap();
    }
    (dir, path)
}

fn wait(mut done: impl FnMut() -> bool) {
    let t = Instant::now();
    while !done() {
        assert!(t.elapsed() < Duration::from_secs(20), "timed out");
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn peaks(ed: &Editor) -> TrackPeaks {
    let mut p = None;
    wait(|| {
        p = *ed.peaks.lock().unwrap();
        p.is_some()
    });
    p.unwrap()
}

#[test]
fn track_levels_explain_a_silent_recording() {
    let (dir, path) = package("levels", Some(880.0));
    let ed = Editor::open(&path, Gpu::headless().unwrap()).unwrap();
    let p = peaks(&ed);
    assert!(p.system.is_some_and(|v| (v - 0.1).abs() < 0.01), "{p:?}");
    assert!(p.mic.is_none());
    assert!(!TrackPeaks::silent(p.system));
    drop(ed);

    // Same recording with a silent system track and no microphone.
    let (_, mut rec) = glide::project::Package::new(&path).load().unwrap();
    glide::app::player::write_wav(&glide::project::Package::new(&path).rec("system.wav"), &vec![[0.0; 2]; 96_000]).unwrap();
    let ed = Editor::open(&path, Gpu::headless().unwrap()).unwrap();
    let p = peaks(&ed);
    assert!(TrackPeaks::silent(p.system), "{p:?}");
    assert!(silence_note(&ed.rec, p).contains("microphone was off"));
    rec.meta.system_audio = None;
    assert!(silence_note(&rec, p).contains("no audio"));
    drop(ed);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn playback_mix_follows_mutes_while_open() {
    let (dir, path) = package("mix", Some(880.0));
    let mut ed = Editor::open(&path, Gpu::headless().unwrap()).unwrap();
    let settle = |ed: &mut Editor| {
        wait(|| {
            ed.tick();
            !ed.audio.mixing()
        })
    };
    settle(&mut ed);
    assert!(ed.audio.has_audio(), "the tone is mixed for playback");
    let mut d = ed.project.clone();
    d.style.audio.mute_system = true;
    ed.commit(d);
    settle(&mut ed);
    assert!(!ed.audio.has_audio(), "muted: nothing to play");
    let mut d = ed.project.clone();
    d.style.audio.mute_system = false;
    d.style.audio.volume = 0.5;
    ed.commit(d);
    settle(&mut ed);
    assert!(ed.audio.has_audio(), "unmuted again");
    drop(ed);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn export_carries_the_recorded_sound() {
    let (dir, path) = package("export", Some(880.0));
    let pkg = glide::project::Package::new(&path);
    let (project, recording) = pkg.load().unwrap();
    let output = dir.join("out.mp4");
    let settings = ExportSettings { height: 240, fps: 10, quality: Quality::Web, ..Default::default() };
    let job = Job { project, recording, source: Source::Package(path.clone()), settings, output: output.clone() };
    export::run(&job, &mut |_| {}, &AtomicBool::new(false)).unwrap();
    let audio = glide::media::read_audio(&output, 0).expect("the export has an audio track");
    let level = glide::audiocheck::analyze(&audio, 880.0);
    assert!(level.tone_seconds > 1.8, "{level:?}");
    assert!((level.tone_db + 23.0).abs() < 1.5, "{level:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// `parts`, each a source range in ms and its speed, as the timeline's slices.
fn cut(path: &std::path::Path, parts: [(f64, f64, f64); 3]) -> (glide::project::model::Project, glide::project::recording::Recording) {
    let pkg = glide::project::Package::new(path);
    let (mut project, recording) = pkg.load().unwrap();
    let tl = &mut project.timeline;
    tl.zooms.clear();
    tl.slices = parts.map(|(start, end, speed)| glide::project::model::Slice { id: tl.new_id(), start, end, speed, ..Default::default() }).into();
    (project, recording)
}

/// Seconds into the export where each of the three 1 s, 0.5 s and 0.5 s
/// slices ends.
fn part_ends(speeds: [f64; 3]) -> [f64; 3] {
    let (a, b) = (1.0 / speeds[0], 0.5 / speeds[1]);
    [a, a + b, a + b + 0.5 / speeds[2]]
}

#[test]
fn export_keeps_a_tones_pitch_at_any_speed() {
    let (dir, path) = package("pitch-speed", Some(440.0));
    let (project, recording) = cut(&path, [(0.0, 1000.0, 1.0), (1000.0, 1500.0, 1.5), (1500.0, 2000.0, 2.0)]);
    let output = dir.join("out.mp4");
    let settings = ExportSettings { height: 240, fps: 10, quality: Quality::Web, ..Default::default() };
    let job = Job { project, recording, source: Source::Package(path.clone()), settings, output: output.clone() };
    export::run(&job, &mut |_| {}, &AtomicBool::new(false)).unwrap();
    let audio = glide::media::read_audio(&output, 0).expect("the export has an audio track");
    let rate = glide::capture::mixer::RATE as f64;
    let [a, b, c] = part_ends([1.0, 1.5, 2.0]);
    assert!((audio.len() as f64 / rate - c).abs() < 0.1, "{} s of audio for a {c} s edit", audio.len() as f64 / rate);
    for (name, from, to) in [("1x", 0.1, a - 0.05), ("1.5x", a + 0.05, b - 0.05), ("2x", b + 0.05, c - 0.05)] {
        let part = &audio[(from * rate) as usize..(to * rate) as usize];
        let hz = glide::audiocheck::steady_tone_hz(part);
        let off = 12.0 * (hz / 440.0).log2();
        assert!(off.abs() < 1.0, "the {name} slice plays the tone at {hz:.1} Hz ({off:+.1} semitones)");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// Writes `.artifacts/pitch/`: one export with a sentence at 1x, 1.5x and
/// 2x, the same three as WAV, and 2x resampled as it used to sound.
#[test]
#[ignore = "writes listening samples; needs macOS's `say`"]
fn writes_listening_samples() {
    use std::process::Command;
    let out = std::path::Path::new(".artifacts/pitch");
    std::fs::create_dir_all(out).unwrap();
    let sentence = "Hello, this is a short test of how a voice sounds when the clip plays faster.";
    let aiff = out.join("sentence.aiff");
    assert!(Command::new("say").args(["-o"]).arg(&aiff).arg(sentence).status().unwrap().success());
    let wav = out.join("sentence.wav");
    assert!(Command::new("afconvert").args(["-f", "WAVE", "-d", "LEI16@48000", "-c", "2"]).arg(&aiff).arg(&wav).status().unwrap().success());
    let speech = glide::media::read_audio(&wav, 0).unwrap();
    let _ = std::fs::remove_file(&aiff);
    let rate = glide::capture::mixer::RATE;
    let ms = speech.len() as f64 / rate as f64 * 1000.0;

    // The recording says the sentence three times; each slice plays one.
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("Listen.glide");
    glide::synth::write_package(&path, ms * 3.0 / 1000.0, 640, 400).unwrap();
    let pkg = glide::project::Package::new(&path);
    let (_, mut recording) = pkg.load().unwrap();
    glide::app::player::write_wav(&pkg.rec("system.wav"), &speech.iter().cycle().take(speech.len() * 3).copied().collect::<Vec<_>>()).unwrap();
    recording.meta.system_audio = Some(glide::project::recording::AudioTrack { file: "system.wav".into(), track: 0 });
    glide::project::write_json(&pkg.rec("meta.json"), &recording.meta).unwrap();
    let parts = [(0.0, 1.0, 1.0), (1.0, 2.0, 1.5), (2.0, 3.0, 2.0)].map(|(a, b, speed)| (a * ms, b * ms, speed));
    let (project, recording) = cut(&path, parts);
    let settings = ExportSettings { height: 240, fps: 10, quality: Quality::Web, ..Default::default() };
    let job = Job { project: project.clone(), recording: recording.clone(), source: Source::Package(path.clone()), settings, output: out.join("speeds.mp4") };
    export::run(&job, &mut |_| {}, &AtomicBool::new(false)).unwrap();

    let map = glide::engine::timemap::TimeMap::new(&project.timeline.slices, recording.meta.duration_ms);
    let mix = glide::export::audio::mix(&project, &recording, Some(&path), &map).unwrap();
    let [a, b, c] = [1.0, 1.0 + 1.0 / 1.5, 1.0 + 1.0 / 1.5 + 0.5].map(|end| (end * ms / 1000.0 * rate as f64) as usize);
    for (name, part) in [("1x", &mix[..a]), ("1.5x", &mix[a..b]), ("2x", &mix[b..c])] {
        glide::app::player::write_wav(&out.join(format!("{name}.wav")), part).unwrap();
    }
    // What resampling did to 2x: every other sample, an octave up.
    let resampled: Vec<[f32; 2]> = speech.iter().step_by(2).copied().collect();
    glide::app::player::write_wav(&out.join("2x-resampled.wav"), &resampled).unwrap();
}

#[test]
fn pitch_changes_mic_but_not_system_audio() {
    let (dir, path) = package("pitch", Some(880.0));
    let pkg = glide::project::Package::new(&path);
    let (mut project, mut recording) = pkg.load().unwrap();
    let frames = (recording.meta.duration_ms / 1000.0 * glide::capture::mixer::RATE) as usize;
    let mic: Vec<[f32; 2]> = (0..frames)
        .map(|i| {
            let sample = 0.1 * (std::f64::consts::TAU * 220.0 * i as f64 / glide::capture::mixer::RATE).sin() as f32;
            [sample, sample]
        })
        .collect();
    glide::app::player::write_wav(&pkg.rec("mic.wav"), &mic).unwrap();
    recording.meta.mic = Some(glide::project::recording::AudioTrack { file: "mic.wav".into(), track: 0 });
    project.style.audio.enhance_mic = false;
    let map = glide::engine::timemap::TimeMap::new(&project.timeline.slices, recording.meta.duration_ms);

    project.style.audio.voice_pitch = 0.0;
    let neutral = glide::export::audio::mix_unmastered(&project, &recording, Some(&path), &map).unwrap();
    project.style.audio.voice_pitch = 3.0;
    let shifted = glide::export::audio::mix_unmastered(&project, &recording, Some(&path), &map).unwrap();
    assert_eq!(neutral.len(), shifted.len());
    assert!(glide::audiocheck::analyze(&neutral, 220.0).tone_seconds > 1.5);
    let target = 220.0 * 2.0f64.powf(3.0 / 12.0);
    assert!(glide::audiocheck::analyze(&shifted, target).tone_seconds > 1.5, "target {target} Hz");

    project.style.audio.mute_mic = true;
    project.style.audio.voice_pitch = 0.0;
    let system_neutral = glide::export::audio::mix_unmastered(&project, &recording, Some(&path), &map).unwrap();
    project.style.audio.voice_pitch = 3.0;
    let system_shifted = glide::export::audio::mix_unmastered(&project, &recording, Some(&path), &map).unwrap();
    assert_eq!(system_neutral, system_shifted, "system audio must bypass voice pitch");
    let _ = std::fs::remove_dir_all(&dir);
}
