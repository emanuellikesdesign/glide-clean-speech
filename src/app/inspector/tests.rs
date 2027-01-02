use super::*;
use egui::{Context, Event, PointerButton, Pos2, RawInput, Rect};

#[test]
fn inspector_deletes_are_undoable_and_protect_the_last_clip() {
    let dir = std::env::temp_dir().join(format!("glide-selection-{}", std::process::id()));
    let path = dir.join("Selection.glide");
    crate::synth::write_package(&path, 2.0, 640, 400).unwrap();
    let mut ed = Editor::open(&path, crate::render::Gpu::headless().unwrap()).unwrap();
    let ctx = Context::default();
    theme::apply(&ctx);
    let render = |ed: &mut Editor, events| {
        crate::app::test_frame(&ctx, RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(280.0, 900.0))),
            events,
            ..Default::default()
        }, |panel| ui(panel, ed))
    };
    let click = |ed: &mut Editor, name: &str| {
        let out = render(ed, vec![]);
        let pos = out.shapes.iter().find_map(|s| match &s.shape {
            egui::Shape::Text(t) if t.galley.text() == name => Some(t.pos + t.galley.size() / 2.0),
            _ => None,
        }).or_else(|| out.shapes.iter().find_map(|s| match &s.shape {
            egui::Shape::Text(t) if t.galley.text().contains(" – ") => Some(egui::pos2(panel::WIDTH - 11., t.pos.y + t.galley.size().y / 2.)),
            _ => None,
        })).expect("delete action");
        let event = |pressed| Event::PointerButton {
            pos, pressed, button: PointerButton::Primary, modifiers: egui::Modifiers::NONE,
        };
        render(ed, vec![Event::PointerMoved(pos), event(true)]);
        render(ed, vec![event(false)]);
    };
    ed.selection = Selection::Slice(ed.project.timeline.slices[0].id);
    click(&mut ed, "Delete clip");
    assert_eq!(ed.project.timeline.slices.len(), 1);
    assert!(matches!(ed.selection, Selection::Slice(_)));
    ed.seek(1000.0);
    ed.split();
    ed.selection = Selection::Slice(ed.project.timeline.slices[0].id);
    for name in ["Delete clip", "Delete zoom", "Delete mask", "Delete camera layout"] {
        match name {
            "Delete zoom" => ed.add_zoom(),
            "Delete mask" => ed.add_mask(),
            "Delete camera layout" => ed.add_camera_layout(),
            _ => {}
        }
        let before = ed.project.timeline.clone();
        click(&mut ed, name);
        assert_eq!(ed.selection, Selection::None, "{name}");
        assert_ne!(ed.project.timeline, before, "{name}");
        ed.undo();
        assert_eq!(ed.project.timeline, before, "{name}");
    }
    drop(ed);
    std::fs::remove_dir_all(dir).unwrap();
}

fn render_crop(ctx: &Context, crop: &mut crate::engine::geom::Rect, events: Vec<Event>) -> egui::FullOutput {
    crate::app::test_frame(ctx, RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(280.0, 210.0))),
        events,
        ..Default::default()
    }, |ui| {
        crop_box_model(ui, v2(960.0, 600.0), crop);
    })
}

#[test]
fn crop_box_model_shows_dimensions_and_edits_edges() {
    let ctx = Context::default();
    theme::apply(&ctx);
    for (mut crop, dimensions) in [
        (crate::engine::geom::Rect::new(0.08, 0.12, 0.76, 0.68), "730 × 408"),
        (crate::engine::geom::Rect::new(0.45, 0.45, 0.1, 0.1), "96 × 60"),
        (crate::engine::geom::Rect::new(0.45, 0., 0.05, 1.), "48 × 600"),
    ] {
        let output = render_crop(&ctx, &mut crop, vec![]);
        for label in [dimensions] {
            assert!(output.shapes.iter().any(|shape| matches!(
                &shape.shape,
                egui::Shape::Text(text) if text.galley.text() == label
            )), "missing {label}");
        }
    }

    let mut crop = crate::engine::geom::Rect::UNIT;
    for _ in 0..120 { render_crop(&ctx, &mut crop, vec![]); }
    let output = render_crop(&ctx, &mut crop, vec![]);
    let pos = output.shapes.iter().filter_map(|shape| match &shape.shape {
        egui::Shape::Text(text) if text.galley.text() == "0%" => Some(text.pos + text.galley.size() / 2.0),
        _ => None,
    }).min_by(|a, b| a.y.total_cmp(&b.y)).expect("top crop value");
    let button = |pressed| Event::PointerButton {
        pos,
        pressed,
        button: PointerButton::Primary,
        modifiers: egui::Modifiers::NONE,
    };
    render_crop(&ctx, &mut crop, vec![Event::PointerMoved(pos), button(true)]);
    let dragged = pos + vec2(24.0, 0.0);
    render_crop(&ctx, &mut crop, vec![Event::PointerMoved(dragged)]);
    render_crop(&ctx, &mut crop, vec![Event::PointerButton {
        pos: dragged,
        pressed: false,
        button: PointerButton::Primary,
        modifiers: egui::Modifiers::NONE,
    }]);
    assert!(crop.y > 0.0, "top editor did not change the crop: {crop:?}");
    assert!(crop.h < 1.0);
    assert_eq!(crop.x, 0.0);
    assert_eq!(crop.w, 1.0);
}

#[test]
fn crop_box_nests_corner_radii_on_a_single_cropped_edge() {
    let ctx = Context::default();
    theme::apply(&ctx);
    let mut crop = crate::engine::geom::Rect::new(0.22, 0.0, 0.78, 1.0);
    let output = render_crop(&ctx, &mut crop, vec![]);
    assert!(output.shapes.iter().any(|shape| matches!(
        &shape.shape,
        egui::Shape::Rect(rect)
            if rect.corner_radius == CornerRadius::same(4)
                && (rect.rect.size() - vec2(272.0, super::super::shadow::PAD_HEIGHT - 8.)).length() < 0.1
    )), "missing rounded crop surface");
    assert!(output.shapes.iter().any(|shape| matches!(
        &shape.shape,
        egui::Shape::Rect(rect)
            if rect.corner_radius.nw == 6 && rect.corner_radius.ne == 4
                && rect.corner_radius.sw == 6 && rect.corner_radius.se == 4
    )), "inner corners do not follow the cropped and uncropped edges");
}

#[test]
fn crop_box_model_preserves_the_inspector_spacing_rhythm() {
    let ctx = Context::default();
    theme::apply(&ctx);
    let mut crop = crate::engine::geom::Rect::UNIT;
    let mut end = 0.0;
    let output = crate::app::test_frame(&ctx, RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(280.0, 240.0))),
        ..Default::default()
    }, |ui| {
        ui.spacing_mut().item_spacing.y = theme::ROW_GAP;
        crop_box_header(ui, v2(960.0, 600.0));
        crop_box_model(ui, v2(960.0, 600.0), &mut crop);
        end = ui.cursor().top();
    });
    assert!((end - 46. - super::super::shadow::PAD_HEIGHT).abs() < 0.1, "component ended at {end}");
    assert!(output.shapes.iter().any(|shape| matches!(
        &shape.shape,
        egui::Shape::Text(text) if text.galley.text() == "Source · 960 × 600"
    )));
}

#[test]
fn inspector_content_keeps_the_panel_gutter_and_fades_instead_of_a_scrollbar() {
    let dir = std::env::temp_dir().join(format!("glide-scroll-gutter-{}", std::process::id()));
    let path = dir.join("Scroll.glide");
    crate::synth::write_package(&path, 2.0, 640, 400).unwrap();
    let mut ed = Editor::open(&path, crate::render::Gpu::headless().unwrap()).unwrap();
    ed.tab = Tab::Background;
    let ctx = Context::default();
    theme::apply(&ctx);
    // Match the app: a framed inspector fills the window, so the fold sits at its bottom edge.
    let render = |ed: &mut Editor, frame: u64| crate::app::test_frame(&ctx, RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(280.0, 420.0))),
        time: Some(frame as f64 * 0.1),
        ..Default::default()
    }, |root| {
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(pal(root).inspector).inner_margin(egui::Margin::same(0)))
            .show(root, |panel| ui(panel, ed));
    });
    let mut output = None;
    for frame in 0..8 {
        output = Some(render(&mut ed, frame));
    }
    let output = output.unwrap();
    // The panel keeps a quiet right gutter so content never sits under its edge.
    const CONTENT_RIGHT: f32 = 280.0 - 11.0;
    for shape in &output.shapes {
        if let egui::Shape::Text(text) = &shape.shape {
            let right = text.pos.x + text.galley.rect.max.x;
            assert!(right <= CONTENT_RIGHT + 1.0, "text enters the panel gutter: {} at {right}", text.galley.text());
        }
    }
    // Long panels fade at the fold instead of painting a scrollbar block.
    assert!(!output.shapes.iter().any(|shape| matches!(
        &shape.shape,
        egui::Shape::Rect(rect) if rect.fill.a() > 0 && rect.rect.width() <= 12.0
            && rect.rect.height() > 24.0 && rect.rect.min.x >= CONTENT_RIGHT
    )), "the inspector paints a scrollbar block");
    assert!(fades_at_an_edge(&output), "the inspector paints no scrim at its folded edge");
    drop(ed);
    std::fs::remove_dir_all(dir).unwrap();
}

/// A shared scroll scrim: an eased falloff from the panel colour to transparent.
fn fades_at_an_edge(output: &egui::FullOutput) -> bool {
    output.shapes.iter().any(|shape| matches!(
        &shape.shape,
        egui::Shape::Mesh(mesh) if mesh.vertices.len() > 4
            && mesh.vertices.iter().any(|v| v.color.a() == 255)
            && mesh.vertices.iter().any(|v| v.color.a() == 0)
            && (mesh.calc_bounds().height() - theme::SCRIM_SIZE).abs() < 0.5
    ))
}

fn render_background(ctx: &Context, ed: &mut Editor, events: Vec<Event>) -> egui::FullOutput {
    let mut draft = ed.project.clone();
    let output = crate::app::test_frame(ctx,
        RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(280.0, 800.0))),
            events,
            ..Default::default()
        },
        |ui| {
            ui.spacing_mut().item_spacing.y = theme::ROW_GAP;
            background(ui, ed, &mut draft);
        },
    );
    ed.commit(draft);
    output
}

#[test]
fn icon_rail_selects_every_panel() {
    let ctx = Context::default();
    theme::apply(&ctx);
    assert_eq!(Tab::ALL.map(|(_, label)| label), [
        "Canvas", "Camera", "Audio", "Teleprompter", "Transcript",
        "Filler words", "Cursor", "Motion", "Keystrokes",
    ]);
    let width = super::super::rail::WIDTH;
    let render = |tab: &mut Tab, events| {
        crate::app::test_frame(&ctx, RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(width, 600.0))),
            events,
            ..Default::default()
        }, |ui| {
            if let Some(next) = super::super::rail::editor(ui, Some(*tab)) {
                *tab = next;
            }
            assert!(ui.min_rect().width() <= width + 0.5);
        })
    };
    let mut tab = Tab::Animation;
    for (i, (expected, label)) in Tab::ALL.iter().enumerate() {
        render(&mut tab, vec![]);
        let pos = Pos2::new(width / 2., 30. + i as f32 * 38.);
        let click = |pressed| Event::PointerButton {
            pos, button: PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE,
        };
        render(&mut tab, vec![Event::PointerMoved(pos), click(true)]);
        render(&mut tab, vec![click(false)]);
        assert_eq!(tab, *expected, "{label}");
    }
}

#[test]
fn audio_switches_reveal_actions_and_preserve_disabled_sources() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("Audio.glide");
    crate::synth::write_package(&path, 2., 640, 400).unwrap();
    let mut ed = Editor::open(&path, crate::render::Gpu::headless().unwrap()).unwrap();
    let ctx = Context::default();
    theme::apply(&ctx);
    crate::app::disable_animations(&ctx);
    let mut d = ed.project.clone();
    assert!(!d.style.captions.show);
    let mut render = |d: &mut Project, events| crate::app::test_frame(&ctx, RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(280., 1600.))),
        events, ..Default::default()
    }, |ui| audio(ui, &mut ed, d));
    let find = |out: &egui::FullOutput, name: &str| out.shapes.iter().find_map(|s| match &s.shape {
        egui::Shape::Text(t) if t.galley.text() == name => Some(t.pos + t.galley.size() / 2.),
        _ => None,
    });
    for (title, action) in [("Voice-over","Record from playhead"), ("Background music","Choose music…")] {
        let closed = render(&mut d, vec![]);
        assert!(find(&closed, action).is_none());
        let pos = find(&closed, title).unwrap();
        let click = |pressed| Event::PointerButton { pos, pressed, button: PointerButton::Primary, modifiers: egui::Modifiers::NONE };
        render(&mut d, vec![Event::PointerMoved(pos), click(true)]);
        render(&mut d, vec![click(false)]);
        assert!(find(&render(&mut d, vec![]), action).is_some());
    }
    d.style.audio.music = Some("song.wav".into());
    let pos = find(&render(&mut d, vec![]), "Background music").unwrap();
    for pressed in [true, false] {
        render(&mut d, vec![Event::PointerMoved(pos), Event::PointerButton {
            pos, pressed, button: PointerButton::Primary, modifiers: egui::Modifiers::NONE,
        }]);
    }
    assert!(d.style.audio.mute_music);
    assert_eq!(d.style.audio.music.as_deref(), Some("song.wav"));
}

#[test]
fn voice_over_takes_unfold_when_added_and_fold_away_when_deleted() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("Takes.glide");
    crate::synth::write_package(&path, 2.0, 640, 400).unwrap();
    let mut ed = Editor::open(&path, crate::render::Gpu::headless().unwrap()).unwrap();
    ed.tab = Tab::Audio;
    ed.rec.meta.mic = Some(crate::project::recording::AudioTrack { file: "mic.wav".into(), track: 0 });
    let ids: Vec<u64> = (0..3).map(|_| ed.project.timeline.new_id()).collect();
    let take = |id| VoiceOver { id, file: "take.wav".into(), duration: 1000., ..Default::default() };
    let timings = std::cell::RefCell::new(Vec::new());
    ed.project.timeline.voiceovers = vec![take(ids[0]), take(ids[1])];
    let ctx = Context::default();
    theme::apply(&ctx);
    ctx.all_styles_mut(|style| style.animation_time = 0.16);
    // Each take paints one timing row. The record action sits below them all.
    let render = |ed: &mut Editor, time: f64| {
        let mut draft = ed.project.clone();
        let output = crate::app::test_frame(&ctx, RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(280.0, 1000.0))),
            time: Some(time),
            ..Default::default()
        }, |panel| audio(panel, ed, &mut draft));
        ed.commit(draft);
        *timings.borrow_mut() = output.shapes.iter().filter_map(|s| match &s.shape {
            egui::Shape::Text(t) if t.galley.text().contains(" – ") => Some(t.galley.text().to_owned()),
            _ => None,
        }).collect();
        let text = |label: &str| output.shapes.iter().filter_map(|s| match &s.shape {
            egui::Shape::Text(t) if t.galley.text().contains(label) => Some(t.pos.y),
            _ => None,
        }).collect::<Vec<_>>();
        (text(" – ").len(), text("Record from playhead")[0])
    };
    // The caption under the takes depends on the system's microphone, which
    // can take a frame to report. Measure only after the panel has settled.
    for _ in 0..3 { render(&mut ed, 0.); }
    let (rows, two) = render(&mut ed, 0.);
    assert_eq!(rows, 2, "two takes paint two timing rows");
    assert_eq!(render(&mut ed, 0.), (2, two), "a settled panel does not move between frames");
    ed.project.timeline.voiceovers.pop();
    let (rows, start) = render(&mut ed, 0.01);
    assert_eq!(rows, 2);
    assert!((start - two).abs() < 0.1, "the fold starts from the settled position: {start} {two}");
    let (rows, closing) = render(&mut ed, 0.09);
    let one = render(&mut ed, 0.3).1;
    assert_eq!(rows, 2, "a deleted take folds away before it disappears");
    assert!(one < closing && closing < two, "rows below a deleted take move up as it folds: {one} {closing} {two}");
    ed.project.timeline.voiceovers.push(take(ids[2]));
    render(&mut ed, 0.31);
    let (_, opening) = render(&mut ed, 0.38);
    assert!(one < opening && opening < two);
    assert_eq!(render(&mut ed, 0.6), (2, two));
    assert_eq!(ed.project.timeline.voiceovers.len(), 2);
    ed.project.timeline.voiceovers.insert(1, VoiceOver { start: 500., ..take(ids[1]) });
    render(&mut ed, 0.61);
    render(&mut ed, 0.85);
    let order = timings.borrow().clone();
    assert_eq!(order.len(), 3);
    assert_ne!(order[1], order[2]);
    ed.project.timeline.voiceovers.remove(1);
    render(&mut ed, 0.87);
    assert_eq!(*timings.borrow(), order, "the closing row must stay between the other takes");
}

#[test]
fn smoothing_folds_away_and_reopens_with_the_selected_preset() {
    let ctx = Context::default();
    theme::apply(&ctx);
    ctx.all_styles_mut(|style| style.animation_time = 0.16);
    let mut cursor = CursorStyle::default();
    let render = |time: f64, cursor: &mut CursorStyle| {
        let mut height = 0.;
        let output = crate::app::test_frame(&ctx, RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(280., 500.))),
            time: Some(time), ..Default::default()
        }, |ui| {
            panel::begin(ui);
            smoothing(ui, cursor);
            height = ui.cursor().top();
        });
        let has = |label| output.shapes.iter().any(|s| matches!(&s.shape,
            egui::Shape::Text(t) if t.galley.text() == label));
        (height, has("Tilt"), has("Rigidity"), has("Smoothing"))
    };
    cursor.smoothing = Some(SpringConfig::CURSOR_SMOOTH);
    let full = render(0., &mut cursor);
    cursor.smoothing = None;
    render(0.01, &mut cursor);
    let closing = render(0.08, &mut cursor);
    let off = render(0.21, &mut cursor);
    assert!(closing.0 > off.0 && closing.0 < full.0 && closing.1 && closing.2);
    assert!(!off.1 && !off.2 && off.3 && cursor.smoothing.is_none());
    cursor.smoothing = Some(SpringConfig::CURSOR_RAPID);
    render(0.22, &mut cursor);
    let opening = render(0.30, &mut cursor);
    assert!(opening.0 > off.0 && opening.0 < full.0);
    assert_eq!(render(0.45, &mut cursor), full);
    assert_eq!(cursor.smoothing, Some(SpringConfig::CURSOR_RAPID));
    cursor.smoothing = None;
    render(0.46, &mut cursor);
    for t in [0.5, 0.6, 0.7] {
        crate::app::test_frame(&ctx, RawInput { time: Some(t), ..Default::default() }, |_| {});
    }
    assert_eq!(render(0.71, &mut cursor), off, "returning to the tab resumed a stale fold");
}

#[test]
fn inspector_widget_ids_are_isolated_by_project_root() {
    let dir = tempfile::tempdir().unwrap();
    let a_path = dir.path().join("A.glide");
    let b_path = dir.path().join("B.glide");
    crate::synth::write_package(&a_path, 2.0, 640, 400).unwrap();
    crate::synth::write_package(&b_path, 2.0, 640, 400).unwrap();
    let mut a = Editor::open(&a_path, crate::render::Gpu::headless().unwrap()).unwrap();
    let mut b = Editor::open(&b_path, crate::render::Gpu::headless().unwrap()).unwrap();
    for ed in [&mut a, &mut b] {
        ed.tab = Tab::Audio;
        ed.rec.meta.mic = Some(crate::project::recording::AudioTrack { file: "mic.wav".into(), track: 0 });
    }
    let ctx = Context::default();
    theme::apply(&ctx);
    ctx.enable_accesskit();
    let render = |ed: &mut Editor| {
        let output = crate::app::test_frame(&ctx, RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(280.0, 800.0))),
            ..Default::default()
        }, |panel| super::ui(panel, ed));
        output.platform_output.accesskit_update.expect("AccessKit tree").nodes.into_iter()
            .find(|(_, node)| node.label() == Some("Master volume"))
            .map(|(id, _)| id)
            .expect("master volume slider")
    };
    assert_ne!(render(&mut a), render(&mut b));
}

#[test]
fn audio_controls_follow_effective_mute_state_without_clearing_settings() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("Audio.glide");
    crate::synth::write_package(&path, 2.0, 640, 400).unwrap();
    let mut ed = Editor::open(&path, crate::render::Gpu::headless().unwrap()).unwrap();
    ed.rec.meta.mic = Some(crate::project::recording::AudioTrack { file: "mic.wav".into(), track: 0 });
    ed.rec.meta.system_audio = Some(crate::project::recording::AudioTrack { file: "system.wav".into(), track: 0 });
    let ctx = Context::default();
    theme::apply(&ctx);
    let render = |ed: &mut Editor, project: &Project| {
        let mut draft = project.clone();
        let output = crate::app::test_frame(&ctx, RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(280.0, 1000.0))),
            ..Default::default()
        }, |panel| audio(panel, ed, &mut draft));
        (output, draft)
    };
    let has = |output: &egui::FullOutput, label: &str| output.shapes.iter().any(|shape| {
        matches!(&shape.shape, egui::Shape::Text(text) if text.galley.text() == label)
    });
    let mut project = ed.project.clone();
    project.style.audio.mute_mic = true;
    project.style.audio.mute_system = true;
    project.style.audio.enhance_mic = true;
    let (output, draft) = render(&mut ed, &project);
    assert!(!has(&output, "Enhance voice"));
    assert!(!has(&output, "Voice modulation"));
    assert!(draft.style.audio.enhance_mic);

    project.style.audio.mute_mic = false;
    let (output, _) = render(&mut ed, &project);
    assert!(has(&output, "Enhance voice"), "an unmuted microphone needs no narration");
    assert!(has(&output, "Voice modulation"));
    project.style.audio.mute_mic = true;

    project.timeline.voiceovers.push(VoiceOver { duration: 1000.0, ..Default::default() });
    project.style.audio.duck_under_voiceover = true;
    project.style.audio.duck_level = 0.15;
    project.style.audio.voice_pitch = 2.0;
    project.style.audio.voice_warmth = 0.4;
    let (output, draft) = render(&mut ed, &project);
    assert!(has(&output, "Enhance voice"));
    assert!(has(&output, "Voice modulation"));
    assert!(!has(&output, "Lower recorded audio"));
    assert!(draft.style.audio.duck_under_voiceover);
    assert_eq!(draft.style.audio.duck_level, 0.15);
    assert_eq!(draft.style.audio.voice_pitch, 2.0);
    assert_eq!(draft.style.audio.voice_warmth, 0.4);

    project.style.audio.mute_mic = false;
    project.style.audio.mute_system = false;
    let (output, _) = render(&mut ed, &project);
    assert!(has(&output, "Lower recorded audio"));
}

#[test]
fn voice_modulation_type_dropdown_selects_presets_and_keeps_custom_pitch() {
    /// A synthetic recording whose Audio inspector is rendered headlessly.
    struct Rig {
        ed: Editor,
        ctx: Context,
        /// A pitch to apply on the next frame, between presets.
        pitch: Option<f64>,
    }

    impl Rig {
        fn frame(&mut self, events: Vec<Event>) -> (egui::FullOutput, f64) {
            let mut draft = self.ed.project.clone();
            if let Some(pitch) = self.pitch.take() {
                draft.style.audio.voice_pitch = pitch;
            }
            let output = crate::app::test_frame(&self.ctx, RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(280.0, 1000.0))),
                // Allow the popup transition to settle between interactions.
                predicted_dt: 0.2,
                events,
                ..Default::default()
            }, |panel| audio(panel, &mut self.ed, &mut draft));
            // The inspector commits its draft after each frame; so does the rig.
            self.ed.commit(draft.clone());
            (output, draft.style.audio.voice_pitch)
        }

        fn click(&mut self, pos: Pos2) {
            let button = |pressed| Event::PointerButton {
                pos, pressed, button: PointerButton::Primary, modifiers: egui::Modifiers::NONE,
            };
            self.frame(vec![Event::PointerMoved(pos), button(true)]);
            self.frame(vec![button(false)]);
        }
    }

    let text = |output: &egui::FullOutput, label: &str| output.shapes.iter().find_map(|s| match &s.shape {
        egui::Shape::Text(t) if t.galley.text() == label => Some(t.pos + t.galley.size() / 2.0),
        _ => None,
    });
    // The closed dropdown shows one name: the current preset, or Custom between presets.
    let shown = |output: &egui::FullOutput| ["Masculine", "Natural", "Feminine", "Custom"]
        .into_iter().find(|name| text(output, name).is_some());

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("Modulation.glide");
    crate::synth::write_package(&path, 2.0, 640, 400).unwrap();
    let mut rig = Rig {
        ed: Editor::open(&path, crate::render::Gpu::headless().unwrap()).unwrap(),
        ctx: Context::default(),
        pitch: None,
    };
    rig.ed.rec.meta.mic = Some(crate::project::recording::AudioTrack { file: "mic.wav".into(), track: 0 });
    theme::apply(&rig.ctx);

    let (output, _) = rig.frame(vec![]);
    assert!(text(&output, "Type").is_some(), "Voice modulation has no Type row");
    assert_eq!(shown(&output), Some("Natural"), "the closed menu does not show the current preset");

    for (name, expected) in [("Masculine", -3.0), ("Feminine", 3.0), ("Natural", 0.0)] {
        let (output, _) = rig.frame(vec![]);
        let current = shown(&output).expect("current preset");
        rig.click(text(&output, current).unwrap());
        let (menu, _) = rig.frame(vec![]);
        let option = text(&menu, name).unwrap_or_else(|| panic!("{name} missing from the open menu"));
        rig.click(option);
        let (_, value) = rig.frame(vec![]);
        assert_eq!(value, expected, "{name} sets the pitch");
    }

    rig.pitch = Some(1.5);
    let (output, value) = rig.frame(vec![]);
    assert_eq!(value, 1.5, "a pitch between presets keeps its value");
    assert_eq!(shown(&output), Some("Custom"), "a pitch between presets reads as Custom");
    rig.click(text(&output, "Custom").unwrap());
    let (menu, _) = rig.frame(vec![]);
    for name in ["Masculine", "Natural", "Feminine"] {
        assert!(text(&menu, name).is_some(), "{name} missing while the pitch is custom");
    }
    let custom = menu.shapes.iter().rev().find_map(|s| match &s.shape {
        egui::Shape::Text(t) if t.galley.text() == "Custom" => Some(t.pos + t.galley.size() / 2.),
        _ => None,
    }).unwrap();
    rig.click(custom);
    assert_eq!(rig.frame(vec![]).1, 1.5, "reselecting Custom changed the pitch");
}

fn card_center(output: &egui::FullOutput, label: &str) -> egui::Pos2 {
    output.shapes.iter().find_map(|shape| match &shape.shape {
        egui::Shape::Text(text) if text.galley.text() == label => Some(text.pos + text.galley.rect.center().to_vec2()),
        _ => None,
    }).unwrap_or_else(|| panic!("missing {label} card"))
}

fn card_button(pos: egui::Pos2, pressed: bool) -> Event {
    Event::PointerButton {
        pos,
        pressed,
        button: PointerButton::Primary,
        modifiers: egui::Modifiers::NONE,
    }
}

#[test]
fn pointer_thumbnail_ignores_transparent_padding_and_faint_shadows() {
    let mut image = crate::render::Image { width: 64, height: 64, rgba: vec![0; 64 * 64 * 4] };
    image.rgba[3] = 5;
    for y in 12..28 {
        for x in 30..40 {
            image.rgba[(y * 64 + x) * 4 + 3] = 255;
        }
    }
    assert_eq!(pointer_thumbnail(&image).size, [10, 16]);
    image.rgba.fill(0);
    assert!(pointer_thumbnail(&image).pixels.iter().any(|p| p.a() > 0));
}

#[test]
fn cursor_style_cards_show_undistorted_images_and_select_each_skin() {
    let dir = std::env::temp_dir().join(format!("glide-cursor-cards-{}", std::process::id()));
    let path = dir.join("Cursor.glide");
    crate::synth::write_package(&path, 1.0, 640, 400).unwrap();
    let ed = Editor::open(&path, crate::render::Gpu::headless().unwrap()).unwrap();
    let ctx = Context::default();
    theme::apply(&ctx);
    let mut skin = CursorSkin::System;
    let render = |skin: &mut CursorSkin, events| crate::app::test_frame(&ctx, RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(280.0, 140.0))),
        events,
        ..Default::default()
    }, |ui| {
        ui.set_width(280.0);
        cursor_style_picker(ui, &ed, skin);
    });
    let output = render(&mut skin, vec![]);
    let image_id = ed.preview.scene.cursor_image_at(ed.source_at_playhead());
    let previews = [CursorSkin::System, CursorSkin::Touch].into_iter().filter(|skin| {
        let id = cursor_preview_id(&ed, *skin, image_id);
        ctx.data(|d| d.get_temp::<egui::TextureHandle>(id)).is_some()
    }).count();
    assert_eq!(previews, 2, "missing cursor preview textures");
    let original_id = cursor_preview_id(&ed, CursorSkin::System, image_id);
    let original = ctx.data(|d| d.get_temp::<egui::TextureHandle>(original_id)).unwrap();
    let bounds = output.shapes.iter().find_map(|shape| match &shape.shape {
        egui::Shape::Mesh(mesh) if mesh.texture_id == original.id() => Some(mesh.calc_bounds()),
        _ => None,
    }).expect("missing Original cursor preview mesh");
    let [width, height] = original.size();
    let expected = width as f32 / height as f32;
    let actual = bounds.width() / bounds.height();
    assert!((actual - expected).abs() < 0.01, "Original cursor aspect ratio changed from {expected} to {actual}");
    assert!(ctx.data(|d| d.get_temp::<egui::TextureHandle>(egui::Id::new(("chunk-icon", "cursor")))).is_some());
    for (label, expected) in [
        ("Vector", CursorSkin::Vector),
        ("Touch", CursorSkin::Touch),
        ("Original", CursorSkin::System),
    ] {
        let output = render(&mut skin, vec![]);
        let pos = card_center(&output, label);
        render(&mut skin, vec![Event::PointerMoved(pos), card_button(pos, true)]);
        render(&mut skin, vec![card_button(pos, false)]);
        assert_eq!(skin, expected, "{label} card did not select its skin");
    }
    drop(ed);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn click_effect_cards_select_each_effect() {
    let ctx = Context::default();
    theme::apply(&ctx);
    let mut effect = ClickEffect::None;
    let render = |effect: &mut ClickEffect, events| crate::app::test_frame(&ctx, RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(280.0, 100.0))),
        events,
        ..Default::default()
    }, |ui| {
        ui.set_width(280.0);
        click_effect_picker(ui, effect);
    });
    for (label, expected) in [
        ("Circle", ClickEffect::Circle),
        ("Ripple", ClickEffect::Ripple { strength: 2.0 }),
        ("None", ClickEffect::None),
    ] {
        let output = render(&mut effect, vec![]);
        let pos = card_center(&output, label);
        render(&mut effect, vec![Event::PointerMoved(pos), card_button(pos, true)]);
        render(&mut effect, vec![card_button(pos, false)]);
        assert_eq!(effect, expected, "{label} card did not select its effect");
    }
}

#[test]
fn transcription_controls_are_quiet_and_keep_the_action() {
    let dir = std::env::temp_dir().join(format!("glide-transcribe-simple-{}", std::process::id()));
    let path = dir.join("Captions.glide");
    crate::synth::write_package(&path, 1.0, 640, 400).unwrap();
    let mut ed = Editor::open(&path, crate::render::Gpu::headless().unwrap()).unwrap();
    let ctx = Context::default();
    theme::apply(&ctx);
    let output = crate::app::test_frame(&ctx, RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(280.0, 160.0))),
        ..Default::default()
    }, |ui| transcribe_controls(ui, &mut ed));
    let texts: Vec<_> = output.shapes.iter().filter_map(|shape| match &shape.shape {
        egui::Shape::Text(text) => Some(text.galley.text()),
        _ => None,
    }).collect();
    assert!(!texts.contains(&"Engine") && !texts.contains(&"Model"));
    assert!(texts.iter().any(|text| text.starts_with("Voxtral via Mistral")), "{texts:?}");
    assert!(texts.iter().any(|text| *text == "Add API key"), "a missing key offers the settings dialog");
    assert!(texts.contains(&"Transcribe microphone"));
    drop(ed);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn return_commits_a_caption_and_seeks_the_next_line() {
    use crate::project::recording::Word;
    let dir = std::env::temp_dir().join(format!("glide-return-{}", std::process::id()));
    let path = dir.join("Test.glide");
    crate::synth::write_package(&path, 2., 640, 400).unwrap();
    let mut ed = Editor::open(&path, crate::render::Gpu::headless().unwrap()).unwrap();
    ed.editing_captions = true;
    ed.tab = Tab::Transcript;
    ed.rec.transcript = vec![
        Word { start: 100., end: 450., text: "One".into() },
        Word { start: 1300., end: 1600., text: "Two".into() },
    ];
    let ctx = Context::default();
    theme::apply(&ctx);
    let id = |i: usize| egui::Id::new(("caption-row", &path, i));
    let frame = |ed: &mut Editor, events| {
        crate::app::test_frame(&ctx, RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(540., 540.))),
            events, ..Default::default()
        }, |panel| ui(panel, ed))
    };
    frame(&mut ed, vec![]);
    ctx.memory_mut(|m| m.request_focus(id(0)));
    frame(&mut ed, vec![Event::Text("!".into())]);
    frame(&mut ed, vec![Event::Key {
        key: egui::Key::Enter, physical_key: None, pressed: true, repeat: false,
        modifiers: Default::default(),
    }]);
    frame(&mut ed, vec![]);
    assert!(ctx.memory(|m| m.has_focus(id(1))));
    assert_eq!(ed.playhead, 1300.);
    assert!(ed.rec.transcript[0].text.contains('!'));
    assert_eq!(ed.rec.transcript[1].text, "Two");
    let output = frame(&mut ed, vec![Event::Text("?".into())]);
    let done = output.shapes.iter().find_map(|s| match &s.shape {
        egui::Shape::Text(t) if t.galley.text() == "Done" => Some(t.visual_bounding_rect().center()),
        _ => None,
    }).unwrap();
    assert!((done.y - (540. - theme::CONTROL_H / 2.)).abs() < 3.);
    for pressed in [true, false] {
        frame(&mut ed, vec![Event::PointerMoved(done), Event::PointerButton {
            pos: done, pressed, button: PointerButton::Primary, modifiers: Default::default(),
        }]);
    }
    assert!(!ed.editing_captions);
    assert!(ed.rec.transcript[1].text.contains('?'));
    drop(ed);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn transcript_tab_contains_the_caption_panel() {
    let dir = std::env::temp_dir().join(format!("glide-merged-captions-{}", std::process::id()));
    let path = dir.join("Transcript.glide");
    crate::synth::write_package(&path, 1.0, 640, 400).unwrap();
    let mut ed = Editor::open(&path, crate::render::Gpu::headless().unwrap()).unwrap();
    ed.tab = Tab::Transcript;
    ed.project.style.captions.show = false;
    ed.rec.transcript = vec![crate::project::recording::Word {
        start: 0., end: 500., text: "Example".into(),
    }];
    let ctx = Context::default();
    theme::apply(&ctx);
    crate::app::disable_animations(&ctx);
    let mut render = |events| {
        let output = crate::app::test_frame(&ctx, RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(300., 720.))),
            events, ..Default::default()
        }, |panel| ui(panel, &mut ed));
        output.shapes.iter().filter_map(|shape| match &shape.shape {
            egui::Shape::Text(t) => Some((t.galley.text().to_owned(), t.visual_bounding_rect().center())),
            _ => None,
        }).collect::<std::collections::HashMap<_, _>>()
    };
    let off = render(vec![]);
    assert!(off["Transcript"].y < off["Captions"].y);
    assert!(!off.contains_key("Show captions") && !off.contains_key("Text size"));
    let mut click = |pos| {
        for pressed in [true, false] {
            render(vec![Event::PointerMoved(pos), Event::PointerButton {
                pos, pressed, button: PointerButton::Primary, modifiers: Default::default(),
            }]);
        }
        render(vec![])
    };
    let on = click(off["Captions"]);
    assert!(on["Text size"].y < on["Edit captions"].y);
    assert!(!on.contains_key("Example"));
    let editing = click(on["Edit captions"]);
    assert!(editing.contains_key("Example"));
    let closed = click(editing["Done"]);
    assert!(!closed.contains_key("Example"));
    let confirm = click(closed["Transcribe again"]);
    assert!(confirm.contains_key("Transcribe microphone"));
    assert!(click(confirm["Cancel"]).contains_key("Transcribe again"));
    assert!(ed.transcribing.is_none());
    drop(ed);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn motion_blur_rows_have_uniform_spacing_and_alignment() {
    let ctx = Context::default();
    theme::apply(&ctx);
    let output = crate::app::test_frame(&ctx,
        RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(280.0, 240.0))),
            ..Default::default()
        },
        |ui| {
            ui.spacing_mut().item_spacing.y = theme::ROW_GAP;
            motion_blur(ui, &mut MotionBlur::default());
        },
    );
    let mut rows = output
        .shapes
        .iter()
        .filter_map(|shape| match &shape.shape {
            egui::Shape::Text(text) if ["Amount", "Cursor", "Panning", "Zoom"].contains(&text.galley.text()) => {
                Some((text.galley.text(), text.pos))
            }
            _ => None,
        })
        .collect::<Vec<_>>();
    rows.sort_by(|a, b| a.1.y.total_cmp(&b.1.y));
    assert_eq!(rows.iter().map(|row| row.0).collect::<Vec<_>>(), ["Amount", "Cursor", "Panning", "Zoom"]);
    let left = rows[0].1.x;
    assert!(rows.iter().all(|row| row.1.x == left), "rows are not left-aligned: {rows:?}");
    let expected = theme::PROPERTY_H + theme::ROW_GAP;
    for pair in rows.windows(2) {
        let actual = pair[1].1.y - pair[0].1.y;
        assert!((actual - expected).abs() < 0.01, "uneven row gap: {actual} instead of {expected}");
    }
}

#[test]
fn legacy_wallpaper_is_context_not_a_picker() {
    let wallpaper = Background::Wallpaper { id: "aurora".into() };
    assert_eq!(background_title(&wallpaper), "Background · Wallpaper");
    assert!(BACKGROUND_OPTIONS.iter().all(|(kind, _)| *kind != K::Wall));
    let color = Background::Color { color: Color::rgb(52, 120, 246) };
    assert_eq!(background_title(&color), "Background");
}

#[test]
fn gradient_presets_have_identical_rounded_geometry() {
    let dir = std::env::temp_dir().join(format!("glide-swatches-{}", std::process::id()));
    let path = dir.join("Swatches.glide");
    crate::synth::write_package(&path, 1.0, 1280, 800).unwrap();
    let mut ed = Editor::open(&path, crate::render::Gpu::headless().unwrap()).unwrap();
    ed.project.style.padding = 0.;
    ed.project.style.corner_radius = 0.;
    ed.project.style.inset.padding = 7.;
    let inset = ed.project.style.inset.clone();
    let ctx = Context::default();
    theme::apply(&ctx);
    let output = render_background(&ctx, &mut ed, vec![]);
    let swatches: Vec<_> = output.shapes.iter().filter_map(|shape| match &shape.shape {
        egui::Shape::Mesh(mesh) if mesh.texture_id == egui::TextureId::default() && mesh.vertices.len() > 10 => {
            let rect = egui::Rect::from_points(&mesh.vertices.iter().map(|v| v.pos).collect::<Vec<_>>());
            let sharp = mesh.vertices.iter().any(|v| [rect.left_top(), rect.right_top(), rect.right_bottom(), rect.left_bottom()].contains(&v.pos));
            Some((rect, !sharp))
        }
        _ => None,
    }).collect();
    assert_eq!(swatches.len(), GRADIENTS.len());
    let side = (280. - 6. * theme::ROW_GAP) / 7. - 2.;
    assert!(swatches.iter().all(|(rect, rounded)| (rect.size() - vec2(side, side)).length() < 0.1 && *rounded), "{swatches:?}");
    let first = swatches.first().unwrap().0;
    assert!((first.left() - 1.0).abs() < 0.01);
    assert!(swatches.iter().all(|(rect, _)| (rect.center().y - first.center().y).abs() < 0.01), "tiles wrapped: {swatches:?}");
    // Seven fractional tile widths accumulate a fraction of a pixel of layout rounding.
    assert!((swatches.last().unwrap().0.right() - 279.0).abs() < 0.125, "tiles do not fill the 280 pt row: {swatches:?}");
    for pair in swatches.windows(2) {
        assert!((pair[1].0.left() - pair[0].0.right() - theme::ROW_GAP - 2.0).abs() < 0.01);
    }
    for ((rect, _), &(_, stops)) in swatches.iter().zip(GRADIENTS) {
        let pos = rect.center();
        let button = |pressed| Event::PointerButton {
            pos, pressed, button: PointerButton::Primary, modifiers: egui::Modifiers::NONE,
        };
        render_background(&ctx, &mut ed, vec![Event::PointerMoved(pos), button(true)]);
        render_background(&ctx, &mut ed, vec![button(false)]);
        assert_eq!(ed.project.style.background, Background::Gradient { angle: 90., stops: stops.to_vec() });
        assert_eq!(ed.project.style.padding, 0.);
        assert_eq!(ed.project.style.corner_radius, 0.);
        assert_eq!(ed.project.style.inset, inset);
    }
    drop(ed);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn legacy_wallpaper_has_no_thumbnails_and_changes_only_on_explicit_choice() {
    let dir = std::env::temp_dir().join(format!("glide-wallpaper-option-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("Wallpaper.glide");
    crate::synth::write_package(&path, 1.0, 1280, 800).unwrap();
    let gpu = crate::render::Gpu::headless().unwrap();
    let mut ed = Editor::open(&path, gpu).unwrap();
    ed.project.style.background = Background::Wallpaper { id: "aurora".into() };
    let ctx = Context::default();
    theme::apply(&ctx);
    let output = render_background(&ctx, &mut ed, vec![]);
    assert!(matches!(&ed.project.style.background, Background::Wallpaper { .. }));
    fn thumbnail(shape: &egui::Shape) -> bool {
        match shape {
            egui::Shape::Mesh(mesh) if mesh.texture_id != egui::TextureId::default() => {
                let points = mesh.vertices.iter().map(|v| v.pos).collect::<Vec<_>>();
                let rect = egui::Rect::from_points(&points);
                rect.width() > 20.0 && rect.height() > 20.0
            }
            egui::Shape::Vec(shapes) => shapes.iter().any(thumbnail),
            _ => false,
        }
    }
    assert!(!output.shapes.iter().any(|shape| thumbnail(&shape.shape)), "legacy wallpaper picker is still visible");
    let pos = output
        .shapes
        .iter()
        .find_map(|shape| match &shape.shape {
            egui::Shape::Text(text) if text.galley.text() == "Gradient" => Some(text.pos + text.galley.size() * 0.5),
            _ => None,
        })
        .expect("Gradient option");
    let button = |pressed| Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    render_background(&ctx, &mut ed, vec![Event::PointerMoved(pos), button(true)]);
    render_background(&ctx, &mut ed, vec![button(false)]);
    assert!(matches!(&ed.project.style.background, Background::Gradient { .. }));
    ed.undo();
    assert!(matches!(&ed.project.style.background, Background::Wallpaper { id } if id == "aurora"));
    let _ = std::fs::remove_dir_all(&dir);
}
