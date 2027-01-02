use super::*;

/// The modal's content width.
const WIDTH: f32 = crate::app::widgets::modal::CONTENT_W;

#[test]
fn encoder_controls_are_only_shown_for_h264_and_hevc() {
    let mut settings = ExportSettings::default();
    assert!(shows_encoder_controls(&settings));
    settings.codec = Codec::Hevc;
    assert!(shows_encoder_controls(&settings));
    settings.codec = Codec::Prores;
    assert!(!shows_encoder_controls(&settings));
}

#[test]
fn field_pairs_keep_their_ratio_and_alignment() {
    let ctx = egui::Context::default();
    theme::apply(&ctx);
    let mut settings = ExportSettings::default();
    let output = crate::app::test_frame(&ctx,
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(WIDTH, 200.0))),
            ..Default::default()
        },
        |ui| {
            ui.spacing_mut().item_spacing = vec2(theme::GROUP_GAP, theme::GROUP_GAP);
            field_pair(ui, &mut settings, Field::Resolution, Field::FrameRate);
            field_pair(ui, &mut settings, Field::Codec, Field::Quality);
        },
    );
    let position = |label: &str| {
        output
            .shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                egui::Shape::Text(text) if text.galley.text() == label => Some(text.pos),
                _ => None,
            })
            .unwrap_or_else(|| panic!("missing {label}"))
    };
    let codec = position("Codec");
    let resolution = position("Resolution");
    let rate = position("Frame rate");
    let quality = position("Quality");
    assert_eq!(rate.y, resolution.y);
    assert_eq!(codec.y, quality.y);
    assert_eq!(codec.x, resolution.x);
    assert_eq!(rate.x, quality.x);
    assert_eq!(codec.y - rate.y, FIELD_H + theme::GROUP_GAP);
    assert_eq!(rate.x - resolution.x, (WIDTH + theme::GROUP_GAP) / 2.0);
}

#[test]
fn invalid_h264_is_explicit_and_cannot_start_a_job() {
    let dir = std::env::temp_dir().join(format!("glide-export-codec-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("Large.glide");
    crate::synth::write_package(&path, 1.0, 5120, 2880).unwrap();
    let gpu = crate::render::Gpu::headless().unwrap();
    let mut ed = Editor::open(&path, gpu).unwrap();
    assert_eq!(codec_error(&ed, &ed.project.export), Some(CODEC_ERROR));
    let before = ed.project.export;
    ed.start_export();
    assert!(ed.export.running.is_none());
    assert_eq!(ed.status.as_deref(), Some(CODEC_ERROR));
    assert_eq!(ed.project.export, before);

    ed.project.export.codec = Codec::Hevc;
    assert_eq!(codec_error(&ed, &ed.project.export), None);
    ed.project.export.codec = Codec::H264;
    ed.project.export.height = 720;
    assert_eq!(codec_error(&ed, &ed.project.export), None);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn export_states_render_and_only_idle_dialogs_dismiss() {
    let dir = std::env::temp_dir().join(format!("glide-export-dialog-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("Dialog.glide");
    crate::synth::write_package(&path, 1.0, 1280, 800).unwrap();
    let gpu = crate::render::Gpu::headless().unwrap();
    let mut ed = Editor::open(&path, gpu).unwrap();
    let ctx = egui::Context::default();
    theme::apply(&ctx);
    let frame = |ed: &mut Editor, events| {
        crate::app::test_frame(&ctx,
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(1320.0, 840.0))),
                events,
                ..Default::default()
            },
            |ui| show(ui.ctx(), ed),
        )
    };
    for state in ["settings", "fit", "prores", "progress", "done", "error"] {
        ed.project.export = ExportSettings::default();
        ed.preview_export(state);
        let path = crate::export::default_output(&path, &ed.project.export);
        assert_eq!(format_name(&ed.project.export), path.extension().unwrap().to_string_lossy().to_uppercase());
        frame(&mut ed, vec![]);
        let output = frame(&mut ed, vec![]);
        if matches!(state, "settings" | "done" | "error") {
            let label = match state { "done" => "Done", "error" => "Close", _ => "Cancel" };
            let pos = output.shapes.iter().find_map(|shape| match &shape.shape {
                egui::Shape::Text(text) if text.galley.text() == label => Some(text.pos + text.galley.size() / 2.0),
                _ => None,
            }).unwrap();
            for pressed in [true, false] {
                frame(&mut ed, vec![egui::Event::PointerMoved(pos), egui::Event::PointerButton {
                    pos, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE,
                }]);
            }
        } else {
            frame(&mut ed, vec![egui::Event::Key {
                key: egui::Key::Escape, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::NONE,
            }]);
        }
        assert_eq!(ed.export.open, state == "progress", "{state}");
        assert!(ed.export.result.is_none());
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn long_notes_wrap_anywhere_and_keep_the_warning_on_the_first_line() {
    let ctx = egui::Context::default();
    theme::apply(&ctx);
    let error = "encoder-failure-".repeat(40);
    let output = crate::app::test_frame(&ctx, egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(240.0, 500.0))),
        ..Default::default()
    }, |ui| note(ui, &error));
    let text = output.shapes.iter().find_map(|shape| match &shape.shape {
        egui::Shape::Text(text) if text.galley.text() == error => Some(text),
        _ => None,
    }).expect("long export error");
    assert!(text.galley.job.wrap.break_anywhere);
    assert!(text.galley.rows.len() > 1);
    assert_eq!(text.galley.job.sections[0].format.line_height, Some(theme::TypeRole::Caption.line_height()));
    assert!(text.galley.size().x <= 240.0 - 16.0 - theme::ROW_GAP + 0.01);
    let icon_id = ctx.data(|data| data.get_temp::<egui::TextureHandle>(
        egui::Id::new(("chunk-icon", Icon::TriangleExclamation.slug())),
    )).expect("warning texture").id();
    let icon = output.shapes.iter().find_map(|shape| match &shape.shape {
        egui::Shape::Mesh(mesh) if mesh.texture_id == icon_id => Some(mesh.calc_bounds()),
        _ => None,
    }).expect("warning icon");
    assert!((icon.center().y - text.pos.y - 8.0).abs() < 0.01, "warning was not top-aligned");
}

#[test]
fn long_export_errors_scroll_without_moving_the_footer() {
    let dir = std::env::temp_dir().join(format!("glide-export-long-error-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let path = dir.join("Long error.glide");
    crate::synth::write_package(&path, 1.0, 1280, 800).unwrap();
    let mut ed = Editor::open(&path, crate::render::Gpu::headless().unwrap()).unwrap();
    let error = "export-error-".repeat(600);
    ed.export.open = true;
    ed.export.result = Some(Err(error.clone()));
    let ctx = egui::Context::default();
    theme::apply(&ctx);
    let frame = |ed: &mut Editor, events| {
        crate::app::test_frame(&ctx, egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(1320.0, 320.0))),
            events,
            ..Default::default()
        }, |ui| show(ui.ctx(), ed))
    };
    let position = |output: &egui::FullOutput, label: &str| {
        output.shapes.iter().find_map(|shape| match &shape.shape {
            egui::Shape::Text(text) if text.galley.text() == label => Some(text.pos),
            _ => None,
        }).unwrap_or_else(|| panic!("missing {label}"))
    };
    // A new dialog takes one laid-out frame to settle at its final position.
    frame(&mut ed, vec![]);
    frame(&mut ed, vec![]);
    let before = frame(&mut ed, vec![]);
    let error_before = position(&before, &error);
    let close_before = position(&before, "Close");
    assert!(close_before.y >= 0.0 && close_before.y <= 320.0, "footer was pushed off screen");
    frame(&mut ed, vec![
        egui::Event::PointerMoved(error_before + vec2(12.0, 12.0)),
        egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: vec2(0.0, -120.0),
            phase: egui::TouchPhase::Move,
            modifiers: egui::Modifiers::NONE,
        },
    ]);
    let after = frame(&mut ed, vec![]);
    assert!(position(&after, &error).y < error_before.y - 1.0, "error content did not scroll");
    assert!((position(&after, "Close").y - close_before.y).abs() < 0.01, "footer moved with the error content");
    drop(ed);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn enter_runs_the_primary_action_of_each_export_state() {
    let dir = std::env::temp_dir().join(format!("glide-export-enter-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("Enter.glide");
    // Too large for H.264, so Export and Retry explain the codec instead of starting a job.
    crate::synth::write_package(&path, 1.0, 5120, 2880).unwrap();
    let gpu = crate::render::Gpu::headless().unwrap();
    let mut ed = Editor::open(&path, gpu).unwrap();
    let ctx = egui::Context::default();
    theme::apply(&ctx);
    let frame = |ed: &mut Editor, events| {
        crate::app::test_frame(&ctx,
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(1320.0, 840.0))),
                events,
                ..Default::default()
            },
            |ui| show(ui.ctx(), ed),
        )
    };
    let enter = || {
        let key = |pressed| egui::Event::Key {
            key: egui::Key::Enter, physical_key: None, pressed, repeat: false, modifiers: egui::Modifiers::NONE,
        };
        vec![key(true), key(false)]
    };
    let settle = |ed: &mut Editor, state: &str| {
        ed.preview_export(state);
        frame(ed, vec![]);
        frame(ed, vec![]);
    };

    settle(&mut ed, "settings");
    frame(&mut ed, enter());
    assert!(ed.export.open && ed.export.running.is_none(), "Enter can't start a job the codec refuses");

    settle(&mut ed, "error");
    frame(&mut ed, enter());
    assert_eq!(ed.status.as_deref(), Some(CODEC_ERROR), "Enter should retry, which explains the codec");
    assert!(ed.export.open && ed.export.running.is_none());

    settle(&mut ed, "done");
    frame(&mut ed, enter());
    assert!(!ed.export.open && ed.export.result.is_none(), "Enter is Done once the export succeeded");

    settle(&mut ed, "progress");
    frame(&mut ed, enter());
    let run = ed.export.running.as_ref().unwrap();
    assert!(!run.cancel.load(Ordering::Relaxed) && ed.export.open, "a running export has no primary action for Enter");
    drop(ed);
    let _ = std::fs::remove_dir_all(&dir);
}
