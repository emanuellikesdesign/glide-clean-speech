use glide::app::player::write_wav;
use glide::engine::cleanup::cuts::{self, Cut};
use glide::engine::timemap::TimeMap;
use glide::export::{self, Job, Source, audio};
use glide::project::Package;
use glide::project::model::{ExportSettings, Quality, VoiceOver};
use glide::project::recording::{AudioTrack, Word};
use std::sync::atomic::AtomicBool;

fn cut(start: f64, end: f64) -> Cut {
    Cut {
        start,
        end,
        words: "um".into(),
    }
}

#[test]
fn remove_filler_and_shorten_a_between_sentence_pause() {
    let mut audio = vec![[0.; 2]; 96_000];
    audio[..24_000].fill([0.3; 2]);
    audio[38_400..57_600].fill([0.8; 2]);
    audio[72_000..].fill([-0.3; 2]);
    let word = |start, end, text: &str| Word {
        start,
        end,
        text: text.into(),
    };
    let words = [
        word(0., 500., "Done."),
        word(800., 1200., "Um"),
        word(1500., 2000., "Next."),
    ];
    let planned = cuts::plan(&audio, &words, 1..2).unwrap();
    assert_eq!((planned.start, planned.end), (562.5, 1437.5));
    assert!(cuts::plan(&audio, &words, 0..3).is_none());
}

#[test]
fn existing_speed_and_volumes_survive_splits() {
    use glide::project::model::{Slice, Timeline};
    let mut tl = Timeline::default();
    let id = tl.new_id();
    tl.slices.push(Slice {
        id,
        start: 100.,
        end: 2000.,
        speed: 2.,
        mic_volume: 0.7,
        system_volume: 0.4,
        ..Default::default()
    });
    assert!(cuts::apply(&mut tl, 3000., &cut(500., 1000.)));
    let map = TimeMap::new(&tl.slices, 3000.);
    assert_eq!(map.duration(), 700.);
    assert_eq!(map.to_source(200.), 1000.);
    assert!(
        tl.slices
            .iter()
            .all(|s| s.speed == 2. && s.mic_volume == 0.7 && s.system_volume == 0.4)
    );
    assert_ne!(tl.slices[0].id, tl.slices[1].id);
}

#[test]
fn two_live_cuts_match_preview_export_and_keep_voice_over_independent() {
    let dir = tempfile::tempdir().unwrap();
    let pkg = Package::new(dir.path().join("Demo.glide"));
    glide::synth::write_package(&pkg.root, 3., 640, 400).unwrap();
    let (mut project, mut rec) = pkg.load().unwrap();
    project.style.audio.volume = 1.;
    project.style.audio.enhance_mic = false;
    project.style.audio.click_sounds = false;
    project.style.audio.mute_mic = false;
    // Deliberately join opposite DC levels. The two loud filler spans must
    // disappear completely even within the crossfades.
    let mut samples = vec![[0.3; 2]; 144_000];
    samples[24_000..48_000].fill([0.8; 2]);
    samples[48_000..72_000].fill([-0.3; 2]);
    samples[72_000..96_000].fill([0.8; 2]);
    write_wav(&pkg.rec("speech.wav"), &samples).unwrap();
    rec.meta.mic = Some(AudioTrack {
        file: "speech.wav".into(),
        track: 0,
    });
    let mut live = project.clone();
    for c in [cut(500., 1000.), cut(1500., 2000.)] {
        assert!(cuts::apply(&mut live.timeline, 3000., &c));
    }
    let saved = live.clone();
    assert!(!cuts::apply(&mut live.timeline, 3000., &cut(490., 1010.)));
    assert!(!cuts::apply(&mut live.timeline, 3000., &cut(1010., 1200.)));
    assert_eq!(saved, live);
    pkg.save_project(&live).unwrap();
    let live = pkg.load_project().unwrap();
    let map = TimeMap::new(&live.timeline.slices, 3000.);
    assert_eq!(map.duration(), 2000.);
    assert_eq!(map.to_source(500.), 1000.);
    assert_eq!(map.to_source(1000.), 2000.);
    let preview = audio::mix_unmastered(&live, &rec, Some(&pkg.root), &map).unwrap();
    let soundtrack = audio::mix(&live, &rec, Some(&pkg.root), &map).unwrap();
    assert_eq!(preview, soundtrack);
    assert_eq!(preview.len(), 96_000);
    assert!(preview.iter().all(|s| s[0].abs() <= 0.301));
    for join in [24_000, 48_000] {
        let peak = preview[join - 600..join + 600]
            .windows(2)
            .map(|s| (s[1][0] - s[0][0]).abs())
            .fold(0f32, f32::max);
        assert!(peak < 0.002, "join step {peak}");
        assert!((preview[join - 600][0] - preview[join + 600][0]).abs() > 0.59);
    }
    let output = dir.path().join("live.mp4");
    let settings = ExportSettings {
        height: 240,
        fps: 10,
        quality: Quality::Web,
        ..Default::default()
    };
    let job = Job {
        project: live,
        recording: rec.clone(),
        source: Source::Package(pkg.root.clone()),
        settings,
        output: output.clone(),
    };
    export::run(&job, &mut |_| {}, &AtomicBool::new(false)).unwrap();
    let mp4 = glide::media::read_audio(&output, 0).unwrap();
    assert!(
        mp4.len().abs_diff(96_000) < 2400,
        "AAC duration: {} samples",
        mp4.len()
    );

    rec.meta.mic = None;
    let original = project.timeline.slices.clone();
    let mut vo = VoiceOver {
        file: "speech.wav".into(),
        start: 250.,
        duration: 3000.,
        ..Default::default()
    };
    for c in [cut(500., 1000.), cut(1500., 2000.)] {
        assert!(cuts::apply_voice(&mut vo, &c));
    }
    assert_eq!(vo.playback_ms(), 2000.);
    project.timeline.voiceovers.push(vo);
    assert_eq!(project.timeline.slices, original);
    let map = TimeMap::new(&project.timeline.slices, 3000.);
    let track = audio::mix(&project, &rec, Some(&pkg.root), &map).unwrap();
    assert_eq!(track.len(), 144_000);
    assert_eq!(&track[12_000..108_000], preview.as_slice());
    assert!(
        track[..12_000]
            .iter()
            .chain(&track[108_000..])
            .all(|s| *s == [0.; 2])
    );
}
