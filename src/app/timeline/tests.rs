use super::*;

fn painted_icon_rect(output: &egui::FullOutput, ctx: &egui::Context, icon: Icon) -> Rect {
    let texture = ctx.data(|data| data.get_temp::<egui::TextureHandle>(
        egui::Id::new(("chunk-icon", icon.slug())),
    )).unwrap_or_else(|| panic!("{} icon was not loaded", icon.slug())).id();
    output.shapes.iter().find_map(|shape| match &shape.shape {
        egui::Shape::Mesh(mesh) if mesh.texture_id == texture => {
            Some(Rect::from_points(&mesh.vertices.iter().map(|vertex| vertex.pos).collect::<Vec<_>>()))
        }
        _ => None,
    }).unwrap_or_else(|| panic!("{} icon was not painted", icon.slug()))
}

#[test]
fn track_icons_are_compact_and_show_names_only_on_hover() {
    use egui::{Event, RawInput};

    let ctx = egui::Context::default();
    theme::apply(&ctx);
    let center = pos2(rail::ICON_SIZE / 2., 80.);
    let mut time = 0.;
    let mut render = |events| {
        time += 0.1;
        crate::app::test_frame(&ctx, RawInput {
            screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(240., 160.))),
            time: Some(time),
            events,
            ..Default::default()
        }, |ui| track_icon(ui, 0., center.y, TRACKS[0].0, TRACKS[0].1))
    };

    let output = render(vec![]);
    assert_eq!(GUTTER, 32.);
    let artwork = painted_icon_rect(&output, &ctx, TRACKS[0].0);
    assert_eq!(artwork, Rect::from_center_size(center, vec2(rail::ICON_SIZE, rail::ICON_SIZE)));
    assert_eq!(artwork.left(), 0., "icon should align with the panel content edge");
    assert_eq!(GUTTER - artwork.right(), theme::GROUP_GAP,
        "icon-to-track space should match the panel's left margin");
    assert!(!output.shapes.iter().any(|shape| matches!(&shape.shape,
        egui::Shape::Text(text) if text.galley.text() == "Clip"
    )), "track name should not be painted beside the icon");

    render(vec![Event::PointerMoved(center)]);
    let output = render(vec![Event::PointerMoved(center)]);
    assert_eq!(output.shapes.iter().filter(|shape| matches!(&shape.shape,
        egui::Shape::Text(text) if text.galley.text() == "Clip"
    )).count(), 1, "hover should show the track name as a tooltip");
}

#[test]
fn fit_reserves_compact_icon_gutter_for_short_and_long_recordings() {
    for seconds in [0.25, 3., 600., 7200.] {
        let scale = fit_scale(916., seconds * 1000.);
        assert!((scale * seconds as f32 + GUTTER - 916.).abs() < 0.01);
    }
}

#[test]
fn ruler_dots_stay_on_ticks_at_both_edges() {
    let dir = std::env::temp_dir().join(format!("glide-ruler-edges-{}", std::process::id()));
    let path = dir.join("Edges.glide");
    crate::synth::write_package(&path, 2., 640, 400).unwrap();
    let mut ed = Editor::open(&path, crate::render::Gpu::headless().unwrap()).unwrap();
    ed.px_per_sec = (720. - GUTTER) / 2.;
    let ctx = egui::Context::default();
    theme::apply(&ctx);
    let output = crate::app::test_frame(&ctx, egui::RawInput {
        screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(720., 360.))),
        ..Default::default()
    }, |panel| ui(panel, &mut ed));
    for x in [GUTTER, 720.] {
        assert!(output.shapes.iter().any(|shape| matches!(&shape.shape,
            egui::Shape::Circle(circle) if circle.radius == 2.0
                && (circle.center.x - x).abs() < 0.01
                && (circle.center.y - DOT_Y).abs() < 0.01
        )), "missing ruler dot at tick {x}");
    }
    drop(ed);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn timeline_hover_clip_scrub_and_cut_restore() {
    use egui::{Event, PointerButton, RawInput};
    let dir = std::env::temp_dir().join(format!("glide-scrub-{}", std::process::id()));
    let path = dir.join("Scrub.glide");
    crate::synth::write_package(&path, 2., 640, 400).unwrap();
    let mut ed = Editor::open(&path, crate::render::Gpu::headless().unwrap()).unwrap();
    ed.px_per_sec = 200.;
    ed.seek(1000.);
    ed.split();
    ed.edit(|p| p.timeline.slices[0].end = 750.);
    let cut = ed.project.timeline.clone();
    ed.seek(0.);
    let ctx = egui::Context::default();
    theme::apply(&ctx);
    let frame = |ed: &mut Editor, events| crate::app::test_frame(&ctx, RawInput {
        screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(720., 360.))),
        events, ..Default::default()
    }, |panel| ui(panel, ed));
    let button = |pos, pressed| Event::PointerButton {
        pos, pressed, button: PointerButton::Primary, modifiers: egui::Modifiers::NONE,
    };
    frame(&mut ed, vec![]);
    let clip = pos2(GUTTER + 80., RULER_H + 22.);
    let near = pos2(GUTTER + 8., PIN_H);
    let out = frame(&mut ed, vec![Event::PointerMoved(near)]);
    assert!(out.shapes.iter().any(|s| matches!(&s.shape, egui::Shape::LineSegment { points, .. }
        if points[0] == near && points[1].y > RULER_H)));
    frame(&mut ed, vec![Event::PointerMoved(clip), button(clip, true)]);
    assert!((ed.playhead - 400.).abs() < 0.01);
    frame(&mut ed, vec![button(clip, false)]);
    assert!((ed.playhead - 400.).abs() < 0.01);
    let to = clip + vec2(40., 0.);
    frame(&mut ed, vec![button(clip, true)]);
    frame(&mut ed, vec![Event::PointerMoved(to)]);
    frame(&mut ed, vec![button(to, false)]);
    assert!((ed.playhead - 600.).abs() < 0.01);
    let edge = pos2(GUTTER + 149., clip.y);
    let out = frame(&mut ed, vec![Event::PointerMoved(edge)]);
    assert_eq!(out.platform_output.cursor_icon, egui::CursorIcon::ResizeHorizontal);
    assert!(out.shapes.iter().any(|s| matches!(&s.shape, egui::Shape::Rect(r)
        if r.rect.center() == edge && r.rect.width() == 8. && r.rect.height() == 26.)));
    let pin = pos2(GUTTER + 150., RULER_H - 17.);
    frame(&mut ed, vec![Event::PointerMoved(pin), button(pin, true)]);
    frame(&mut ed, vec![button(pin, false)]);
    assert_eq!(ed.project.timeline.slices.len(), 1);
    assert_eq!(ed.duration(), 2000.);
    ed.undo();
    assert_eq!(ed.project.timeline, cut);
    ed.edit(|p| {
        p.timeline.slices[1].speed = 2.;
        p.timeline.speech.push(crate::project::model::SpeechMark {
            voice_id: None, start: 750., end: 1000., words: "um".into(),
        });
    });
    let speech = ed.project.timeline.clone();
    frame(&mut ed, vec![]);
    let chip = pos2(GUTTER + 165., RULER_H + 20.);
    frame(&mut ed, vec![Event::PointerMoved(chip), button(chip, true)]);
    frame(&mut ed, vec![button(chip, false)]);
    assert_eq!(ed.project.timeline, speech, "a hidden chip intercepted a clip click");
    for _ in 0..15 { frame(&mut ed, vec![]); }
    frame(&mut ed, vec![Event::PointerMoved(chip), button(chip, true)]);
    frame(&mut ed, vec![button(chip, false)]);
    assert!(ed.project.timeline.speech.is_empty());
    assert_eq!(ed.project.timeline.slices[0].end, 1000.);
    assert_eq!(ed.project.timeline.slices[1].speed, 2.);
    ed.undo();
    assert_eq!(ed.project.timeline, speech);
    // A restored phrase remains on the timeline, with its action reversed.
    ed.edit(|p| {
        use crate::project::model::{SpeechTrack, Phrase};
        p.timeline.speech_tracks.push(std::sync::Arc::new(SpeechTrack {
            voice_id: None, file: "mic.wav".into(), words: vec![],
            phrases: vec![Phrase { range: 0..0, mark: p.timeline.speech[0].clone() }],
        }));
        p.timeline.slices[1].speed = 1.;
    });
    for removed in [false, true] {
        frame(&mut ed, vec![]);
        frame(&mut ed, vec![Event::PointerMoved(chip), button(chip, true)]);
        frame(&mut ed, vec![button(chip, false)]);
        assert_eq!(ed.project.timeline.speech.len(), usize::from(removed));
        assert_eq!(Rows::new(None, &ed).speech, 1.);
    }
    ed.seek(50.);
    ed.split();
    assert_eq!(ed.project.timeline.slices.len(), 3, "manual split near the start");
    ed.split();
    assert_eq!(ed.project.timeline.slices.len(), 3);
    assert!(ed.status.is_some(), "explain a split at an existing boundary");
    ed.seek(400.);
    ed.split();
    assert_eq!(ed.project.timeline.slices.len(), 4);
    let scissors = pos2(GUTTER + 80., RULER_H + 1. - 9. * 1.4);
    frame(&mut ed, vec![]);
    frame(&mut ed, vec![Event::PointerMoved(scissors), button(scissors, true)]);
    frame(&mut ed, vec![button(scissors, false)]);
    assert_eq!(ed.project.timeline.slices.len(), 3, "clicking the scissors rejoins a manual split");
    drop(ed);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn closing_block_follows_scrolled_content() {
    let ctx = egui::Context::default();
    ctx.all_styles_mut(|style| style.animation_time = 0.16);
    let render = |time, scroll: f32, present| {
        crate::app::test_frame(&ctx, egui::RawInput { time: Some(time), ..Default::default() }, |ui| {
            let mut blocks = Blocks::begin(ui, "Test.glide".into(), pos2(-scroll, 0.));
            if present {
                blocks.paint(ui, Rect::from_min_size(pos2(150., 30.), vec2(100., 40.)),
                    Selection::Zoom(1), false, false, "Zoom", None);
            }
            blocks.finish(ui, None);
        })
    };
    render(0., 0., true);
    render(0.01, 0., false);
    let out = render(0.08, 60., false);
    assert!(out.shapes.iter().any(|s| matches!(&s.shape, egui::Shape::Rect(r)
        if r.rect.left() == 90. && r.rect.width() == 100. && r.rect.height() < 40.)));
}

#[test]
fn split_separates_the_painted_edges_without_moving_the_edit() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("Split.glide");
    crate::synth::write_package(&path, 2., 640, 400).unwrap();
    let mut ed = Editor::open(&path, crate::render::Gpu::headless().unwrap()).unwrap();
    ed.px_per_sec = 200.;
    let ctx = egui::Context::default();
    theme::apply(&ctx);
    let render = |ed: &mut Editor, time, pointer: Option<egui::Pos2>| {
        crate::app::test_frame(&ctx, egui::RawInput {
            screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(720., 360.))),
            time: Some(time),
            events: pointer.into_iter().map(egui::Event::PointerMoved).collect(),
            ..Default::default()
        }, |panel| ui(panel, ed))
    };
    let gap = |out: &egui::FullOutput| {
        let clips: Vec<_> = out.shapes.iter().filter_map(|s| match &s.shape {
            egui::Shape::Rect(r) if r.rect.height() == TRACK_H && (185. ..200.).contains(&r.rect.width()) => Some(r.rect),
            _ => None,
        }).collect();
        assert_eq!(clips.len(), 2);
        clips[1].left() - clips[0].right()
    };
    render(&mut ed, 0., None);
    ed.seek(1000.);
    ed.split();
    let edit = ed.project.timeline.clone();
    assert_eq!(gap(&render(&mut ed, 0.01, None)), 2.);
    assert!(gap(&render(&mut ed, 0.1, None)) > 10.);
    assert_eq!(gap(&render(&mut ed, 0.4, None)), 2.);
    assert_eq!(ed.project.timeline, edit);
    assert_eq!(ed.playhead, 1000.);

    let pos = pos2(GUTTER + 90., RULER_H + 22.);
    let mut handles = |time| render(&mut ed, time, Some(pos)).shapes.iter().filter_map(|s| match &s.shape {
        egui::Shape::Rect(r) if r.rect.center().y == pos.y
            && (r.rect.center().x == GUTTER + 1. || r.rect.center().x == GUTTER + 199.) => Some(r.rect.height()),
        _ => None,
    }).collect::<Vec<_>>();
    // Handles grow over twice the base duration and fold away faster.
    assert!(handles(0.41).is_empty());
    let mid = handles(0.47);
    assert_eq!(mid.len(), 2);
    assert!(mid.iter().all(|h| *h > 0. && *h < 26.));
    assert_eq!(handles(0.75), [26., 26.]);
}

#[test]
fn handles_fold_from_one_block_while_they_grow_on_the_next_and_match_the_outline() {
    use egui::RawInput;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("Handles.glide");
    crate::synth::write_package(&path, 2., 640, 400).unwrap();
    let mut ed = Editor::open(&path, crate::render::Gpu::headless().unwrap()).unwrap();
    ed.px_per_sec = 200.;
    ed.seek(1000.);
    ed.split();
    let ids: Vec<u64> = ed.project.timeline.slices.iter().map(|s| s.id).collect();
    let ctx = egui::Context::default();
    theme::apply(&ctx);
    let render = |ed: &mut Editor, time, pointer: Option<egui::Pos2>| {
        crate::app::test_frame(&ctx, RawInput {
            screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(720., 360.))),
            time: Some(time),
            events: pointer.into_iter().map(egui::Event::PointerMoved).collect(),
            ..Default::default()
        }, |panel| ui(panel, ed))
    };
    let y = RULER_H + 22.;
    // Each block's two handles: the edge they sit on, their height and fill.
    let handles = |out: &egui::FullOutput| out.shapes.iter().filter_map(|s| match &s.shape {
        egui::Shape::Rect(r) if r.rect.center().y == y && r.rect.height() <= 26.001 && r.rect.width() <= 8.001 => {
            Some((r.rect.center().x, r.rect.height(), r.fill))
        }
        _ => None,
    }).collect::<Vec<_>>();
    let (first, second) = (pos2(GUTTER + 60., y), pos2(GUTTER + 260., y));
    let edges = |blocks: &[f32]| blocks.iter().map(|&left| vec![left + 1., left + 199.]).flatten().collect::<Vec<_>>();

    render(&mut ed, 0., None);
    render(&mut ed, 1., Some(first));
    let grown = handles(&render(&mut ed, 1.5, Some(first)));
    assert_eq!(grown.iter().map(|h| h.1).collect::<Vec<_>>(), [26., 26.]);

    // Moving to the next block folds the first pair away while the next grows.
    let leaving = handles(&render(&mut ed, 1.6, Some(second)));
    assert_eq!(leaving.iter().map(|h| h.0).collect::<Vec<_>>(), edges(&[GUTTER]));
    let crossing = handles(&render(&mut ed, 1.72, Some(second)));
    let mut sorted = crossing.clone();
    sorted.sort_by(|a, b| a.0.total_cmp(&b.0));
    assert_eq!(sorted.iter().map(|h| h.0).collect::<Vec<_>>(), edges(&[GUTTER, GUTTER + 200.]), "both pairs are on their way: {crossing:?}");
    assert!(sorted[..2].iter().all(|h| h.1 < 26. && h.1 > 0.) && sorted[2..].iter().all(|h| h.1 < 26. && h.1 > 0.),
        "the old pair folds and the new one grows: {sorted:?}");
    let moved = handles(&render(&mut ed, 2.2, Some(second)));
    assert_eq!(moved.iter().map(|h| h.0).collect::<Vec<_>>(), edges(&[GUTTER + 200.]));
    assert_eq!(moved.iter().map(|h| h.1).collect::<Vec<_>>(), [26., 26.]);

    // A hovered block's handles are neutral, with a line in the surface colour.
    let p = theme::palette(false);
    assert!(moved.iter().all(|h| h.2 == p.text.gamma_multiply(0.86)), "{moved:?}");
    assert!(render(&mut ed, 2.3, Some(second)).shapes.iter().any(|s| matches!(&s.shape,
        egui::Shape::LineSegment { stroke, .. } if stroke.color == p.inspector)));

    // A selected block's handles match its outline.
    ed.selection = Selection::Slice(ids[1]);
    let selected = handles(&render(&mut ed, 2.4, Some(second)));
    assert!(selected.iter().all(|h| h.2 == p.accent_line), "{selected:?}");
    assert!(render(&mut ed, 2.5, Some(second)).shapes.iter().any(|s| matches!(&s.shape,
        egui::Shape::LineSegment { stroke, .. } if stroke.color == theme::ON_YELLOW)));
    drop(ed);
}

#[test]
fn trim_follows_the_pointer_and_stops_when_it_stops() {
    use egui::{Event, PointerButton, RawInput};
    let dir = std::env::temp_dir().join(format!("glide-trim-{}", std::process::id()));
    let path = dir.join("Trim.glide");
    crate::synth::write_package(&path, 2., 640, 400).unwrap();
    let mut ed = Editor::open(&path, crate::render::Gpu::headless().unwrap()).unwrap();
    ed.px_per_sec = 100.;
    let ctx = egui::Context::default();
    theme::apply(&ctx);
    let frame = |ed: &mut Editor, events| crate::app::test_frame(&ctx, RawInput {
        screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(720., 360.))),
        events, ..Default::default()
    }, |panel| ui(panel, ed));
    let at = |dx| pos2(GUTTER + 1. + dx, RULER_H + 22.);
    let button = |dx, pressed| Event::PointerButton {
        pos: at(dx), button: PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE,
    };
    frame(&mut ed, vec![]);
    let hover = frame(&mut ed, vec![Event::PointerMoved(at(0.))]);
    assert!(hover.shapes.iter().any(|s| matches!(&s.shape, egui::Shape::Rect(r)
        if r.rect.center() == at(0.) && r.rect.width() == 8. && s.clip_rect.contains_rect(r.rect)
    )), "the full grip must straddle the first clip's left edge");
    frame(&mut ed, vec![Event::PointerMoved(at(0.)), button(0., true)]);
    for dx in [12., 15., 33., 30.] {
        let out = frame(&mut ed, vec![Event::PointerMoved(at(dx))]);
        assert_eq!(out.platform_output.cursor_icon, egui::CursorIcon::ResizeHorizontal);
        assert!(out.shapes.iter().any(|shape| matches!(&shape.shape, egui::Shape::Rect(r)
            if r.rect.width() == 8. && r.rect.height() == 26.
                && r.rect.center().distance(at(dx)) < 0.01
        )), "trim handle lagged behind the pointer at {dx}");
    }
    let held = ed.project.timeline.slices[0].start;
    frame(&mut ed, vec![]);
    assert_eq!(held, ed.project.timeline.slices[0].start, "stationary pointer changed trim");
    assert!((held - 300.).abs() < 0.01);
    frame(&mut ed, vec![Event::PointerMoved(at(20.)), button(20., false)]);
    assert!((ed.project.timeline.slices[0].start - 200.).abs() < 0.01);
    drop(ed);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn blocks_unfold_when_added_and_fold_away_when_removed() {
    use egui::RawInput;
    let dir = std::env::temp_dir().join(format!("glide-block-fold-{}", std::process::id()));
    let path = dir.join("Fold.glide");
    crate::synth::write_package(&path, 2., 640, 400).unwrap();
    let mut ed = Editor::open(&path, crate::render::Gpu::headless().unwrap()).unwrap();
    let ctx = egui::Context::default();
    theme::apply(&ctx);
    ctx.all_styles_mut(|style| style.animation_time = 0.16);
    let render = |ed: &mut Editor, time: f64| {
        let mut extra = (0., 0., 0.);
        let output = crate::app::test_frame(&ctx, RawInput {
            screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(720., 360.))),
            time: Some(time),
            ..Default::default()
        }, |panel| {
            ui(panel, ed);
            let rows = Rows::new(Some(panel), ed);
            extra = (rows.warnings, rows.speech * PITCH, rows.voice * PITCH);
        });
        (output, extra)
    };
    // Only the clip and mask tracks have content in this fixture.
    let masks = |output: &egui::FullOutput| -> Vec<Rect> {
        output.shapes.iter().filter_map(|s| match &s.shape {
            egui::Shape::Rect(r) if r.fill.a() > 0 && r.rect.height() < TRACK_H && r.rect.width() > 20.
                && r.rect.top() >= RULER_H + PITCH
                && r.rect.bottom() <= RULER_H + 2. * PITCH => Some(r.rect),
            egui::Shape::Mesh(mesh) if s.clip_rect.top() >= RULER_H + PITCH
                && s.clip_rect.bottom() <= RULER_H + 2. * PITCH
                && mesh.calc_bounds().width() > 20. => Some(mesh.calc_bounds()),
            _ => None,
        }).collect()
    };
    ed.project.timeline.zooms.clear();
    ed.project.timeline.masks.clear();
    ed.project.timeline.voiceovers.clear();
    ed.project.timeline.speech.clear();
    assert_eq!(render(&mut ed, 0.).1, (0., 0., 0.), "an empty timeline starts settled");

    let (output, _) = render(&mut ed, 0.);
    assert!(masks(&output).is_empty());
    ed.add_mask();
    let start = masks(&render(&mut ed, 0.01).0);
    assert!(start.iter().all(|r| r.height() < 2.), "a new block starts edge-on: {start:?}");
    let (opening, _) = render(&mut ed, 0.09);
    let full = masks(&render(&mut ed, 0.3).0)[0];
    assert_eq!(full.height(), TRACK_H - 1.);
    assert!(masks(&opening)[0].height() < full.height(), "a new block unfolds instead of arriving full size");
    // The voice-over row grows with its first take.
    ed.project.timeline.voiceovers.push(crate::project::model::VoiceOver { duration: 1500., ..Default::default() });
    render(&mut ed, 0.31);
    let (_, growing) = render(&mut ed, 0.38);
    let (_, grown) = render(&mut ed, 0.6);
    assert!(growing.2 > 0. && growing.2 < TRACK_H + GAP, "voice row {}", growing.2);
    assert_eq!(grown.2, TRACK_H + GAP);

    // A project opened with items shows them settled on the first frame.
    let mut opened = Editor::open(&path, crate::render::Gpu::headless().unwrap()).unwrap();
    opened.project.timeline.zooms.clear();
    opened.project.timeline.masks = ed.project.timeline.masks.clone();
    opened.project.timeline.voiceovers.clear();
    assert_eq!(masks(&render(&mut opened, 0.605).0)[0].height(), TRACK_H - 1.);

    ed.selection = Selection::Mask(ed.project.timeline.masks[0].id);
    ed.delete_selection();
    ed.project.timeline.voiceovers.clear();
    render(&mut ed, 0.61);
    let (closing, _) = render(&mut ed, 0.68);
    let (gone, shrunk) = render(&mut ed, 0.9);
    assert!(!masks(&closing).is_empty(), "a removed block folds away before it disappears");
    assert!(masks(&closing)[0].height() < full.height());
    assert!(masks(&gone).is_empty());
    assert_eq!(shrunk.2, 0., "the last voice-over takes its row with it");
    drop(ed);
    drop(opened);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn overlapping_blocks_select_without_seeking_and_delete_from_the_timeline() {
    use egui::{Event, PointerButton, RawInput};
    let dir = std::env::temp_dir().join(format!("glide-track-click-{}", std::process::id()));
    let path = dir.join("Tracks.glide");
    crate::synth::write_package(&path, 2., 640, 400).unwrap();
    let mut ed = Editor::open(&path, crate::render::Gpu::headless().unwrap()).unwrap();
    ed.rec.meta.camera = Some(ed.rec.meta.screen.clone());
    ed.px_per_sec = 100.;
    ed.seek(ed.duration());
    ed.add_mask();
    let first_mask = ed.selection;
    ed.seek(0.);
    ed.add_mask();
    let second_mask = ed.selection;
    ed.add_camera_layout();
    let first_layout = ed.selection;
    ed.add_camera_layout();
    let second_layout = ed.selection;
    ed.project.timeline.zooms.clear();
    ed.add_zoom();
    let first_zoom = ed.selection;
    ed.add_zoom();
    let second_zoom = ed.selection;
    let voice_id = ed.project.timeline.new_id();
    ed.project.timeline.voiceovers.push(crate::project::model::VoiceOver {
        id: voice_id, file: "test.wav".into(), start: 0.0, duration: 1500.0, ..Default::default()
    });
    let voiceover = Selection::VoiceOver(voice_id);
    let ctx = egui::Context::default();
    theme::apply(&ctx);
    let frame = |ed: &mut Editor, events| crate::app::test_frame(&ctx, RawInput {
        screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(720., 360.))),
        events,
        ..Default::default()
    }, |panel| ui(panel, ed));
    let click = |ed: &mut Editor, pos, button| {
        let event = |pressed| Event::PointerButton { pos, button, pressed, modifiers: egui::Modifiers::NONE };
        frame(ed, vec![Event::PointerMoved(pos), event(true)]);
        frame(ed, vec![event(false)]);
    };
    for ms in [0., 1000., 1120.] {
        ed.seek(ms);
        let output = frame(&mut ed, vec![]);
        for label in ["0:00", "0:01"] {
            assert!(output.shapes.iter().any(|s| matches!(&s.shape,
                egui::Shape::Text(t) if t.galley.text() == label
                    && t.pos.y >= RULER_TOP_INSET
                    && t.pos.y + t.galley.size().y <= RULER_TOP_INSET + LABEL_H
            )), "ruler label {label} missing, outside its inset, or overlapping the handle at {ms} ms");
        }
    }
    ed.seek(0.);
    let hover = pos2(GUTTER + 100., RULER_TOP_INSET + LABEL_H / 2.);
    let output = frame(&mut ed, vec![Event::PointerMoved(hover)]);
    assert_eq!(ed.playhead, 0.);
    assert!(output.shapes.iter().any(|s| matches!(&s.shape,
        egui::Shape::Text(t) if t.galley.text() == "0:01" && Rect::from_min_size(t.pos, t.galley.size()).contains(hover))));
    for x in [GUTTER, hover.x] {
        assert!(output.shapes.iter().any(|s| matches!(&s.shape,
            egui::Shape::LineSegment { points, stroke } if stroke.width == 1.
                && (points[0].x - x).abs() < 0.01 && points[0].y == PIN_H && points[1].y - points[0].y > TRACK_H
        )), "missing timeline guide at {x}");
    }
    assert!(output.shapes.iter().any(|s| matches!(&s.shape,
        egui::Shape::Circle(c) if c.radius == 2. && c.center == pos2(GUTTER + 100., DOT_Y))));
    for (row, lane, expected, label) in [
        (1, 0, first_zoom, "Delete zoom"), (1, 1, second_zoom, "Delete zoom"),
        (2, 0, first_mask, "Delete mask"), (2, 1, second_mask, "Delete mask"),
        (3, 0, first_layout, "Delete camera layout"), (3, 1, second_layout, "Delete camera layout"),
        (4, 0, voiceover, "Delete voice-over"),
    ] {
        let y = RULER_H + 2. + row as f32 * (TRACK_H + GAP) + (lane as f32 + 0.5) * TRACK_H / 2.;
        let pos = pos2(GUTTER + 90., y);
        ed.selection = Selection::None;
        click(&mut ed, pos, PointerButton::Primary);
        assert_eq!(ed.selection, expected);
        assert_eq!(ed.playhead, 0.);
        ed.selection = Selection::None;
        click(&mut ed, pos, PointerButton::Secondary);
        assert_eq!(ed.selection, expected);
        let out = frame(&mut ed, vec![]);
        let delete = out.shapes.iter().find_map(|s| match &s.shape {
            egui::Shape::Text(t) if t.galley.text() == label => Some(t.pos + t.galley.size() / 2.),
            _ => None,
        }).expect("contextual delete");
        let before = ed.project.timeline.clone();
        click(&mut ed, delete, PointerButton::Primary);
        assert_eq!(ed.selection, Selection::None);
        assert_ne!(ed.project.timeline, before);
        ed.undo();
        assert_eq!(ed.project.timeline, before);
        frame(&mut ed, vec![]);
    }
    let center = pos2(GUTTER + 90., RULER_H + 2. + 4.0 * (TRACK_H + GAP) + TRACK_H / 2.);
    let press = |pressed, pos| Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
    ed.selection = Selection::None;
    frame(&mut ed, vec![Event::PointerMoved(center)]);
    frame(&mut ed, vec![Event::PointerMoved(center), press(true, center)]);
    frame(&mut ed, vec![Event::PointerMoved(pos2(center.x + 20., center.y))]);
    frame(&mut ed, vec![Event::PointerMoved(pos2(center.x + 50., center.y))]);
    frame(&mut ed, vec![Event::PointerMoved(pos2(center.x + 50., center.y)), press(false, pos2(center.x + 50., center.y))]);
    assert_eq!(ed.selection, voiceover);
    assert_eq!(ed.project.timeline.voiceovers[0].start, 500.0);
    assert_eq!(ed.project.timeline.voiceovers[0].duration, 1500.0);
    ed.selection = Selection::None;
    ed.project.timeline.voiceovers.clear();
    let baseline = extra_height(&ed);
    ed.project.timeline.voiceovers.push(crate::project::model::VoiceOver { duration: 2000., ..Default::default() });
    assert_eq!(extra_height(&ed), baseline + TRACK_H + GAP);
    ed.mask_watch.found.push(crate::exposure::Exposure { mask: 1, start: 100., end: 700. });
    assert_eq!(extra_height(&ed), baseline + TRACK_H + GAP + WARN_H + GAP);
    ed.selection = Selection::Slice(ed.project.timeline.slices[0].id);
    // The new take's row finishes unfolding before its label can be measured.
    for _ in 0..12 { frame(&mut ed, vec![]); }
    let output = frame(&mut ed, vec![]);
    let text_center_y = |prefix: &str| output.shapes.iter().find_map(|shape| match &shape.shape {
        egui::Shape::Text(t) if t.galley.text().starts_with(prefix) => Some(t.pos.y + t.galley.size().y / 2.),
        _ => None,
    }).unwrap();
    for name in TRACKS.iter().map(|(_, name)| *name).chain(["Speech", "Voice-over"]) {
        assert!(!output.shapes.iter().any(|shape| matches!(&shape.shape,
            egui::Shape::Text(text) if text.galley.text() == name
        )), "track name {name} should only appear in its hover tooltip");
    }
    let voice_icon = painted_icon_rect(&output, &ctx, rail::icon(Some(Tab::Audio)));
    assert!((voice_icon.center().y - text_center_y("Take 1  ·")).abs() < 1.,
        "voice-over icon should stay aligned with its track");
    ed.mask_watch.found.clear();
    ed.seek(1000.);
    ed.split();
    ed.edit(|p| {
        p.timeline.slices[0].end = 500.;
        p.timeline.slices[1].start = 1500.;
    });
    let output = frame(&mut ed, vec![]);
    assert!(output.shapes.iter().any(|s| matches!(&s.shape, egui::Shape::Text(t)
        if t.galley.text() == "1s" && (t.pos.x + t.galley.size().x / 2. - GUTTER - 50.).abs() < 1.)));
    drop(ed);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn only_truncated_block_labels_fade() {
    let ctx = egui::Context::default();
    theme::apply(&ctx);
    for (width, truncated) in [(50., true), (220., false)] {
        let output = crate::app::test_frame(&ctx, Default::default(), |ui| {
            let rect = Rect::from_min_size(pos2(10., 10.), vec2(width, TRACK_H));
            paint_block(ui, rect, colors(Selection::Layout(1), true).unwrap(), true, false, "Camera only", 1., None);
        });
        let faded = output.shapes.iter().any(|s| matches!(&s.shape,
            egui::Shape::Mesh(m) if m.vertices.len() == 4
                && m.vertices[0].color == Color32::TRANSPARENT
                && m.vertices[1].color.a() == 255
                && m.vertices[1].pos.x == 10. + width - 5.
        ));
        assert_eq!(faded, truncated);
    }
}

#[test]
fn blocks_have_no_colour_bar_and_labels_start_near_the_edge() {
    let ctx = egui::Context::default();
    theme::apply(&ctx);
    for kind in [Selection::Slice(1), Selection::Zoom(1), Selection::Mask(1), Selection::Layout(1), Selection::VoiceOver(1)] {
        let output = crate::app::test_frame(&ctx, Default::default(), |ui| {
            let rect = Rect::from_min_size(pos2(10., 10.), vec2(200., TRACK_H));
            paint_block(ui, rect, colors(kind, true).unwrap(), false, false, "Label", 1., None);
        });
        assert!(!output.shapes.iter().any(|s| matches!(&s.shape, egui::Shape::Rect(r) if r.rect.width() < 8.)),
            "{kind:?} still paints a bar");
        let label = output.shapes.iter().find_map(|s| match &s.shape {
            egui::Shape::Text(t) if t.galley.text() == "Label" => Some(t.pos.x),
            _ => None,
        }).unwrap();
        assert!((label - (10. + LABEL_INSET)).abs() < 0.01, "{kind:?}: label at {label}");
    }
}

#[test]
fn speech_chips_match_the_standard_track_row() {
    let row = Rect::from_min_size(pos2(20., 40.), vec2(200., SPEECH_H));
    let chip = speech_chip_rect(row, 24., 80.);
    assert_eq!(SPEECH_H, TRACK_H);
    assert_eq!(chip.height(), TRACK_H - 2.);
    assert_eq!(chip.top(), row.top() + 1.);
    assert_eq!(chip.bottom(), row.bottom() - 1.);
}

#[test]
fn ruler_inset_leaves_clearance() {
    let ruler = Rect::from_min_size(pos2(0., 10.), vec2(200., RULER_H));
    let label_bottom = ruler.top() + RULER_TOP_INSET + LABEL_H;
    let first_track_top = ruler.bottom() + 2.;
    assert!(PIN_H < RULER_TOP_INSET);
    assert!(label_bottom < ruler.top() + DOT_Y - 2.);
    assert_eq!(first_track_top - (ruler.top() + DOT_Y + 2.), theme::DETAIL_GAP);
    assert!(RULER_GAP + first_track_top - ruler.top() <= 42.);
    assert!(ruler.bottom() + 1. - 2.4 * 13. >= ruler.top());
    assert_eq!(ruler_time(70), "1:10");
}

#[test]
fn visible_cut_markers_do_not_depend_on_offscreen_neighbors() {
    use crate::project::model::Slice;
    use egui::scroll_area::State as ScrollState;

    let dir = std::env::temp_dir().join(format!("glide-ruler-scroll-{}", std::process::id()));
    let path = dir.join("Scroll.glide");
    crate::synth::write_package(&path, 4., 160, 90).unwrap();
    let mut ed = Editor::open(&path, crate::render::Gpu::headless().unwrap()).unwrap();
    ed.edit(|p| {
        p.timeline.slices = [
            Slice { id: 1, start: 0., end: 500., ..Default::default() },
            Slice { id: 2, start: 1000., end: 1270., ..Default::default() },
            Slice { id: 3, start: 2000., end: 4000., ..Default::default() },
        ].into();
    });
    assert_eq!(ed.duration(), 2770.);
    ed.px_per_sec = 100.;
    let ctx = egui::Context::default();
    theme::apply(&ctx);
    let offscreen_x = GUTTER - 14.;
    let visible_x = GUTTER + 13.;
    let output = crate::app::test_frame(&ctx, egui::RawInput {
        screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(GUTTER + 160., 360.))),
        ..Default::default()
    }, |panel| {
        // Put the first cut just outside the viewport and the second fully
        // visible 27 points later, whatever width the icon gutter uses.
        let id = panel.id()
            .with(egui::IdSalt::new("child"))
            .with(egui::IdSalt::new("timeline-scroll"));
        let mut scroll = ScrollState::load(panel.ctx(), id).unwrap_or_default();
        scroll.offset.x = 64.;
        scroll.store(panel.ctx(), id);
        ui(panel, &mut ed);
    });
    let marker_at = |x: f32| output.shapes.iter().any(|shape| matches!(&shape.shape,
        egui::Shape::Circle(circle) if circle.radius == 13. && (circle.center.x - x).abs() < 0.01
    ));
    let markers: Vec<_> = output.shapes.iter().filter_map(|shape| match &shape.shape {
        egui::Shape::Circle(circle) if circle.radius == 13. => Some(circle.center),
        _ => None,
    }).collect();
    assert!(!marker_at(offscreen_x), "the off-screen marker should not be painted: {markers:?}");
    assert!(marker_at(visible_x), "an off-screen cut hid the nearby visible cut marker: {markers:?}");
    drop(ed);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn clamp_or_never_panics() {
    assert_eq!(super::clamp_or(5.0, 0.0, 3.0, 9.0), 3.0);
    assert_eq!(super::clamp_or(5.0, 4.0, 3.0, 9.0), 9.0);
}

#[test]
fn resize_measures_the_grab_offset_in_playback_time() {
    use crate::project::model::Slice;
    let map = crate::engine::timemap::TimeMap::new(&[
        Slice { end: 1000., ..Default::default() },
        Slice { start: 2000., end: 5000., speed: 2., ..Default::default() },
    ], 5000.);
    let resize = |pb| dragged_range(&map, Part::Right, (0., 2040.), 990., pb, 300., 5000.);
    assert_eq!(resize(990.), (0., 2040.));
    assert_eq!(resize(1005.), (0., 2070.));
    assert_eq!(resize(950.), (0., 980.));
    assert_eq!(resize(0.), (0., 300.));
    let short = Rect::from_min_size(egui::Pos2::ZERO, vec2(6., 20.));
    assert!(hit_part(short, 5.) == Part::Right);
    assert!(hit_part(short, 1.) == Part::Left);
}

#[test]
fn voiceover_drag_uses_playback_time_across_cuts_and_speed_changes() {
    use crate::engine::timemap::TimeMap;
    use crate::project::model::{Slice, VoiceOver};

    let slices = [
        Slice { start: 0.0, end: 1000.0, ..Default::default() },
        Slice { start: 2000.0, end: 5000.0, ..Default::default() },
    ];
    let map = TimeMap::new(&slices, 5000.0);
    assert_eq!(map.duration(), 4000.0);
    let mut voice = VoiceOver { start: 500.0, duration: 500.0, ..Default::default() };
    super::move_voiceover(&map, &mut voice, 600.0, 500.0, 1600.0);
    assert_eq!(voice.start, 2500.0);
    assert_eq!(map.to_playback_nearest(voice.start), 1500.0);
    super::move_voiceover(&map, &mut voice, 600.0, 500.0, 9000.0);
    assert_eq!(map.to_playback_nearest(voice.start), 3500.0);
    assert!(map.to_playback_nearest(voice.start) + voice.playback_ms() <= map.duration());
    super::move_voiceover(&map, &mut voice, 9000.0, 500.0, 9000.0);
    assert_eq!(voice.start, 500.0, "an out-of-range grab must not jump");

    let slices = [
        Slice { start: 0.0, end: 1000.0, speed: 2.0, ..Default::default() },
        Slice { start: 1000.0, end: 5000.0, ..Default::default() },
    ];
    let map = TimeMap::new(&slices, 5000.0);
    let mut voice = VoiceOver { start: 500.0, duration: 400.0, ..Default::default() };
    super::move_voiceover(&map, &mut voice, 300.0, 250.0, 800.0);
    assert_eq!(voice.start, 1250.0);
    assert_eq!(map.to_playback_nearest(voice.start), 750.0);
}

#[test]
fn overlapping_ranges_get_separate_lanes() {
    assert_eq!(super::lanes(&[(0.0, 5.0), (1.0, 2.0), (5.0, 6.0), (1.5, 7.0)]), vec![0, 1, 0, 2]);
}

#[test]
fn dense_speech_targets_stay_disjoint_and_reachable_at_both_edges() {
    let row = Rect::from_min_size(pos2(40., 0.), vec2(300., TRACK_H));
    for marks in [vec![40., 40., 42., 100., 338., 340., 340.], vec![340.; 100]] {
        let cells = speech_cells(row, &marks);
        assert_eq!(cells.len(), marks.len());
        assert!(cells.iter().all(|c| c.is_positive() && row.contains_rect(*c)));
        assert!(cells.windows(2).all(|w| w[0].right() <= w[1].left()));
    }
}

fn burst_peaks(from_ms: f64, to_ms: f64) -> Peaks {
    let rate = RATE as usize;
    Peaks::build(&(0..2 * rate)
        .map(|i| {
            let ms = i as f64 * 1000.0 / rate as f64;
            let v = if (from_ms..to_ms).contains(&ms) { 0.5 * (std::f64::consts::TAU * 440.0 * i as f64 / rate as f64).sin() as f32 } else { 0.0 };
            [-v, v]
        })
        .collect::<Vec<_>>())
}

fn link(src: (f64, f64), pb: (f64, f64), speed: f64) -> Link {
    Link { pb_start: pb.0, pb_end: pb.1, src_start: src.0, src_end: src.1, speed, slice: 0 }
}

/// The first and last timeline column with a bar, within a column: a
/// column's last window can hold a third of a millisecond of its neighbour.
fn audible(peaks: &Peaks, link: Link, px_per_ms: f32) -> (i32, i32) {
    let audible = |x: i32| wave_column(peaks, link, 0., px_per_ms, x as f32)[1] > 0.1;
    let first = (0..2000).find(|&x| audible(x)).unwrap();
    let last = (first..2000).rev().find(|&x| audible(x)).unwrap();
    (first, last)
}

fn assert_audible(peaks: &Peaks, link: Link, px_per_ms: f32, expected: (i32, i32)) {
    let (first, last) = audible(peaks, link, px_per_ms);
    assert!((first - expected.0).abs() <= 1 && (last - expected.1).abs() <= 1,
        "bars from {first} to {last} at {px_per_ms} points per ms, not {} to {}", expected.0, expected.1);
}

#[test]
fn waveform_columns_follow_the_slices_timing_and_speed() {
    // Sound from 1.0 to 1.5 s of the recording.
    // Sound from 1.0 to 1.5 s of the recording.
    let peaks = burst_peaks(1000.0, 1500.0);
    // Whole recording at 200 points per second.
    assert_audible(&peaks, link((0.0, 2000.0), (0.0, 2000.0), 1.0), 0.2, (200, 299));
    assert_audible(&peaks, link((0.0, 2000.0), (0.0, 1333.0), 1.5), 0.2, (133, 199));
    assert_audible(&peaks, link((0.0, 2000.0), (0.0, 1000.0), 2.0), 0.2, (100, 149));
    assert_audible(&peaks, link((0.0, 2000.0), (0.0, 4000.0), 0.5), 0.2, (400, 599));
    // A cut before the slice moves its sound earlier; the speed then squeezes it.
    assert_audible(&peaks, link((1000.0, 2000.0), (500.0, 1000.0), 2.0), 0.2, (100, 149));
    assert_audible(&peaks, link((1000.0, 2000.0), (500.0, 1166.0), 1.5), 0.2, (100, 166));
    // Zoomed out to 40 points per second: each column plays 25 ms.
    assert_audible(&peaks, link((0.0, 2000.0), (0.0, 2000.0), 1.0), 0.04, (40, 59));
}

/// The waveform bars painted in `output`, as (x, top, bottom).
fn bars(output: &egui::FullOutput, tint: Color32) -> Vec<(f32, f32, f32)> {
    output.shapes.iter().filter_map(|shape| match &shape.shape {
        egui::Shape::Mesh(mesh) if mesh.vertices.len() >= 4 && mesh.vertices[0].color == tint => {
            Some(mesh.vertices.chunks(4).map(|v| (v[0].pos.x, v[0].pos.y, v[2].pos.y)).collect::<Vec<_>>())
        }
        _ => None,
    }).flatten().collect()
}

#[test]
fn clip_blocks_show_the_waveform_where_the_sound_is_and_still_split() {
    use crate::project::recording::AudioTrack;
    use egui::{Event, PointerButton, RawInput};
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("Wave.glide");
    crate::synth::write_package(&path, 2., 640, 400).unwrap();
    let pkg = crate::project::Package::new(&path);
    let rate = RATE as usize;
    crate::app::player::write_wav(&pkg.rec("system.wav"), &(0..2 * rate)
        .map(|i| {
            let ms = i as f64 * 1000.0 / rate as f64;
            let v = if (1000.0..1500.0).contains(&ms) { 0.5 * (std::f64::consts::TAU * 440.0 * i as f64 / rate as f64).sin() as f32 } else { 0.0 };
            [-v, v]
        })
        .collect::<Vec<_>>())
        .unwrap();
    let (_, mut rec) = pkg.load().unwrap();
    rec.meta.system_audio = Some(AudioTrack { file: "system.wav".into(), track: 0 });
    crate::project::write_json(&pkg.rec("meta.json"), &rec.meta).unwrap();
    let mut ed = Editor::open(&path, crate::render::Gpu::headless().unwrap()).unwrap();
    let started = std::time::Instant::now();
    while ed.waveform.lock().unwrap().is_none() {
        assert!(started.elapsed() < std::time::Duration::from_secs(20), "the waveform wasn't measured");
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let ctx = egui::Context::default();
    theme::apply(&ctx);
    let render = |ed: &mut Editor, events| crate::app::test_frame(&ctx, RawInput {
        screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(720., 360.))),
        events, ..Default::default()
    }, |panel| ui(panel, ed));
    // Test frames render in light mode.
    let (_, stripe, _) = colors(Selection::Slice(1), false).unwrap();
    let stripe = Color32::from_rgb((stripe >> 16) as u8, (stripe >> 8) as u8, stripe as u8);
    let tint = theme::blend(Color32::from_rgb(0xff, 0xf0, 0xcb), stripe.gamma_multiply(0.55));
    let bar_xs = |ed: &mut Editor| bars(&render(ed, vec![]), tint).into_iter().map(|b| b.0 - GUTTER).collect::<Vec<f32>>();

    // 200 points per second: the sound from 1.0 to 1.5 s of the recording is
    // heard 200..300 points along the timeline.
    ed.px_per_sec = 200.;
    let bars = bars(&render(&mut ed, vec![]), tint);
    let xs: Vec<f32> = bars.iter().map(|b| b.0 - GUTTER).collect();
    assert!((xs[0] - 200.).abs() <= 1. && (xs[xs.len() - 1] - 299.).abs() <= 1., "bars from {} to {}", xs[0], xs[xs.len() - 1]);
    let (band_top, band_bottom) = (RULER_H + 2. + LABEL_BAND, RULER_H + 2. + TRACK_H - WAVE_INSET);
    for (_, top, bottom) in &bars {
        assert!(top >= &band_top && bottom <= &band_bottom, "a bar leaves the block's waveform band: {top}..{bottom}");
    }
    assert!(bars.windows(2).all(|w| w[1].0 - w[0].0 == 1.0), "one bar per point");

    // Zoomed in half as far again, the same sound is half as wide again.
    ed.px_per_sec = 300.;
    let zoomed = bar_xs(&mut ed);
    assert!((zoomed[0] - 300.).abs() <= 1. && (zoomed[zoomed.len() - 1] - 449.).abs() <= 1., "{zoomed:?}");
    assert!((150..=152).contains(&zoomed.len()), "{} bars", zoomed.len());

    // At 2x the slice plays the sound in half the time, half as far along.
    ed.px_per_sec = 200.;
    ed.edit(|p| p.timeline.slices[0].speed = 2.);
    let sped = bar_xs(&mut ed);
    assert!((sped[0] - 100.).abs() <= 1. && (sped[sped.len() - 1] - 149.).abs() <= 1., "{sped:?}");

    // The second slice is 120 ms: 24 points, too narrow for a waveform.
    // Its sound is only shown by the slice after it.
    ed.edit(|p| {
        p.timeline.slices = [
            crate::project::model::Slice { id: 1, start: 0.0, end: 200.0, ..Default::default() },
            crate::project::model::Slice { id: 2, start: 1000.0, end: 1120.0, ..Default::default() },
            crate::project::model::Slice { id: 3, start: 1120.0, end: 2000.0, ..Default::default() },
        ].into();
    });
    let narrow = bar_xs(&mut ed);
    assert!(narrow[0] >= 66., "no bars over the 24-point slice: {narrow:?}");

    // Clicking the waveform selects the clip, and the track still splits at the playhead.
    let click = |pos, pressed| Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
    let on_wave = pos2(GUTTER + 150., RULER_H + 2. + LABEL_BAND + 8.);
    render(&mut ed, vec![Event::PointerMoved(on_wave), click(on_wave, true)]);
    render(&mut ed, vec![click(on_wave, false)]);
    assert_eq!(ed.selection, Selection::Slice(3), "clicking the waveform selects the clip");
    assert_eq!(ed.playhead, 750.);
    ed.seek(700.);
    ed.split();
    assert_eq!(ed.project.timeline.slices.len(), 4, "the track still splits at the playhead");
    assert_eq!(ed.project.timeline.slices[2].end, 1500.);
    assert!(ed.split_pair.is_some());
}
