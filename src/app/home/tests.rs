use super::*;
use super::script::{BADGE_TEXT, PACE_BADGE, PAUSE_BADGE};

#[test]
fn area_inputs_respect_the_display_and_recording_minimum() {
    let mut area = [300., 100., 1280., 720.];
    fit_area(&mut area, 1440., 800.);
    assert_eq!(area, [160., 80., 1280., 720.]);
    area = [0., 0., 0., 1080.];
    fit_area(&mut area, 1440., 800.);
    assert_eq!(area, [0., 0., 8., 800.]);
}

#[test]
fn camera_drag_preserves_position_on_an_axis_without_room() {
    use crate::{engine::geom::v2, project::model::CameraStyle};
    let frame = egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(960., 540.));
    for (width, height, delta) in [(2., 1., vec2(0., 20.)), (1., 2., vec2(20., 0.))] {
        let ctx = egui::Context::default();
        let mut style = CameraStyle { size: 0.65, width, height, position: v2(0.65, 0.55), ..Default::default() };
        let start = bubble_rect(&style, frame, frame.size()).center();
        let end = start + delta;
        let button = |pos, pressed| egui::Event::PointerButton {
            pos, pressed, button: egui::PointerButton::Primary, modifiers: Default::default(),
        };
        for events in [vec![], vec![egui::Event::PointerMoved(start)], vec![button(start, true)],
            vec![egui::Event::PointerMoved(end)], vec![button(end, false)]] {
            let _ = crate::app::test_frame(&ctx, egui::RawInput { screen_rect: Some(frame), events, ..Default::default() }, |ui| {
                camera_bubble(ui, &mut style, frame, egui::TextureId::User(1), frame.size());
            });
        }
        assert!((bubble_rect(&style, frame, frame.size()).center() - end).length() < 0.01);
        if width == 2. { assert_eq!(style.position.x, 0.65); } else { assert_eq!(style.position.y, 0.55); }
    }
}

#[test]
fn thick_camera_border_leaves_finite_texture_coordinates() {
    let frame = egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(960., 540.));
    let mut style = crate::project::model::CameraStyle { size: 0.1, height: 0.25, border: 20., ..Default::default() };
    let tex = egui::TextureId::User(1);
    let output = crate::app::test_frame(&egui::Context::default(), egui::RawInput {
        screen_rect: Some(frame), ..Default::default()
    }, |ui| {
        camera_bubble(ui, &mut style, frame, tex, frame.size());
    });
    let mesh = output.shapes.iter().find_map(|s| match &s.shape {
        egui::Shape::Mesh(m) if m.texture_id == tex => Some(m),
        _ => None,
    }).expect("camera mesh");
    assert!(mesh.vertices.iter().all(|v| v.uv.is_finite()));
}

#[test]
fn camera_preview_shadow_uses_design_pixels() {
    let shadow = preview_shadow(crate::project::model::Shadow {
        intensity: 0.75,
        angle: 0.0,
        distance: 25.0,
        blur: 20.0,
    }, 540.0);
    assert_eq!(shadow.offset, [13, 0]);
    assert_eq!(shadow.blur, 10);
    assert_eq!(shadow.color.a(), 115);
}

#[test]
fn camera_preview_uses_rounded_dimension_multipliers() {
    let frame = egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(960.0, 540.0));
    let cam = vec2(1920.0, 1080.0);
    let plain = crate::project::model::CameraStyle { position: crate::engine::geom::v2(0.0, 0.0), ..Default::default() };
    let base = bubble_rect(&plain, frame, cam);
    let scaled = crate::project::model::CameraStyle { width: 1.5, height: 0.75, ..plain };
    let r = bubble_rect(&scaled, frame, cam);
    assert!((r.width() - base.width() * 1.5).abs() < 0.01);
    assert!((r.height() - base.height() * 0.75).abs() < 0.01);
}

#[test]
fn rehearsal_can_open_and_close_without_enabling_recording_overlay() {
    let ctx = egui::Context::default();
    theme::apply(&ctx);
    let mut tp = TeleprompterSettings::default();
    let mut render = |events| {
        let mut action = Action::None;
        let out = crate::app::test_frame(&ctx, egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(280., 800.))),
            events,
            ..Default::default()
        }, |ui| action = script_settings(ui, &mut tp));
        (text_shapes(&out), action)
    };
    for open in [false, true] {
        let title = "Show teleprompter preview";
        ctx.data_mut(|d| d.insert_temp(preview_id(), open));
        let (texts, _) = render(vec![]);
        let label = texts.iter().find(|t| t.0 == title).unwrap();
        let pos = label.1 + label.2 / 2.;
        let button = |pressed| egui::Event::PointerButton {
            pos, pressed, button: egui::PointerButton::Primary, modifiers: egui::Modifiers::NONE,
        };
        render(vec![egui::Event::PointerMoved(pos), button(true)]);
        let action = render(vec![button(false)]).1;
        assert!(matches!((open, action), (false, Action::PreviewPrompter) | (true, Action::ClosePreview)));
    }
    assert_eq!(tp, TeleprompterSettings::default());
}

#[test]
fn script_panel_keeps_long_scripts_and_saved_values_in_both_modes() {
    let ctx = egui::Context::default();
    theme::install_fonts(&ctx);
    theme::apply(&ctx);
    for auto_scroll in [true, false] {
        let mut tp = TeleprompterSettings { auto_scroll, script: "A long script. ".repeat(200), ..Default::default() };
        let before = tp.clone();
        for offset in [0., 200.] {
            let output = crate::app::test_frame(&ctx, egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(280., 800.))),
                ..Default::default()
            }, |ui| {
                egui::ScrollArea::vertical().vertical_scroll_offset(offset).show(ui, |ui| {
                    assert!(matches!(script_settings(ui, &mut tp), Action::None));
                    assert!(ui.min_rect().width() <= 281.);
                });
            });
            let has = |label: &str| output.shapes.iter().any(|s| matches!(&s.shape, egui::Shape::Text(t) if t.galley.text() == label));
            assert!(has("Speed"));
            if offset > 0. {
                assert!(has("Position") && has("Opacity"));
            }
        }
        assert_eq!(tp, before);
    }
}

#[test]
fn capture_strip_controls_work_at_minimum_window_width() {
    let ctx = egui::Context::default();
    theme::install_fonts(&ctx);
    theme::apply(&ctx);
    let width = 980. - theme::PANEL_W - crate::app::rail::WIDTH;
    let mut settings = Settings { mic: false, system_audio: false, countdown: false, ..Default::default() };
    let render = |s: &mut Settings, events| {
        let mut action = Action::None;
        let output = crate::app::test_frame(&ctx, egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(width, 80.))),
            events, ..Default::default()
        }, |ui| {
            action = capture_strip(ui, s, &Devices::default(), &LiveView::default());
            assert!(ui.min_rect().width() <= width);
        });
        if s.source == SourceKind::Display {
            let record = output.shapes.iter().find_map(|shape| match &shape.shape {
                egui::Shape::Text(text) if text.galley.text().trim() == "Record display" => Some(text),
                _ => None,
            }).expect("bottom record label");
            assert_eq!(record.galley.job.sections[0].format.font_id.family, theme::TypeRole::PrimaryButton.font().family);
        }
        action
    };
    let click = |s: &mut Settings, x| {
        let pos = egui::pos2(x, 40.);
        let button = |pressed| egui::Event::PointerButton {
            pos, pressed, button: egui::PointerButton::Primary, modifiers: egui::Modifiers::NONE,
        };
        render(s, vec![]);
        render(s, vec![egui::Event::PointerMoved(pos), button(true)]);
        render(s, vec![button(false)])
    };
    for x in [125., 261., 376.] {
        assert!(matches!(click(&mut settings, x), Action::SaveSettings));
    }
    assert!(settings.mic && settings.system_audio && settings.countdown);
    for source in [SourceKind::Display, SourceKind::Window, SourceKind::Area, SourceKind::Device] {
        settings.source = source;
        assert!(matches!(click(&mut settings, 512.), Action::Record));
    }
}

fn win(id: u32, label: &str) -> WindowEntry {
    WindowEntry { id, label: label.into(), size: (800.0, 600.0), display: (1440.0, 900.0) }
}

#[test]
fn record_split_control_records_and_opens_its_menu() {
    fn render(ctx: &egui::Context, chrome: &mut Chrome, events: Vec<egui::Event>) -> (egui::FullOutput, Action) {
        let output = crate::app::test_frame(ctx, egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(600.0, 600.0))),
            events,
            ..Default::default()
        }, |ui| chrome.record_controls(ui));
        (output, std::mem::replace(&mut chrome.action, Action::None))
    }
    fn click(ctx: &egui::Context, chrome: &mut Chrome, pos: egui::Pos2) -> Action {
        let button = |pressed| egui::Event::PointerButton {
            pos,
            pressed,
            button: egui::PointerButton::Primary,
            modifiers: egui::Modifiers::NONE,
        };
        render(ctx, chrome, vec![egui::Event::PointerMoved(pos), button(true)]);
        render(ctx, chrome, vec![button(false)]).1
    }
    fn gesture(ctx: &egui::Context, chrome: &mut Chrome, press: egui::Pos2, release: egui::Pos2, after: Option<egui::Pos2>) -> Action {
        let button = |pos, pressed| egui::Event::PointerButton {
            pos,
            pressed,
            button: egui::PointerButton::Primary,
            modifiers: egui::Modifiers::NONE,
        };
        render(ctx, chrome, vec![egui::Event::PointerMoved(press), button(press, true)]);
        let mut events = vec![egui::Event::PointerMoved(release), button(release, false)];
        if let Some(pos) = after {
            events.push(egui::Event::PointerMoved(pos));
        }
        render(ctx, chrome, events).1
    }
    fn click_label(ctx: &egui::Context, chrome: &mut Chrome, label: &str) -> Action {
        let (output, _) = render(ctx, chrome, vec![]);
        let pos = text_shapes(&output).iter().find(|(text, ..)| text == label)
            .map(|(_, pos, size, ..)| *pos + *size / 2.0)
            .unwrap_or_else(|| panic!("missing {label}"));
        click(ctx, chrome, pos)
    }

    let ctx = egui::Context::default();
    theme::apply(&ctx);
    crate::app::disable_animations(&ctx);
    let mut settings = Settings::default();
    let mut devices = Devices::default();
    let mut thumbs = Thumbs::default();
    let mut chrome = Chrome { settings: &mut settings, devices: &mut devices, projects: &[], thumbs: &mut thumbs, action: Action::None };
    let mut main_w = 0.0;
    let _ = crate::app::test_frame(&ctx, egui::RawInput::default(), |ui| {
        main_w = chrome.record_width(ui) - theme::ROW_GAP - theme::TOOLBAR_BUTTON;
    });
    let (output, _) = render(&ctx, &mut chrome, vec![]);
    let record = output.shapes.iter().find_map(|shape| match &shape.shape {
        egui::Shape::Text(text) if text.galley.text() == "Record Display" => Some(text),
        _ => None,
    }).expect("toolbar record label");
    assert_eq!(record.galley.job.sections[0].format.font_id.family, theme::TypeRole::Button.font().family);
    assert_eq!(record.pos.x, 32.0);
    assert_eq!(main_w, record.galley.size().x + 40.0);
    assert!(matches!(click(&ctx, &mut chrome, egui::pos2(main_w / 2.0, 15.0)), Action::Record));
    assert!(!egui::Popup::is_id_open(&ctx, record_options_menu_id()), "Record main opened its options menu");
    for offset in [1.0, theme::ROW_GAP / 2.0, theme::ROW_GAP - 1.0] {
        let action = click(&ctx, &mut chrome, egui::pos2(main_w + offset, 15.0));
        assert!(matches!(action, Action::None),
            "the split gap triggered an action at {offset} pt");
        assert!(!egui::Popup::is_id_open(&ctx, record_options_menu_id()),
            "the split gap opened the options menu at {offset} pt");
    }
    for (press, release, after) in [
        (1.0, -0.5, None),
        (7.0, 8.5, None),
        (1.0, 1.0, Some(-0.5)),
        (7.0, 7.0, Some(8.5)),
    ] {
        let action = gesture(
            &ctx,
            &mut chrome,
            egui::pos2(main_w + press, 15.0),
            egui::pos2(main_w + release, 15.0),
            after.map(|offset| egui::pos2(main_w + offset, 15.0)),
        );
        assert!(matches!(action, Action::None),
            "gap gesture {press} -> {release} triggered an action");
        assert!(!egui::Popup::is_id_open(&ctx, record_options_menu_id()),
            "gap gesture {press} -> {release} opened the options menu");
    }

    let button = |pos, pressed| egui::Event::PointerButton {
        pos,
        pressed,
        button: egui::PointerButton::Primary,
        modifiers: egui::Modifiers::NONE,
    };
    let moved = |pos| egui::Event::PointerMoved(pos);
    // A gap release followed by a new main press must not reuse the new
    // press for the old release. The new press still works on its own.
    let gap = egui::pos2(main_w + 1.0, 15.0);
    let main_release = egui::pos2(main_w - 0.5, 15.0);
    let main_press = egui::pos2(main_w - 0.25, 15.0);
    let _ = render(&ctx, &mut chrome, vec![moved(gap), button(gap, true)]);
    let action = render(&ctx, &mut chrome, vec![
        moved(main_release), button(main_release, false),
        moved(main_press), button(main_press, true),
    ]).1;
    assert!(matches!(action, Action::None), "coalesced gap release triggered Record");
    let action = render(&ctx, &mut chrome, vec![moved(main_press), button(main_press, false)]).1;
    assert!(matches!(action, Action::Record), "the coalesced main press was lost");

    // The same pairing rule applies to the options chevron.
    let gap = egui::pos2(main_w + 7.0, 15.0);
    let menu_release = egui::pos2(main_w + 8.5, 15.0);
    let menu_press = egui::pos2(main_w + 8.75, 15.0);
    let _ = render(&ctx, &mut chrome, vec![moved(gap), button(gap, true)]);
    let action = render(&ctx, &mut chrome, vec![
        moved(menu_release), button(menu_release, false),
        moved(menu_press), button(menu_press, true),
    ]).1;
    assert!(matches!(action, Action::None), "coalesced gap release triggered an action");
    assert!(!egui::Popup::is_id_open(&ctx, record_options_menu_id()),
        "coalesced gap release opened the options menu");
    let _ = render(&ctx, &mut chrome, vec![moved(menu_press), button(menu_press, false)]);
    assert!(egui::Popup::is_id_open(&ctx, record_options_menu_id()),
        "the coalesced menu press was lost");
    egui::Popup::close_id(&ctx, record_options_menu_id());
    let _ = render(&ctx, &mut chrome, vec![]);

    // A rejected drag and a later gap gesture must not be combined into a
    // click merely because they share a frame.
    let main_press = egui::pos2(main_w - 20.0, 15.0);
    let main_drag = egui::pos2(main_w - 10.0, 15.0);
    let gap = egui::pos2(main_w + 1.0, 15.0);
    let main_release = egui::pos2(main_w - 0.5, 15.0);
    let _ = render(&ctx, &mut chrome, vec![moved(main_press), button(main_press, true)]);
    let action = render(&ctx, &mut chrome, vec![
        moved(main_drag), button(main_drag, false),
        moved(gap), button(gap, true),
        moved(main_release), button(main_release, false),
    ]).1;
    assert!(matches!(action, Action::None), "drag and gap gestures were combined into Record");

    let menu_press = egui::pos2(main_w + 20.0, 15.0);
    let menu_drag = egui::pos2(main_w + 30.0, 15.0);
    let gap = egui::pos2(main_w + 7.0, 15.0);
    let menu_release = egui::pos2(main_w + 8.5, 15.0);
    let _ = render(&ctx, &mut chrome, vec![moved(menu_press), button(menu_press, true)]);
    let action = render(&ctx, &mut chrome, vec![
        moved(menu_drag), button(menu_drag, false),
        moved(gap), button(gap, true),
        moved(menu_release), button(menu_release, false),
    ]).1;
    assert!(matches!(action, Action::None), "drag and gap gestures triggered an action");
    assert!(!egui::Popup::is_id_open(&ctx, record_options_menu_id()),
        "drag and gap gestures were combined into Record Options");

    // A valid release keeps working when a gap press follows it, and that
    // new gap press remains inert when its own release arrives.
    let main_press = egui::pos2(main_w - 1.0, 15.0);
    let main_release = egui::pos2(main_w - 0.5, 15.0);
    let gap = egui::pos2(main_w + 1.0, 15.0);
    let _ = render(&ctx, &mut chrome, vec![moved(main_press), button(main_press, true)]);
    let action = render(&ctx, &mut chrome, vec![
        moved(main_release), button(main_release, false),
        moved(gap), button(gap, true),
    ]).1;
    assert!(matches!(action, Action::Record), "a valid release was rejected by the next press");
    let action = render(&ctx, &mut chrome, vec![moved(gap), button(gap, false)]).1;
    assert!(matches!(action, Action::None), "the following gap release triggered Record");

    let menu_press = egui::pos2(main_w + 9.0, 15.0);
    let menu_release = egui::pos2(main_w + 8.5, 15.0);
    let gap = egui::pos2(main_w + 7.0, 15.0);
    let _ = render(&ctx, &mut chrome, vec![moved(menu_press), button(menu_press, true)]);
    let _ = render(&ctx, &mut chrome, vec![
        moved(menu_release), button(menu_release, false),
        moved(gap), button(gap, true),
    ]);
    assert!(egui::Popup::is_id_open(&ctx, record_options_menu_id()),
        "a valid menu release was rejected by the next press");
    let action = render(&ctx, &mut chrome, vec![moved(gap), button(gap, false)]).1;
    assert!(matches!(action, Action::None), "the following gap release triggered an action");
    egui::Popup::close_id(&ctx, record_options_menu_id());
    let _ = render(&ctx, &mut chrome, vec![]);

    click(&ctx, &mut chrome, egui::pos2(main_w + theme::ROW_GAP + 15.0, 15.0));

    let (hover_output, _) = render(&ctx, &mut chrome, vec![]);
    assert!(!text_shapes(&hover_output).iter().any(|text| text.0 == "Choose the source and capture options"),
        "Record Options tooltip covered its open menu");
    let (output, _) = render(&ctx, &mut chrome, vec![egui::Event::PointerMoved(egui::pos2(590.0, 590.0))]);
    let menu_button = egui::Rect::from_min_size(
        egui::pos2(main_w + theme::DETAIL_GAP, 0.0),
        vec2(theme::TOOLBAR_BUTTON + theme::DETAIL_GAP, theme::TOOLBAR_BUTTON),
    );
    assert!(output.shapes.iter().any(|shape| matches!(&shape.shape,
        egui::Shape::Rect(rect) if rect.rect == menu_button && rect.fill == theme::palette(false).pressed)),
        "Record Options lost its open-menu paint");
    let labels: Vec<_> = text_shapes(&output).into_iter().map(|(text, ..)| text).collect();
    for expected in ["Recording options", "Source", "Capture", "Recording setup…"] {
        assert!(labels.iter().any(|label| label == expected), "missing {expected}: {labels:?}");
    }
    let menu_rect = ctx.memory(|memory| memory.area_rect(record_options_menu_id())).expect("record menu area");
    assert!((menu_rect.width() - 280.0).abs() < 0.01, "menu width changed: {menu_rect:?}");

    assert!(matches!(click_label(&ctx, &mut chrome, "Window"), Action::SaveSettings));
    assert_eq!(chrome.settings.source, SourceKind::Window);
    let mic = chrome.settings.mic;
    assert!(matches!(click_label(&ctx, &mut chrome, "Microphone"), Action::SaveSettings));
    assert_ne!(chrome.settings.mic, mic);
    assert!(matches!(click_label(&ctx, &mut chrome, "Recording setup…"), Action::Back));

    let (output, _) = render(&ctx, &mut chrome, vec![]);
    let label = format!("Record {}", source_name(chrome.settings.source));
    let pos = text_shapes(&output).iter().find(|text| text.0 == label)
        .map(|(_, pos, size, ..)| *pos + *size / 2.0)
        .expect("record label before tooltip check");
    let record_tooltip = format!("{}  ({})", source_summary(&*chrome.settings, &*chrome.devices), chrome.settings.hotkeys.record_label());
    let hover = vec![egui::Event::PointerMoved(pos)];
    let _ = render(&ctx, &mut chrome, hover.clone());
    let (hover_output, _) = render(&ctx, &mut chrome, hover);
    assert!(text_shapes(&hover_output).iter().any(|text| text.0 == record_tooltip),
        "Record did not use the shared toolbar tooltip");
}

#[test]
fn record_split_preserves_non_pointer_clicks_beside_gap_pointer_events() {
    let ctx = egui::Context::default();
    theme::apply(&ctx);
    crate::app::disable_animations(&ctx);
    let mut settings = Settings::default();
    let mut devices = Devices::default();
    let mut thumbs = Thumbs::default();
    let mut chrome = Chrome { settings: &mut settings, devices: &mut devices, projects: &[], thumbs: &mut thumbs, action: Action::None };
    let mut main_w = 0.0;
    let _ = crate::app::test_frame(&ctx, egui::RawInput::default(), |ui| {
        main_w = chrome.record_width(ui) - theme::ROW_GAP - theme::TOOLBAR_BUTTON;
    });
    let mut render = |events| {
        let mut ids = (egui::Id::NULL, egui::Id::NULL);
        let _ = crate::app::test_frame(&ctx, egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(600.0, 600.0))),
            events,
            ..Default::default()
        }, |ui| {
            ids.0 = ui.id().with("record-main");
            ids.1 = ui.id().with("record-options");
            chrome.record_controls(ui);
        });
        (ids, std::mem::replace(&mut chrome.action, Action::None))
    };
    let ((main_id, menu_id), _) = render(vec![]);
    let button = |pos, pressed| egui::Event::PointerButton {
        pos,
        pressed,
        button: egui::PointerButton::Primary,
        modifiers: egui::Modifiers::NONE,
    };
    let moved = |pos| egui::Event::PointerMoved(pos);
    let accesskit = |id: egui::Id| egui::Event::AccessKitActionRequest(egui::accesskit::ActionRequest {
        action: egui::accesskit::Action::Click,
        target_tree: egui::accesskit::TreeId::ROOT,
        target_node: id.accesskit_id(),
        data: None,
    });

    let gap = egui::pos2(main_w + 1.0, 15.0);
    let main = egui::pos2(main_w - 0.5, 15.0);
    let _ = render(vec![moved(gap), button(gap, true)]);
    let (_, action) = render(vec![moved(main), button(main, false), accesskit(main_id)]);
    assert!(matches!(action, Action::Record),
        "AccessKit Record was suppressed by the gap pointer gesture");

    let gap = egui::pos2(main_w + 7.0, 15.0);
    let menu = egui::pos2(main_w + 8.5, 15.0);
    let _ = render(vec![moved(gap), button(gap, true)]);
    let (_, action) = render(vec![moved(menu), button(menu, false), accesskit(menu_id)]);
    assert!(matches!(action, Action::None));
    assert!(egui::Popup::is_id_open(&ctx, record_options_menu_id()),
        "AccessKit Record Options was suppressed by the gap pointer gesture");
    egui::Popup::close_id(&ctx, record_options_menu_id());
    let _ = render(vec![]);

    let enter = || egui::Event::Key {
        key: egui::Key::Enter,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    };
    let gap = egui::pos2(main_w + 1.0, 15.0);
    ctx.memory_mut(|memory| memory.request_focus(main_id));
    let (_, action) = render(vec![
        moved(gap), button(gap, true), moved(gap), button(gap, false), enter(),
    ]);
    assert!(matches!(action, Action::Record),
        "keyboard Record was suppressed by the gap target taking focus");

    let gap = egui::pos2(main_w + 7.0, 15.0);
    ctx.memory_mut(|memory| memory.request_focus(menu_id));
    let (_, action) = render(vec![
        moved(gap), button(gap, true), moved(gap), button(gap, false), enter(),
    ]);
    assert!(matches!(action, Action::None));
    assert!(egui::Popup::is_id_open(&ctx, record_options_menu_id()),
        "keyboard Record Options was suppressed by the gap target taking focus");
}

#[test]
fn editor_title_leaves_room_for_capture_and_editing() {
    let ctx = egui::Context::default();
    theme::apply(&ctx);
    let dir = std::env::temp_dir().join(format!("glide-toolbar-{}", std::process::id()));
    let path = dir.join("Toolbar.glide");
    crate::synth::write_package(&path, 1.0, 640, 400).unwrap();
    let mut editor = crate::app::editor::Editor::open(&path, crate::render::Gpu::headless().unwrap()).unwrap();
    editor.project.name = "Long recording name ".repeat(20);
    let mut settings = Settings { projects_dir: Some(dir.clone()), ..Default::default() };
    let mut devices = Devices::default();
    let mut thumbs = Thumbs::default();
    let mut chrome = Chrome { settings: &mut settings, devices: &mut devices, projects: &[], thumbs: &mut thumbs, action: Action::None };
    for (source, name) in source_options() {
        chrome.settings.source = source;
        for width in [980.0, 1320.0] {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(width, 640.0))),
                ..Default::default()
            };
            let out = crate::app::test_frame(&ctx, input, |ui| editor.toolbar(ui, &mut chrome));
            let texts = text_shapes(&out);
            let find = |label: &str| texts.iter().find(|t| t.0 == label).unwrap();
            let title = find(&editor.project.name);
            assert!(!texts.iter().any(|t| t.0 == "Recordings"));
            assert!(!texts.iter().any(|t| t.0 == "Presets"));
            let icon_rect = |icon: widgets::Icon| {
                let id = egui::Id::new(("chunk-icon", icon.slug()));
                let tex = ctx.data(|d| d.get_temp::<egui::TextureHandle>(id)).unwrap();
                out.shapes.iter().find_map(|s| match &s.shape {
                    egui::Shape::Mesh(m) if m.texture_id == tex.id() => Some(m.calc_bounds()),
                    _ => None,
                }).unwrap()
            };
            let icon_x = |icon: widgets::Icon| icon_rect(icon).center().x;
            let undo = icon_x(widgets::Icon::ArrowRotateLeft);
            let redo = icon_x(widgets::Icon::ArrowRotateRight);
            let presets = icon_x(widgets::Icon::Layers);
            let settings = icon_x(widgets::Icon::Cog);
            let record = find(&format!("Record {name}"));
            let export = find("Export");
            let half = theme::TOOLBAR_BUTTON / 2.0;
            let back = icon_rect(widgets::Icon::AngleLeft).center();
            let back_right = back.x + half;
            let title_left = title.1.x - 12.0;
            let title_chevron = icon_rect(widgets::Icon::AngleDown);
            let title_right = title_chevron.center().x + 14.0;
            assert_eq!(back, egui::pos2(f32::from(theme::toolbar_left()) + half, 24.));
            assert!((title_left - back_right - theme::SECTION_GAP).abs() < 0.01);
            assert!(title.3 && title.4 == Some('…'), "title was not elided: {title:?}");
            assert!(title.1.x + title.2.x + theme::ROW_GAP <= title_chevron.left() + 0.01);
            assert!((title_right + theme::GROUP_GAP - (undo - half)).abs() < 0.01);
            assert_eq!((undo + redo) / 2., width / 2.);
            assert_eq!(settings - presets, 36.);
            assert_eq!(redo - undo, 36.);
            assert!(presets - redo >= theme::TOOLBAR_BUTTON + theme::GROUP_GAP);
            let record_left = record.1.x - 32.0;
            let record_right = record.1.x + record.2.x + 8.0 + theme::ROW_GAP + theme::TOOLBAR_BUTTON;
            let export_left = export.1.x - 16.0;
            assert!(out.shapes.iter().any(|s| matches!(&s.shape, egui::Shape::Circle(c)
                if c.fill == RED && c.radius == 4.5 && c.center == egui::pos2(record_left + 18., 24.))));
            let p = theme::palette(false);
            let title_rect = egui::Rect::from_min_max(
                egui::pos2(title_left, 8.),
                egui::pos2(title_right, 8. + theme::TOOLBAR_BUTTON),
            );
            assert!(out.shapes.iter().any(|s| matches!(&s.shape,
                egui::Shape::Rect(r) if r.rect == title_rect
                    && r.fill == p.control
                    && r.corner_radius == egui::CornerRadius::same(8)
                    && r.stroke == egui::Stroke::new(1., p.control_border))),
                "the title button does not share Record's filled control surface");
            let divider_inside_title = out.shapes.iter().any(|s| matches!(&s.shape,
                egui::Shape::LineSegment { points, stroke }
                    if (points[0].x - points[1].x).abs() < 0.01
                        && points[0].x > title_left
                        && points[0].x < title_right
                        && *stroke == egui::Stroke::new(1., p.control_border)));
            assert!(!divider_inside_title, "the single title button must not draw a divider");
            assert!(out.shapes.iter().any(|s| matches!(&s.shape,
                egui::Shape::Rect(r) if r.rect.size() == vec2(record_right - record_left, theme::TOOLBAR_BUTTON)
                    && r.fill == p.control
                    && r.corner_radius == egui::CornerRadius::same(8)
                    && r.stroke == egui::Stroke::new(1., p.control_border))),
                "Record lost its filled control surface");
            assert!((record_left - settings - half - 24.).abs() < 0.01);
            assert!((export_left - record_right - 12.).abs() < 0.01);
            assert!((width - 8. - (export.1.x + export.2.x + 16.)).abs() < 1.0);
        }
    }
    let input = |events| egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(1320.0, 640.0))),
        events,
        ..Default::default()
    };
    let out = crate::app::test_frame(&ctx, input(vec![]), |ui| editor.toolbar(ui, &mut chrome));
    let (_, origin, size, ..) = text_shapes(&out).into_iter().find(|text| text.0 == "Export").unwrap();
    let pos = origin + size / 2.0;
    let button = |pressed| egui::Event::PointerButton {
        pos,
        pressed,
        button: egui::PointerButton::Primary,
        modifiers: egui::Modifiers::NONE,
    };
    let _ = crate::app::test_frame(&ctx, input(vec![egui::Event::PointerMoved(pos), button(true)]), |ui| editor.toolbar(ui, &mut chrome));
    let _ = crate::app::test_frame(&ctx, input(vec![button(false)]), |ui| editor.toolbar(ui, &mut chrome));
    assert!(editor.export.open, "Export no longer opens its dialog");
    drop(editor);
    std::fs::remove_dir_all(dir).unwrap();
}

/// Rendered text, its position and size, whether it was elided and its
/// last rendered glyph.
fn text_shapes(output: &egui::FullOutput) -> Vec<(String, egui::Pos2, egui::Vec2, bool, Option<char>)> {
    output.shapes.iter().filter_map(|s| match &s.shape {
        egui::Shape::Text(t) => {
            let last = t.galley.rows.last().and_then(|r| r.row.glyphs.last()).map(|g| g.chr);
            Some((t.galley.text().to_owned(), t.pos, t.galley.size(), t.galley.elided, last))
        }
        _ => None,
    }).collect()
}

#[test]
fn back_and_title_keep_their_actions() {
    let ctx = egui::Context::default();
    theme::apply(&ctx);
    crate::app::disable_animations(&ctx);
    let mut settings = Settings::default();
    let mut devices = Devices::default();
    let mut thumbs = Thumbs::default();
    let mut chrome = Chrome { settings: &mut settings, devices: &mut devices, projects: &[], thumbs: &mut thumbs, action: Action::None };
    let mut render = |events| {
        let output = crate::app::test_frame(&ctx, egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(800., 600.))),
            events,
            ..Default::default()
        }, |ui| {
            ui.horizontal(|ui| chrome.navigation(ui, "Product tour", Some(Path::new("Product.glide")), 400.));
        });
        let action = std::mem::replace(&mut chrome.action, Action::None);
        (output, action)
    };
    let (out, _) = render(vec![]);
    let texts = text_shapes(&out);
    let center = |label: &str| {
        let (_, origin, size, ..) = texts.iter().find(|t| t.0 == label).unwrap();
        *origin + *size / 2.0
    };
    let back = egui::pos2(16., 16.);
    let title = center("Product tour");
    let title_left = texts.iter().find(|text| text.0 == "Product tour").unwrap().1.x - 12.0;
    let back_right = back.x + theme::TOOLBAR_BUTTON / 2.0;
    let divider_x = (back_right + title_left) / 2.0;
    assert!(out.shapes.iter().any(|shape| matches!(&shape.shape,
        egui::Shape::LineSegment { points, stroke }
            if (points[0].x - divider_x).abs() < 0.01
                && (points[1].x - divider_x).abs() < 0.01
                && (points[0].y - (back.y - 8.0)).abs() < 0.01
                && (points[1].y - (back.y + 8.0)).abs() < 0.01
                && *stroke == Stroke::new(1.0, theme::palette(false).control_border))),
        "Back and recent recordings need a vertical divider");
    let mut click = |pos| {
        let button = |pressed| egui::Event::PointerButton {
            pos, pressed, button: egui::PointerButton::Primary, modifiers: egui::Modifiers::NONE,
        };
        render(vec![egui::Event::PointerMoved(pos), button(true)]);
        render(vec![button(false)]).1
    };
    assert!(matches!(click(back), Action::Back));
    assert!(matches!(click(title), Action::None));
    let (out, _) = render(vec![]);
    let texts = text_shapes(&out);
    assert!(texts.iter().any(|t| t.0 == "No recordings yet"));
    assert_eq!(texts.iter().filter(|t| t.0 == "Recent recordings").count(), 1,
        "the open menu should not also show its tooltip");
    let (out, _) = render(vec![egui::Event::PointerMoved(egui::pos2(790.0, 590.0))]);
    let title = text_shapes(&out).into_iter().find(|t| t.0 == "Product tour").unwrap();
    let center_y = out.shapes.iter().find_map(|shape| match &shape.shape {
        egui::Shape::Text(t) if t.galley.text() == "Product tour" => Some(t.visual_bounding_rect().center().y),
        _ => None,
    }).unwrap();
    let width = title.2.x + 40.0;
    let rect = egui::Rect::from_center_size(
        egui::pos2(title.1.x - 12.0 + width / 2.0, center_y),
        vec2(width, theme::TOOLBAR_BUTTON),
    );
    let open = out.shapes.iter().find_map(|shape| match &shape.shape {
        egui::Shape::Rect(shape) if shape.rect.height() == theme::TOOLBAR_BUTTON
            && shape.fill == theme::palette(false).pressed => Some(shape.rect),
        _ => None,
    }).expect("the title lost its open-menu paint");
    // Galley bounds can differ fractionally from the allocated button width.
    let min_delta = (open.min - rect.min).length();
    let max_delta = (open.max - rect.max).length();
    assert!(min_delta < 0.26 && max_delta < 0.26,
        "open-menu paint moved: expected {rect:?}, got {open:?}");
}

#[test]
fn recordings_live_in_one_persistent_toolbar_menu() {
    let ctx = egui::Context::default();
    theme::install_fonts(&ctx);
    theme::apply(&ctx);
    let mut settings = Settings::default();
    let mut devices = Devices::default();
    let mut thumbs = Thumbs::default();
    for script in [false, true] {
        let mut show_script = script;
        let output = crate::app::test_frame(&ctx, egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(980., 630.))),
            ..Default::default()
        }, |ui| {
            let _ = start_view(ui, &mut settings, &mut devices, &[], &mut thumbs, None, &LiveView::default(), &mut show_script);
        });
        let texts = text_shapes(&output);
        let trimmed: Vec<&str> = texts.iter().map(|(t, _, _, _, _)| t.trim()).collect();
        assert!(!trimmed.contains(&"Recordings"), "{trimmed:?}");
        assert!(!trimmed.iter().any(|t| t.contains("Recent recordings")), "duplicate library section: {trimmed:?}");
        assert!(trimmed.contains(&"New recording"));
    }
}

#[test]
fn resize_submenu_stays_open_with_its_parent() {
    let ctx = egui::Context::default();
    theme::apply(&ctx);
    let id = egui::Id::new("resize-menu");
    let mut settings = Settings::default();
    let mut render = |events| {
        let out = crate::app::test_frame(&ctx, egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(900., 800.))),
            events, ..Default::default()
        }, |ui| { window_size_row(ui, &mut settings, &win(1, "Test")); });
        text_shapes(&out)
    };
    egui::Popup::open_id(&ctx, id);
    render(vec![]);
    let (name, sizes) = crate::capture::winsize::PRESETS[1];
    let (_, pos, size, ..) = render(vec![]).into_iter().find(|t| t.0 == name).unwrap();
    render(vec![egui::Event::PointerMoved(pos + size / 2.)]);
    for _ in 0..3 {
        let labels = render(vec![]);
        assert!(egui::Popup::is_id_open(&ctx, id));
        assert!(labels.iter().any(|t| t.0 == size_label(sizes[0])));
    }
}

#[test]
fn secondary_click_keeps_recent_recordings_open() {
    let ctx = egui::Context::default();
    theme::apply(&ctx);
    let entries = [ProjectEntry {
        path: "sample.glide".into(), name: "Sample".into(),
        modified: SystemTime::now(), duration_ms: 6000.,
    }];
    let mut thumbs = Thumbs::default();
    thumbs.requested.insert(entries[0].path.clone());
    let mut settings = Settings::default();
    let mut devices = Devices::default();
    let mut chrome = Chrome { settings: &mut settings, devices: &mut devices, projects: &entries, thumbs: &mut thumbs, action: Action::None };
    let mut render = |events| {
        let out = crate::app::test_frame(&ctx, egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(800., 600.))),
            events, ..Default::default()
        }, |ui| { ui.horizontal(|ui| chrome.navigation(ui, "Recordings", None, 400.)); });
        text_shapes(&out)
    };
    egui::Popup::open_id(&ctx, recordings_menu_id());
    render(vec![]);
    let (_, origin, size, ..) = render(vec![]).into_iter().find(|t| t.0 == "Sample").unwrap();
    let pos = origin + size / 2.;
    let button = |pressed| egui::Event::PointerButton {
        pos, pressed, button: egui::PointerButton::Secondary, modifiers: egui::Modifiers::NONE,
    };
    render(vec![egui::Event::PointerMoved(pos), button(true)]);
    render(vec![button(false)]);
    for _ in 0..3 {
        assert_eq!(render(vec![]).iter().filter(|t| t.0 == "Show in Finder").count(), 2);
    }
    egui::Popup::close_id(&ctx, recordings_menu_id());
    render(vec![]);
    egui::Popup::open_id(&ctx, recordings_menu_id());
    render(vec![]);
    assert_eq!(render(vec![]).iter().filter(|t| t.0 == "Show in Finder").count(), 1);
}

#[test]
fn recent_rows_keep_their_columns_and_only_open_other_projects() {
    let ctx = egui::Context::default();
    theme::apply(&ctx);
    let entries: Vec<_> = (0..6).map(|i| ProjectEntry {
        path: PathBuf::from(format!("test-{i}.glide")),
        name: format!("Recording 2026-12-28 at 19.15.5{i}"),
        modified: SystemTime::now() - std::time::Duration::from_secs(120),
        duration_ms: 6000.0,
    }).collect();
    let mut thumbs = Thumbs::default();
    thumbs.requested.extend(entries.iter().map(|e| e.path.clone()));
    let mut render = |events| {
        let mut action = Action::None;
        let out = crate::app::test_frame(&ctx, egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(RECENTS_W, 600.0))),
            events,
            ..Default::default()
        }, |ui| {
            widgets::menu_frame(ui).show(ui, |ui| {
                action = recents(ui, &entries, &mut thumbs, Some(&entries[0].path), Path::new("."));
            });
        });
        (out, action)
    };
    let (output, _) = render(vec![]);
    let texts = text_shapes(&output);
    let find = |label: &str| texts.iter().find(|t| t.0 == label).unwrap();
    let metadata_label = format!("{}  ·  {}", widgets::fmt_time(entries[0].duration_ms), ago(entries[0].modified));
    for (label, role) in [
        ("Recent recordings", theme::TypeRole::Heading),
        ("6 total", theme::TypeRole::Metadata),
        (entries[0].name.as_str(), theme::TypeRole::Button),
        (metadata_label.as_str(), theme::TypeRole::Metadata),
    ] {
        let text = output.shapes.iter().find_map(|shape| match &shape.shape {
            egui::Shape::Text(text) if text.galley.text() == label => Some(text),
            _ => None,
        }).unwrap_or_else(|| panic!("missing {label}"));
        let format = &text.galley.job.sections[0].format;
        assert_eq!(format.font_id.family, role.font().family, "{label} weight");
        assert_eq!(format.line_height, Some(role.line_height()), "{label} leading");
    }
    let first = find(&entries[0].name);
    for (i, entry) in entries.iter().enumerate() {
        let name = find(&entry.name);
        assert!(!name.3);
        assert_eq!(name.1.x, first.1.x);
        assert_eq!(name.1.y - first.1.y, i as f32 * (RECENT_ROW_H + theme::DETAIL_GAP));
    }
    assert!(!texts.iter().any(|t| t.0 == "Open"));
    let left = find("Open recording…");
    let right = find("Show in Finder");
    assert_eq!(left.1.y, right.1.y);
    assert!((left.1.x + left.2.x / 2.0 + right.1.x + right.2.x / 2.0 - RECENTS_W).abs() < 1.0);
    for label in ["Open recording…", "Show in Finder"] {
        let text = output.shapes.iter().find_map(|shape| match &shape.shape {
            egui::Shape::Text(text) if text.galley.text() == label => Some(text),
            _ => None,
        }).unwrap();
        let center = text.pos + text.galley.size() / 2.0;
        let button = output.shapes.iter().find_map(|shape| match &shape.shape {
            egui::Shape::Rect(rect) if rect.rect.height() == theme::CONTROL_H && rect.rect.contains(center) => Some(rect),
            _ => None,
        }).unwrap_or_else(|| panic!("missing {label} button"));
        assert_eq!(button.stroke, Stroke::NONE, "{label} should be borderless");
    }
    let mut click = |pos| {
        let button = |pressed| egui::Event::PointerButton {
            pos, pressed, button: egui::PointerButton::Primary, modifiers: egui::Modifiers::NONE,
        };
        render(vec![egui::Event::PointerMoved(pos), button(true)]);
        render(vec![button(false)]).1
    };
    assert!(matches!(click(first.1 + first.2 / 2.0), Action::None));
    let last = find(&entries[5].name);
    assert!(matches!(click(last.1 + last.2 / 2.0), Action::Open(path) if path == entries[5].path));
}

#[test]
fn recordings_menu_truncates_long_names_and_has_an_empty_state() {
    let ctx = egui::Context::default();
    theme::install_fonts(&ctx);
    theme::apply(&ctx);
    let dir = PathBuf::from("/tmp/glide-recordings-test");
    let long = "A very long recording name that should end with an ellipsis instead of being clipped".to_string();
    let projects = vec![ProjectEntry {
        path: dir.join("long.glide"),
        name: long.clone(),
        modified: SystemTime::now(),
        duration_ms: 6000.,
    }];
    let mut thumbs = Thumbs::default();
    let render = |projects: &[ProjectEntry], thumbs: &mut Thumbs| {
        let output = crate::app::test_frame(&ctx, egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(RECENTS_W, 620.))),
            ..Default::default()
        }, |ui| {
            let mut action = Action::None;
            widgets::menu_frame(ui).show(ui, |ui| {
                action = recents(ui, projects, thumbs, None, &dir);
            });
            assert!(matches!(action, Action::None));
        });
        text_shapes(&output)
    };
    let texts = render(&projects, &mut thumbs);
    let labels: Vec<&str> = texts.iter().map(|(t, _, _, _, _)| t.trim()).collect();
    assert!(labels.contains(&"Recent recordings"));
    assert!(labels.contains(&"Open recording…"));
    assert!(labels.contains(&"Show in Finder"));
    let name = texts.iter().find(|(t, _, _, _, _)| *t == long).expect("row name");
    assert!(name.3 && name.4 == Some('…'), "long name is not elided with an ellipsis: {name:?}");
    let column = 384. - RECENT_INSET - 64. - theme::ROW_GAP * 2. - 24.;
    assert!(name.2.x <= column, "elided name exceeds its column: {:?}", name.2);
    let right = texts.iter().map(|(_, pos, size, _, _)| pos.x + size.x).fold(0.0_f32, f32::max);
    assert!(right <= RECENTS_W, "popover text overflows: {right}");
    assert!(labels.contains(&"1 total"), "{labels:?}");

    let empty = render(&[], &mut thumbs);
    let labels: Vec<&str> = empty.iter().map(|(t, _, _, _, _)| t.trim()).collect();
    assert!(labels.contains(&"No recordings yet"), "{labels:?}");
    assert!(labels.contains(&"Record your screen and it will show up here."), "{labels:?}");
}

#[test]
fn device_source_follows_the_build_feature_without_losing_saved_settings() {
    let enabled = cfg!(feature = "ios-capture");
    let options = source_options();
    assert_eq!(options.len(), if enabled { 4 } else { 3 });
    assert_eq!(options.iter().any(|(kind, _)| *kind == SourceKind::Device), enabled);

    let mut settings = Settings {
        source: SourceKind::Device,
        ios_device: Some("saved-device".into()),
        mic: true,
        ..Default::default()
    };
    let action = normalize_source(&mut settings);
    if enabled {
        assert!(matches!(action, Action::None));
        assert_eq!(settings.source, SourceKind::Device);
    } else {
        assert!(matches!(action, Action::SaveSettings));
        assert_eq!(settings.source, SourceKind::Display);
    }
    assert_eq!(settings.ios_device.as_deref(), Some("saved-device"));
    assert!(settings.mic);
}

#[test]
fn setup_controls_fit_and_follow_the_capture_source() {
    let ctx = egui::Context::default();
    theme::install_fonts(&ctx);
    theme::apply(&ctx);
    crate::app::disable_animations(&ctx);
    let width = theme::PANEL_W - 2.0 * f32::from(theme::PANEL_INSET);
    let mut dev = Devices {
        windows: vec![win(10, &"Long title ".repeat(30))],
        ..Default::default()
    };
    let mut s = Settings { window: Some(10), ..Default::default() };
    let render = |s: &mut Settings, dev: &mut Devices, events| {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(width, 1400.0))),
            events,
            ..Default::default()
        };
        let output = crate::app::test_frame(&ctx, input, |ui| {
            record_settings(ui, s, dev, None);
            assert!(ui.min_rect().width() <= width + 1.0, "{:?}: {:?}", s.source, ui.min_rect());
        });
        output.shapes.into_iter().filter_map(|shape| match shape.shape {
            egui::Shape::Text(t) => Some((t.galley.text().to_owned(), t.pos + t.galley.size() * 0.5)),
            _ => None,
        }).collect::<Vec<_>>()
    };
    for source in [SourceKind::Display, SourceKind::Area, SourceKind::Window, SourceKind::Device] {
        s.source = source;
        let labels = render(&mut s, &mut dev, vec![]);
        let has = |name| labels.iter().any(|(label, _)| label == name);
        if source == SourceKind::Device && !cfg!(feature = "ios-capture") {
            assert!(!has("iPhone/iPad"));
            assert!(has("Main display"));
            assert_eq!(s.source, SourceKind::Display);
            continue;
        }
        assert_eq!(has("Desktop"), matches!(source, SourceKind::Display | SourceKind::Area));
        if source == SourceKind::Display {
            let y = |name| labels.iter().find(|(label, _)| label == name).unwrap().1.y;
            for (above, below) in [
                ("Camera", "Microphone"), ("Microphone", "System audio"),
                ("Frame rate", "Countdown"), ("Countdown", "Record keystrokes"),
                ("Hide desktop icons", "Hide Dock"),
            ] {
                assert_eq!(y(below) - y(above), theme::CONTROL_H + theme::ROW_GAP, "{above} → {below}");
            }
        }
        assert_eq!(has("Select window…"), source == SourceKind::Window);
        assert_eq!(has("Refresh devices"), source == SourceKind::Device);
        assert_eq!(has("Select area…"), source == SourceKind::Area);
        assert!(!has("System default"));
    }
    s.source = SourceKind::Display;
    for label in ["Camera", "Microphone", "Off", "30 fps", "Camera appearance", "Camera", "Microphone"] {
        let labels = render(&mut s, &mut dev, vec![]);
        let mut pos = labels.iter().find(|(text, _)| text == label).unwrap().1;
        if matches!(label, "Camera" | "Microphone") {
            pos.x = width - 18.0;
        }
        let button = |pressed| egui::Event::PointerButton {
            pos, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE,
        };
        render(&mut s, &mut dev, vec![egui::Event::PointerMoved(pos), button(true)]);
        render(&mut s, &mut dev, vec![button(false)]);
        let labels = render(&mut s, &mut dev, vec![]);
        assert_eq!(labels.iter().filter(|(l, _)| l == "System default").count(), s.camera as usize + s.mic as usize);
        assert_eq!(labels.iter().any(|(l, _)| l == "Camera appearance"), s.camera);
    }
    assert!(!s.camera && !s.mic && !s.countdown);
    assert_eq!(s.fps, 30);
}

#[test]
fn window_is_found_again_after_its_id_changes() {
    let mut s = Settings { window: Some(10), ..Default::default() };
    let mut dev = Devices { windows: vec![win(10, "Safari — Docs"), win(11, "Notes")], ..Default::default() };
    assert!(s.resolve_window(&dev));
    assert_eq!(s.window_label.as_deref(), Some("Safari — Docs"));
    assert!(!s.resolve_window(&dev));
    // Safari relaunched: same window, new id.
    dev.windows = vec![win(42, "Safari — Docs"), win(11, "Notes")];
    assert!(s.resolve_window(&dev));
    assert_eq!(s.window, Some(42));
    // Title changed: same app.
    dev.windows = vec![win(43, "Safari — Other"), win(11, "Notes")];
    s.resolve_window(&dev);
    assert_eq!(s.window, Some(43));
    // App gone: forget it so Record asks again.
    dev.windows = vec![win(11, "Notes")];
    s.resolve_window(&dev);
    assert_eq!(s.window, None);
    // No window list (no permission): keep what's chosen.
    s.window = Some(7);
    dev.windows.clear();
    assert!(!s.resolve_window(&dev));
    assert_eq!(s.window, Some(7));
}


fn script_frame(ctx: &egui::Context, tp: &mut TeleprompterSettings, events: Vec<egui::Event>) -> (egui::FullOutput, Action) {
    let mut action = Action::None;
    let out = crate::app::test_frame(ctx, egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(280., 1200.))),
        events,
        ..Default::default()
    }, |ui| action = script_settings(ui, tp));
    (out, action)
}

/// Pills drawn over markup: their fill and the label inside each.
fn pills(output: &egui::FullOutput) -> Vec<(Color32, egui::Rect, String)> {
    let labels = text_shapes(output);
    output.shapes.iter().filter_map(|s| match &s.shape {
        egui::Shape::Rect(r) if r.fill == PAUSE_BADGE || r.fill == PACE_BADGE => {
            let center = r.rect.center();
            let label = labels.iter().find(|(_, pos, size, ..)| *pos + *size / 2.0 == center).map(|(t, ..)| t.clone());
            Some((r.fill, r.rect, label?))
        }
        _ => None,
    }).collect()
}

#[test]
fn script_markup_shows_as_badges_over_hidden_text() {
    let ctx = egui::Context::default();
    theme::install_fonts(&ctx);
    theme::apply(&ctx);
    crate::app::disable_animations(&ctx);
    let script = "It's one payment. [pause 2] No subscription.\n[slow] And every update [fast] is included. [/fast] [/slow] [unknown]";
    let mut tp = TeleprompterSettings { script: script.into(), ..Default::default() };
    let before = tp.clone();
    let (out, _) = script_frame(&ctx, &mut tp, vec![]);
    assert_eq!(tp, before, "drawing the field changed the script");

    let pills = pills(&out);
    let labels: Vec<&str> = pills.iter().map(|p| p.2.as_str()).collect();
    assert_eq!(labels, ["PAUSE 2", "SLOW", "FAST", "END", "END"]);
    for (pill, fill) in pills.iter().zip([PAUSE_BADGE, PACE_BADGE, PACE_BADGE, PACE_BADGE, PACE_BADGE]) {
        assert_eq!(pill.0, fill, "{}", pill.2);
    }
    // The first line holds the pause; the passage's badges follow below it.
    assert_eq!(pills[0].1.top(), pills[0].1.bottom() - pills[0].1.height());
    assert!(pills[1].1.top() > pills[0].1.bottom(), "the field wraps after the first line");
    assert!(pills[2].1.left() > pills[1].1.right() && pills[2].1.top() == pills[1].1.top());
    assert_eq!(pills[3].1.top(), pills[4].1.top());
    assert!(pills[3].1.left() < pills[4].1.left());
    // Each badge is on a line of the script, never below the field.
}

#[test]
fn a_badge_shows_its_markup_while_it_is_edited() {
    let ctx = egui::Context::default();
    theme::install_fonts(&ctx);
    theme::apply(&ctx);
    crate::app::disable_animations(&ctx);
    let mut tp = TeleprompterSettings { script: "Before [pause 2] after".into(), ..Default::default() };
    let (out, _) = script_frame(&ctx, &mut tp, vec![]);
    let pill = pills(&out)[0].1;
    let inside = egui::pos2(pill.left() + 6.0, pill.center().y);
    let button = |pressed| egui::Event::PointerButton {
        pos: inside, pressed, button: egui::PointerButton::Primary, modifiers: egui::Modifiers::NONE,
    };
    script_frame(&ctx, &mut tp, vec![egui::Event::PointerMoved(inside), button(true)]);
    let (out, _) = script_frame(&ctx, &mut tp, vec![button(false)]);
    assert!(pills(&out).is_empty(), "the badge stayed over its markup");
    let raw = text_shapes(&out).into_iter().find(|(t, ..)| t == "Before [pause 2] after").expect("raw script");
    assert!(raw.2.x > pill.width(), "the markup is drawn again");

    // Moving the cursor out of the badge brings it back.
    let (_, _) = script_frame(&ctx, &mut tp, vec![egui::Event::Key {
        key: egui::Key::End, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::NONE,
    }]);
    // The badge follows the cursor a frame later.
    let (out, _) = script_frame(&ctx, &mut tp, vec![]);
    assert_eq!(pills(&out).len(), 1, "the badge didn't come back");
    assert_eq!(tp.script, "Before [pause 2] after");
}

#[test]
fn badge_labels_stay_readable_on_their_fills() {
    fn luminance(c: Color32) -> f32 {
        let linear = |v: u8| {
            let v = f32::from(v) / 255.0;
            if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
        };
        0.2126 * linear(c.r()) + 0.7152 * linear(c.g()) + 0.0722 * linear(c.b())
    }
    for fill in [PAUSE_BADGE, PACE_BADGE] {
        let (a, b) = (luminance(BADGE_TEXT), luminance(fill));
        let contrast = (a.max(b) + 0.05) / (a.min(b) + 0.05);
        assert!(contrast >= 4.5, "{fill:?} contrast {contrast}");
    }
}

#[test]
fn estimate_follows_words_speed_and_pauses() {
    let ctx = egui::Context::default();
    theme::install_fonts(&ctx);
    theme::apply(&ctx);
    // Four words take 1.6 s at 150 words a minute (0.8 s at 300), plus the pause.
    for (wpm, expected) in [(150.0, "4 words · about 6s at 150 words a minute · 1 pause"), (300.0, "4 words · about 5s at 300 words a minute · 1 pause")] {
        let mut tp = TeleprompterSettings { script: "one two three [pause 4] four".into(), wpm, ..Default::default() };
        let (out, _) = script_frame(&ctx, &mut tp, vec![]);
        assert!(text_shapes(&out).iter().any(|(t, ..)| t.replace('\n', " ") == expected), "{expected}: {:?}", text_shapes(&out).iter().filter(|(t, ..)| t.contains("words")).map(|(t, ..)| t.clone()).collect::<Vec<_>>());
    }
    let mut tp = TeleprompterSettings { script: "one two".into(), ..Default::default() };
    let (out, _) = script_frame(&ctx, &mut tp, vec![]);
    assert!(text_shapes(&out).iter().any(|(t, ..)| t.replace('\n', " ") == "2 words · about 1s at 150 words a minute"));
    let (out, _) = script_frame(&ctx, &mut TeleprompterSettings::default(), vec![]);
    assert!(!text_shapes(&out).iter().any(|(t, ..)| t.contains("words ·")));
}

#[test]
fn scrolling_comes_right_after_the_script_and_position_last() {
    let ctx = egui::Context::default();
    theme::install_fonts(&ctx);
    theme::apply(&ctx);
    let mut tp = TeleprompterSettings::default();
    let (out, _) = script_frame(&ctx, &mut tp, vec![]);
    let y = |label: &str| text_shapes(&out).iter().find(|(t, ..)| t == label).unwrap_or_else(|| panic!("missing {label}")).1.y;
    for (above, below) in [
        ("Teleprompter", "Show teleprompter preview"),
        ("Show teleprompter preview", "Floating window"),
        ("Floating window", "Text size"),
        ("Text size", "Opacity"),
        ("Opacity", "Blur"),
        ("Blur", "Script"),
        ("Script", "Scrolling"),
        ("Scrolling", "Trigger"),
        ("Trigger", "Speed"),
        ("Speed", "Position"),
    ] {
        assert!(y(above) < y(below), "{above} comes before {below}");
    }
}

#[test]
fn blur_is_saved_with_the_other_teleprompter_settings() {
    let mut tp = TeleprompterSettings::default();
    assert_eq!(tp.blur, 0.0, "blur is off until it is asked for");
    let saved = serde_json::to_string(&tp).unwrap();
    assert!(saved.contains("\"blur\":0.0"), "{saved}");
    tp.blur = 24.0;
    assert_eq!(serde_json::from_str::<TeleprompterSettings>(&serde_json::to_string(&tp).unwrap()).unwrap(), tp);
    // Settings saved before blur existed still load.
    let old = serde_json::to_string(&Settings::default()).unwrap().replace("\"blur\":0.0,", "");
    let loaded: Settings = serde_json::from_str(&old).unwrap();
    assert_eq!(loaded.teleprompter.blur, 0.0);
    assert!(serde_json::from_str::<TeleprompterSettings>("{}").is_ok());
}

#[test]
fn focus_editor_covers_the_canvas_and_keeps_the_script() {
    let ctx = egui::Context::default();
    theme::install_fonts(&ctx);
    theme::apply(&ctx);
    crate::app::disable_animations(&ctx);
    let modal = egui::Id::new("script-focus-editor");
    let show_panel = std::cell::Cell::new(true);
    let mut render = |tp: &mut TeleprompterSettings, events: Vec<egui::Event>| {
        let mut action = Action::None;
        let out = crate::app::test_frame(&ctx, egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(1100., 760.))),
            events,
            ..Default::default()
        }, |ui| {
            if show_panel.get() {
                action = script_settings(ui, tp);
            } else {
                ui.label("Something else");
            }
        });
        (out, action)
    };
    let mut tp = TeleprompterSettings { script: "One [pause 2] two".into(), ..Default::default() };
    let (out, _) = render(&mut tp, vec![]);
    let center = |out: &egui::FullOutput, label: &str| {
        text_shapes(out).iter().find(|(t, ..)| t == label).map_or_else(|| panic!("missing {label}"), |(_, pos, size, ..)| *pos + *size / 2.0)
    };
    let click = |tp: &mut TeleprompterSettings, pos: egui::Pos2, render: &mut dyn FnMut(&mut TeleprompterSettings, Vec<egui::Event>) -> (egui::FullOutput, Action)| {
        let button = |pressed| egui::Event::PointerButton {
            pos, pressed, button: egui::PointerButton::Primary, modifiers: egui::Modifiers::NONE,
        };
        render(tp, vec![egui::Event::PointerMoved(pos), button(true)]);
        render(tp, vec![button(false)])
    };
    assert!(ctx.memory(|m| m.area_rect(modal)).is_none());
    let (_, _) = click(&mut tp, center(&out, "Focus"), &mut render);
    // It settles over the canvas in its second frame (areas place themselves by their last size).
    let (out, _) = render(&mut tp, vec![]);
    let rect = ctx.memory(|m| m.area_rect(modal)).expect("the focused editor didn't open");
    // It covers the canvas, with nothing else to click.
    let content = ctx.content_rect();
    assert!(rect.width() >= content.width() - 200.0 && rect.height() >= content.height() - 60.0, "{rect:?} vs {content:?}");
    // Centered, with its own margins.
    assert!((rect.center().x - content.center().x).abs() < 1.0 && (rect.center().y - content.center().y).abs() < 1.0);
    let labels: Vec<String> = text_shapes(&out).into_iter().map(|(t, ..)| t.replace('\n', " ")).collect();
    for label in ["Done", "Script", "2 words · about 3s at 150 words a minute · 1 pause", "Reading speed", "150 wpm"] {
        assert!(labels.iter().any(|l| l == label), "missing {label}: {labels:?}");
    }
    assert!(labels.iter().any(|l| l.starts_with("Markup: [pause 2]")));
    // One badge in the panel's field behind the editor, one in the large editor.
    let mut widths: Vec<f32> = pills(&out).iter().map(|p| (p.2.as_str(), p.1.height())).filter(|(l, _)| *l == "PAUSE 2").map(|(_, h)| h).collect();
    widths.sort_by(|a, b| a.partial_cmp(b).unwrap());
    assert_eq!(widths.len(), 2);
    assert!(widths[1] > widths[0] * 1.3, "{widths:?}");

    // Typing goes straight into the large editor.
    let (_, action) = render(&mut tp, vec![egui::Event::Text("a".into())]);
    assert_eq!(tp.script, "One [pause 2] twoa", "typing went elsewhere: {}", tp.script);
    assert!(matches!(action, Action::SaveSettings), "the changed script wasn't saved");

    // Esc returns to the editor and keeps the script.
    render(&mut tp, vec![egui::Event::Key {
        key: egui::Key::Escape, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::NONE,
    }]);
    let (out, _) = render(&mut tp, vec![]);
    assert!(!text_shapes(&out).iter().any(|(t, ..)| t == "Done"), "Esc didn't close the editor");
    assert_eq!(tp.script, "One [pause 2] twoa");

    // Done closes it too.
    let (out, _) = render(&mut tp, vec![]);
    click(&mut tp, center(&out, "Focus"), &mut render);
    assert!(text_shapes(&render(&mut tp, vec![]).0).iter().any(|(t, ..)| t == "Done"));
    let (out, _) = render(&mut tp, vec![]);
    click(&mut tp, center(&out, "Done"), &mut render);
    assert!(!text_shapes(&render(&mut tp, vec![]).0).iter().any(|(t, ..)| t == "Done"));

    // An editor left open doesn't come back over a view that hid the panel.
    let (out, _) = render(&mut tp, vec![]);
    click(&mut tp, center(&out, "Focus"), &mut render);
    assert!(text_shapes(&render(&mut tp, vec![]).0).iter().any(|(t, ..)| t == "Done"));
    show_panel.set(false);
    render(&mut tp, vec![]);
    show_panel.set(true);
    let (out, _) = render(&mut tp, vec![]);
    assert!(!text_shapes(&out).iter().any(|(t, ..)| t == "Done"), "the editor reopened by itself");
    assert_eq!(tp.script, "One [pause 2] twoa");
}

/// Recording setup with the Area source, on this Mac's main display.
fn area_setup(ctx: &egui::Context, settings: &mut Settings, events: Vec<egui::Event>) -> egui::FullOutput {
    crate::app::test_frame(ctx, egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(280., 900.))),
        events,
        ..Default::default()
    }, |ui| {
        assert!(matches!(record_settings(ui, settings, &mut Devices::default(), None), Action::None));
    })
}

fn area_settings(source: SourceKind, area: [f64; 4]) -> Settings {
    Settings { source, area, ..Default::default() }
}

#[test]
fn area_dimensions_are_a_box_model_of_the_display() {
    let ctx = egui::Context::default();
    theme::install_fonts(&ctx);
    theme::apply(&ctx);
    ctx.set_theme(egui::Theme::Light);
    let (_, _, _, width, height) = crate::app::macos::display_frame(0);
    let header = format!("Display · {} × {}", width.round() as u64, height.round() as u64);

    let out = area_setup(&ctx, &mut area_settings(SourceKind::Area, [200., 150., 1280., 720.]), vec![]);
    let texts: Vec<String> = text_shapes(&out).into_iter().map(|(t, ..)| t).collect();
    for label in ["Area", header.as_str(), "200 pt", "150 pt", "1280", "720", "×", "1280×720", "1920×1080", "1080×1080",
        "The corner numbers place the area. The two in the middle set its size."] {
        assert!(texts.iter().any(|t| t == label), "missing {label}: {texts:?}");
    }
    assert!(!texts.iter().any(|t| t.starts_with("Dimensions")), "the old summary is still shown: {texts:?}");
    // The display is the pad, and the area is the quieter rectangle inside it.
    let p = theme::palette(false);
    let pad = out.shapes.iter().find_map(|s| match &s.shape {
        egui::Shape::Rect(r) if r.fill == p.field && (r.rect.height() - crate::app::widgets::PAD_HEIGHT).abs() < 0.1 => Some(r.rect),
        _ => None,
    }).expect("the display pad");
    let kept = out.shapes.iter().find_map(|s| match &s.shape {
        egui::Shape::Rect(r) if r.fill == p.inspector && pad.contains_rect(r.rect) => Some(r.rect),
        _ => None,
    }).expect("the area in the pad");
    assert!(kept.width() >= 120.0 && kept.height() >= 72.0, "the area is too small to read: {kept:?}");
    let center = |label: &str| text_shapes(&out).iter().find(|(t, ..)| t == label).map_or_else(|| panic!("missing {label}"), |(_, pos, size, ..)| *pos + *size / 2.0);
    let (width_at, height_at) = (center("1280"), center("720"));
    assert!(kept.contains(width_at) && kept.contains(height_at), "the size fields left the area");
    assert!(width_at.x < height_at.x && (width_at.y - height_at.y).abs() < 0.01);

    // Only the Area source has it.
    let out = area_setup(&ctx, &mut area_settings(SourceKind::Display, [200., 150., 1280., 720.]), vec![]);
    let texts: Vec<String> = text_shapes(&out).into_iter().map(|(t, ..)| t).collect();
    assert!(!texts.iter().any(|t| t == &header || t == "200 pt" || t == "1280×720"), "the Area editor shows for another source: {texts:?}");
}

#[test]
fn area_dimensions_move_and_resize_the_area_in_points() {
    let ctx = egui::Context::default();
    theme::install_fonts(&ctx);
    theme::apply(&ctx);
    crate::app::disable_animations(&ctx);
    let (_, _, _, width, height) = crate::app::macos::display_frame(0);
    let mut s = area_settings(SourceKind::Area, [200., 150., 1280., 720.]);
    let field = |out: &egui::FullOutput, label: &str| {
        let texts = text_shapes(out);
        texts.iter().find(|(t, ..)| t == label).map_or_else(|| panic!("missing {label}: {texts:?}"), |(_, pos, size, ..)| *pos + *size / 2.0)
    };
    let button = |pos, pressed| egui::Event::PointerButton {
        pos, pressed, button: egui::PointerButton::Primary, modifiers: egui::Modifiers::NONE,
    };
    let drag = |s: &mut Settings, label: &str, by: egui::Vec2| {
        let pos = field(&area_setup(&ctx, s, vec![]), label);
        area_setup(&ctx, s, vec![egui::Event::PointerMoved(pos), button(pos, true)]);
        let to = pos + by;
        area_setup(&ctx, s, vec![egui::Event::PointerMoved(to)]);
        area_setup(&ctx, s, vec![button(to, false)]);
    };
    let type_into = |s: &mut Settings, label: &str, text: &str| {
        let pos = field(&area_setup(&ctx, s, vec![]), label);
        area_setup(&ctx, s, vec![egui::Event::PointerMoved(pos), button(pos, true)]);
        area_setup(&ctx, s, vec![button(pos, false)]);
        area_setup(&ctx, s, vec![egui::Event::Text(text.into())]);
        area_setup(&ctx, s, vec![egui::Event::Key {
            key: egui::Key::Enter, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::NONE,
        }]);
        area_setup(&ctx, s, vec![]);
    };

    // The corner numbers place the area. Dragging right adds, as does dragging up.
    drag(&mut s, "200 pt", vec2(20., 0.));
    assert_eq!(s.area, [220., 150., 1280., 720.]);
    drag(&mut s, "150 pt", vec2(0., 30.));
    assert_eq!(s.area, [220., 120., 1280., 720.]);

    // The middle numbers set its size, in points.
    type_into(&mut s, "1280", "640");
    assert_eq!(s.area, [220., 120., 640., 720.]);
    type_into(&mut s, "720", "400");
    assert_eq!(s.area, [220., 120., 640., 400.]);

    // The area stays on the display.
    drag(&mut s, "220 pt", vec2(100_000., 0.));
    assert_eq!(s.area[0], width - 640., "the left edge went past the display");
    assert_eq!(s.area[1], 120.);
    let too_wide = format!("{}", width + 500.0);
    type_into(&mut s, "640", &too_wide);
    assert_eq!(s.area[2], width, "the width is capped by the display");
    type_into(&mut s, "400", "2");
    assert_eq!(s.area[3], 8., "a recording needs 8 points");

    // A preset sets the size and keeps the area on the display.
    let preset = [(1280., 720.), (1920., 1080.), (1080., 1080.)].into_iter()
        .find(|(w, h)| *w <= width && *h <= height).expect("no preset fits this display");
    s.area = [width - 100., height - 100., 400., 300.];
    let out = area_setup(&ctx, &mut s, vec![]);
    let label = format!("{}×{}", preset.0 as u64, preset.1 as u64);
    let pos = field(&out, &label);
    area_setup(&ctx, &mut s, vec![egui::Event::PointerMoved(pos), button(pos, true)]);
    area_setup(&ctx, &mut s, vec![button(pos, false)]);
    assert_eq!(s.area, [width - preset.0, height - preset.1, preset.0, preset.1]);
}

#[test]
#[ignore = "writes the Area box model images using Metal"]
fn area_dimensions_crops() {
    use crate::render::{Gpu, gpu::read_texture};
    let gpu = Gpu::headless().unwrap();
    std::fs::create_dir_all(".artifacts").unwrap();
    let (_, _, _, width, height) = crate::app::macos::display_frame(0);
    for dark in [false, true] {
        for (state, area) in [
            ("default", [(width * 0.1).round(), (height * 0.1).round(), 1280., 720.]),
            ("small", [(width * 0.55).round(), (height * 0.5).round(), 400., 300.]),
        ] {
            let ctx = egui::Context::default();
            theme::install_fonts(&ctx);
            theme::apply(&ctx);
            ctx.set_theme(if dark { egui::Theme::Dark } else { egui::Theme::Light });
            crate::app::disable_animations(&ctx);
            let mut s = area_settings(SourceKind::Area, area);
            let (w, h) = (340., 640.);
            let mut renderer = egui_wgpu::Renderer::new(&gpu.device, wgpu::TextureFormat::Rgba8Unorm, Default::default());
            let mut last = None;
            for i in 0..3 {
                let mut input = egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(w, h))),
                    time: Some(i as f64 * 0.1),
                    system_theme: Some(if dark { egui::Theme::Dark } else { egui::Theme::Light }),
                    ..Default::default()
                };
                input.viewports.get_mut(&egui::ViewportId::ROOT).unwrap().native_pixels_per_point = Some(2.0);
                let mut out = ctx.run_ui(input, |ui| {
                    let p = theme::pal(ui);
                    ui.painter().rect_filled(ui.max_rect(), 0, p.sidebar);
                    egui::Frame::NONE.inner_margin(egui::Margin { left: 21, right: 20, top: 20, bottom: 0 }).show(ui, |ui| {
                        let _ = record_settings(ui, &mut s, &mut Devices::default(), None);
                    });
                });
                for (id, deltas) in &out.textures_delta.set {
                    for d in deltas { renderer.update_texture(&gpu.device, &gpu.queue, *id, d); }
                }
                out.textures_delta.clear();
                last = Some(out);
            }
            let out = last.unwrap();
            let ppp = out.pixels_per_point;
            let prims = ctx.tessellate(out.shapes, ppp);
            let (pw, ph) = ((w * ppp) as u32, (h * ppp) as u32);
            let target = gpu.device.create_texture(&wgpu::TextureDescriptor {
                label: None, size: wgpu::Extent3d { width: pw, height: ph, depth_or_array_layers: 1 },
                mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC, view_formats: &[] });
            let view = target.create_view(&Default::default());
            let sd = egui_wgpu::ScreenDescriptor { size_in_pixels: [pw, ph], pixels_per_point: ppp };
            let mut enc = gpu.device.create_command_encoder(&Default::default());
            let extra = renderer.update_buffers(&gpu.device, &gpu.queue, &mut enc, &prims, &sd);
            gpu.queue.submit(extra);
            let bg = theme::palette(dark).window;
            let [r, g, b, _] = bg.to_normalized_gamma_f32();
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: None,
                color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: &view, depth_slice: None, resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color { r: r as f64, g: g as f64, b: b as f64, a: 1.0 }), store: wgpu::StoreOp::Store } })],
                depth_stencil_attachment: None, timestamp_writes: None, occlusion_query_set: None, multiview_mask: None }).forget_lifetime();
            renderer.render(&mut pass, &prims, &sd);
            drop(pass);
            let rgba = read_texture(&gpu, &target, pw, ph, enc);
            image::save_buffer(format!(".artifacts/area-{state}-{}.png", if dark { "dark" } else { "light" }), &rgba, pw, ph, image::ExtendedColorType::Rgba8).unwrap();
        }
    }
}
