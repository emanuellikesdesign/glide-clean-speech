use glide::app::{
    editor::Editor,
    speech::{self, Action},
};
use glide::engine::cleanup::{
    cuts::{self, Cut},
    review,
};
use glide::project::{
    Package,
    model::{SpeechMark, Timeline, VoiceOver},
};
use glide::render::Gpu;
use std::process::Command;

fn add(tl: &mut Timeline, start: f64, end: f64, voice: bool) {
    let cut = Cut {
        start,
        end,
        words: "um".into(),
    };
    let voice_id = if voice {
        let vo = &mut tl.voiceovers[0];
        assert!(cuts::apply_voice(vo, &cut));
        Some(vo.id)
    } else {
        assert!(cuts::apply(tl, 3000., &cut));
        None
    };
    tl.speech.push(SpeechMark {
        voice_id,
        start,
        end,
        words: cut.words,
    });
}

#[test]
fn voice_restores_leading_middle_and_trailing_cuts_in_any_order() {
    let mut tl = Timeline::default();
    tl.voiceovers.push(VoiceOver {
        id: 7,
        duration: 3000.,
        start: 500.,
        ..Default::default()
    });
    let original = tl.clone();
    add(&mut tl, 0., 200., true);
    add(&mut tl, 500., 800., true);
    add(&mut tl, 2100., 3000., true);
    assert!(review::restore(&mut tl, 9000., 1));
    assert_eq!(tl.voiceovers[0].playback_ms(), 1900.);
    review::restore_all(&mut tl, 9000.).unwrap();
    assert_eq!(tl, original);
}

#[test]
fn restoring_preserves_later_edits_and_refuses_moved_joins() {
    let mut tl = Timeline::default();
    add(&mut tl, 500., 800., false);
    add(&mut tl, 1100., 1400., false);
    tl.slices[1].speed = 2.;
    tl.slices[0].end = 400.;
    let before = tl.clone();
    assert!(review::restore_all(&mut tl, 3000.).is_err());
    assert_eq!(tl, before);
    review::reconcile(&mut tl, 3000.);
    assert_eq!(tl.speech.len(), 1);
    review::restore_all(&mut tl, 3000.).unwrap();
    assert_eq!(tl.slices[0].end, 400.);
    assert_eq!(tl.slices[1].speed, 2.);
    assert_eq!(tl.slices[2].speed, 1.);
}

#[test]
fn review_undo_redo_save_and_cli_restore() {
    let dir = tempfile::tempdir().unwrap();
    let pkg = Package::new(dir.path().join("Review.glide"));
    glide::synth::write_package(&pkg.root, 3., 640, 400).unwrap();
    let mut ed = Editor::open(&pkg.root, Gpu::headless().unwrap()).unwrap();
    let original = ed.project.timeline.clone();
    ed.edit(|p| {
        add(&mut p.timeline, 500., 800., false);
        add(&mut p.timeline, 1100., 1400., false);
    });
    assert_eq!(ed.duration(), 2400.);
    ed.undo();
    assert_eq!(ed.project.timeline, original);
    ed.redo();
    speech::perform(&mut ed, Action::Listen(1));
    assert!(ed.is_playing());
    speech::perform(&mut ed, Action::Restore(0));
    assert!(!ed.is_playing());
    assert_eq!(ed.duration(), 2700.);
    ed.undo();
    assert_eq!(ed.project.timeline.speech.len(), 2);
    speech::perform(&mut ed, Action::RestoreAll);
    assert_eq!(ed.project.timeline.slices, original.slices);
    ed.undo();
    ed.save();
    drop(ed);
    let clean = |args: &[&str]| {
        let result = Command::new(env!("CARGO_BIN_EXE_glide"))
            .env_remove("MISTRAL_API_KEY")
            .arg("clean")
            .arg(&pkg.root)
            .args(args)
            .output()
            .unwrap();
        assert!(result.status.success(), "{:?}", result);
    };
    clean(&[]);
    assert_eq!(pkg.load_project().unwrap().timeline.speech.len(), 2);
    clean(&["--restore"]);
    let saved = pkg.load_project().unwrap().timeline;
    assert_eq!(saved.slices, original.slices);
    assert!(saved.speech.is_empty());
}
