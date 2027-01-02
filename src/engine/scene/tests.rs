use crate::project::recording::Word;
use super::*;
use crate::project::model::{Phrase, SpeechMark, SpeechTrack, Zoom};
use crate::project::recording::{MouseEvent, MouseKind, RecordingMeta, VideoTrack};

fn captions_on() -> Project {
    let mut project = Project::default();
    project.style.captions.show = true;
    project
}

fn recording() -> Recording {
    let mut mouse = vec![];
    for i in 0..200 {
        let t = i as f64 * 50.0;
        mouse.push(MouseEvent { t, x: 100.0 + i as f64 * 5.0, y: 300.0, kind: MouseKind::Move, button: 0, cursor: 0 });
    }
    mouse.push(MouseEvent { t: 3000.0, x: 1500.0, y: 800.0, kind: MouseKind::Down, button: 0, cursor: 0 });
    mouse.push(MouseEvent { t: 3080.0, x: 1500.0, y: 800.0, kind: MouseKind::Up, button: 0, cursor: 0 });
    Recording {
        meta: RecordingMeta {
            duration_ms: 10_000.0,
            screen: VideoTrack { file: "screen.mov".into(), width: 1920, height: 1080, fps: 60.0, offset_ms: 0.0 },
            scale: 2.0,
            ..Default::default()
        },
        mouse,
        ..Default::default()
    }
}

fn caption_word(start: f64, end: f64, text: &str) -> Word {
    Word { start, end, text: text.into() }
}

#[test]
fn edited_voxtral_captions_keep_timing_and_original_speech() {
    let rec = recording();
    let mut project = captions_on();
    project.timeline.speech_tracks.push(std::sync::Arc::new(SpeechTrack {
        voice_id: None, file: "mic.wav".into(), phrases: vec![],
        words: vec![caption_word(100., 600., "Original"), caption_word(600., 1200., "line")],
    }));
    let scene = Scene::new(project.clone(), &rec, 60.);
    let first = &scene.playback_captions().unwrap()[0];
    first.replace(&mut project.timeline, "Corrected caption text");
    let json = serde_json::to_string(&project).unwrap();
    let mut edited = Scene::new(serde_json::from_str(&json).unwrap(), &rec, 60.);
    let line = &edited.playback_captions().unwrap()[0].line;
    assert_eq!((line.start, line.end), (100., 1200.));
    assert_eq!(edited.project.timeline.speech_tracks[0].words[0].text, "Original");
    assert!(edited.frame(300., 1080.).texts.iter().any(|t| t.text == "Corrected caption text"));
}

#[test]
fn voxtral_tracks_drive_captions_and_override_legacy_transcripts() {
    let mut rec = recording();
    rec.transcript = vec![caption_word(0.0, 5_000.0, "Legacy")];
    let mut project = captions_on();
    project.timeline.speech_tracks.push(std::sync::Arc::new(SpeechTrack {
        voice_id: None,
        file: "voice.wav".into(),
        words: vec![caption_word(0.0, 1_500.0, "Voxtral"), caption_word(1_500.0, 3_000.0, "captions")],
        phrases: vec![],
    }));
    let mut scene = Scene::new(project, &rec, 60.0);
    let texts = scene.frame(1_000.0, 1080.0).texts;
    assert!(texts.iter().any(|layer| layer.text.contains("Voxtral captions")), "{texts:?}");
    assert!(!texts.iter().any(|layer| layer.text.contains("Legacy")));
}

/// New recordings keep captions off until the viewer turns them on.
#[test]
fn captions_wait_for_the_switch() {
    let mut rec = recording();
    rec.transcript = vec![caption_word(0.0, 5_000.0, "Legacy captions")];
    assert!(!Project::default().style.captions.show);
    let mut scene = Scene::new(Project::default(), &rec, 60.0);
    assert!(scene.frame(1_000.0, 1080.0).texts.is_empty());
}

#[test]
fn legacy_transcript_remains_the_caption_fallback() {
    let mut rec = recording();
    rec.transcript = vec![caption_word(0.0, 5_000.0, "Legacy captions")];
    let mut scene = Scene::new(captions_on(), &rec, 60.0);
    let texts = scene.frame(1_000.0, 1080.0).texts;
    assert!(texts.iter().any(|layer| layer.text.contains("Legacy captions")), "{texts:?}");
}

#[test]
fn removed_filler_words_stay_out_of_voxtral_captions() {
    let rec = recording();
    let mark = SpeechMark { voice_id: None, start: 1_000.0, end: 2_000.0, words: "um".into() };
    let mut project = captions_on();
    project.timeline.speech.push(mark.clone());
    project.timeline.speech_tracks.push(std::sync::Arc::new(SpeechTrack {
        voice_id: None,
        file: "voice.wav".into(),
        words: vec![
            caption_word(0.0, 1_000.0, "Keep"),
            caption_word(1_000.0, 2_000.0, "um"),
            caption_word(2_000.0, 3_000.0, "Later"),
        ],
        phrases: vec![Phrase { range: 1..2, mark }],
    }));
    let mut scene = Scene::new(project, &rec, 60.0);
    for at in [500.0, 1_500.0, 2_500.0] {
        let texts = scene.frame(at, 1080.0).texts;
        assert!(!texts.iter().any(|layer| layer.text.split_whitespace().any(|word| word == "um")), "{at}: {texts:?}");
    }
    assert!(scene.frame(2_500.0, 1080.0).texts.iter().any(|layer| layer.text.contains("Later")));
}

#[test]
fn camera_shadow_is_independent_and_survives_disabling() {
    let mut rec = recording();
    rec.meta.camera = Some(rec.meta.screen.clone());
    let mut p = Project::default();
    p.style.shadow.intensity = 0.0;
    let settings = Shadow { angle: 225.0, distance: 70.0, intensity: 0.45, blur: 60.0 };
    p.style.camera.shadow_settings = settings;
    p.style.camera.shadow = false;
    let mut saved: Project = serde_json::from_slice(&serde_json::to_vec(&p).unwrap()).unwrap();
    let frame = Scene::new(saved.clone(), &rec, 60.0).frame(500.0, 1080.0);
    assert_eq!(frame.camera.unwrap().shadow, None);
    saved.style.camera.shadow = true;
    let frame = Scene::new(saved, &rec, 60.0).frame(500.0, 1080.0);
    assert_eq!(frame.camera.unwrap().shadow, Some(settings));
    assert_eq!(frame.window.shadow.intensity, 0.0);
}

#[test]
fn rounded_camera_uv_tracks_custom_bubble_aspect() {
    let mut rec = recording();
    rec.meta.camera = Some(rec.meta.screen.clone());
    let mut project = Project::default();
    project.style.camera.width = 1.5;
    project.style.camera.height = 0.75;
    let frame = Scene::new(project, &rec, 60.0).frame(500.0, 1080.0);
    let camera = frame.camera.unwrap();
    let expected = centre_crop(rec.meta.screen.width as f64 / rec.meta.screen.height as f64, camera.rect.size().aspect());
    assert_eq!(camera.uv, expected);
}

#[test]
fn frame_is_deterministic_and_zooms() {
    let rec = recording();
    let mut p = Project::default();
    p.timeline.zooms.push(Zoom { start: 2500.0, end: 6000.0, scale: 2.0, ..Default::default() });
    let mut a = Scene::new(p.clone(), &rec, 60.0);
    let before = a.frame(1000.0, 1080.0);
    let during = a.frame(5000.0, 1080.0);
    assert!(during.window.rect.w > before.window.rect.w * 1.9, "zoomed in");
    // A fresh scene seeking directly gives the same frame.
    let mut b = Scene::new(p, &rec, 60.0);
    assert_eq!(b.frame(5000.0, 1080.0).window, during.window);
}

#[test]
fn zoom_transition_has_blur() {
    let rec = recording();
    let mut p = Project::default();
    p.timeline.zooms.push(Zoom { start: 2500.0, end: 6000.0, scale: 2.0, ..Default::default() });
    let mut s = Scene::new(p, &rec, 60.0);
    let f = s.frame(2600.0, 1080.0);
    assert!(f.window.blur.zoom > 0.0 || f.window.blur.velocity.length() > 0.0);
}

#[test]
fn zoom_focus_tracks_loop_and_inset_preview_clicks() {
    let mut project = Project::default();
    project.style.inset.padding = 40.;
    project.style.cursor.loop_ms = Some(1000.);
    let mut scene = Scene::new(project, &recording(), 60.);
    let zoom = crate::project::model::Zoom { mode: crate::project::model::ZoomMode::FollowMouse, ..Default::default() };
    assert_eq!(scene.zoom_target(&zoom, 9500.), scene.zoom_target(&zoom, 0.));
    let target = v2(0.13, 0.82);
    let window = scene.frame(0., scene.sizes.output.y).window.rect;
    let at = scene.screen_to_output(scene.sizes.crop.at(target), window).div(scene.sizes.output);
    let got = scene.zoom_target_at_preview(0., at);
    assert!((got.x - target.x).abs() < 1e-8 && (got.y - target.y).abs() < 1e-8);
}

#[test]
fn cursor_image_tracks_the_playhead_in_both_directions() {
    let mut rec = recording();
    for event in &mut rec.mouse {
        if event.t >= 500.0 {
            event.cursor = 7;
        }
    }
    let mut scene = Scene::new(Project::default(), &rec, 60.0);
    for (ms, expected) in [(0.0, 0), (1000.0, 7), (100.0, 0)] {
        assert_eq!(scene.cursor_image_at(ms), expected);
        assert_eq!(scene.frame(ms, 1080.0).cursor.unwrap().image, expected);
    }
}

#[test]
fn cursor_inside_window() {
    let rec = recording();
    let mut s = Scene::new(Project::default(), &rec, 60.0);
    let f = s.frame(1000.0, 1080.0);
    let c = f.cursor.unwrap();
    assert!(f.window.rect.contains(c.pos), "{:?} in {:?}", c.pos, f.window.rect);
}
