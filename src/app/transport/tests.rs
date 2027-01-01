use super::*;
use egui::{Context, Event, FullOutput, Pos2, RawInput, Rect};

fn render(ctx: &Context, width: f32, camera: bool, events: Vec<Event>) -> (FullOutput, Option<Command>) {
    let mut command = None;
    let mut scale = 80.0;
    let output = crate::app::test_frame(ctx, RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(width, 260.0))),
        events,
        ..Default::default()
    }, |ui| {
        clock(ui, "125:34.5", "167:12.0", None);
        widgets::gap(ui, theme::GROUP_GAP);
        command = tools(ui, camera, false, false, &mut scale, 20.0..=400.0);
        assert!(ui.min_rect().width() <= width + 1.0, "{width} {:?}", ui.min_rect());
        assert_eq!(ui.min_rect().height(), CLOCK_H + theme::CONTROL_H + theme::GROUP_GAP);
    });
    (output, command)
}

#[test]
fn toolbar_tooltips_match_the_navigation_bubble() {
    let ctx = Context::default();
    theme::apply(&ctx);
    let mut scale = 80.0;
    let mut time = 0.0;
    let mut render = |events: Vec<Event>| {
        time += 0.1;
        crate::app::test_frame(&ctx, RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(640.0, 260.0))),
            time: Some(time),
            events,
            ..Default::default()
        }, |ui| {
            clock(ui, "125:34.5", "167:12.0", None);
            widgets::gap(ui, theme::GROUP_GAP);
            let _ = tools(ui, true, false, true, &mut scale, 20.0..=400.0);
        })
    };
    render(vec![]);
    let tools_top = CLOCK_H + theme::GROUP_GAP;
    // Loop is the third control: after Play and From the beginning.
    let loop_center = Pos2::new(PLAY_W + theme::CONTROL_H + 2.0 * theme::ROW_GAP + theme::CONTROL_H / 2.0, tools_top + theme::CONTROL_H / 2.0);
    render(vec![Event::PointerMoved(loop_center)]);
    let out = render(vec![Event::PointerMoved(loop_center)]);

    let text = out.shapes.iter().find_map(|s| match &s.shape {
        egui::Shape::Text(t) if t.galley.text() == "Loop playback (L)" => Some(egui::Rect::from_min_size(t.pos, t.galley.size())),
        _ => None,
    }).expect("Loop tooltip text");
    let bubble = out.shapes.iter().find_map(|s| match &s.shape {
        egui::Shape::Rect(r) if r.rect.contains_rect(text) && r.rect.height() < 50. => Some(r.rect),
        _ => None,
    }).expect("Loop tooltip bubble");
    // Same compact padding as the navigation icons, border included.
    assert!((bubble.width() - text.width() - 16.0).abs() <= 1.0, "{bubble:?} {text:?}");
    assert!((bubble.height() - text.height() - 10.0).abs() <= 1.0, "{bubble:?} {text:?}");
    // Centered above the Loop button, not floating at the pointer.
    assert!((bubble.center().x - loop_center.x).abs() <= 1.5, "{bubble:?} {loop_center:?}");
    assert!(bubble.bottom() <= tools_top && bubble.bottom() >= tools_top - 12.0, "{bubble:?} {tools_top}");
}

#[test]
fn resizing_preserves_loop_focus() {
    let ctx = Context::default();
    theme::apply(&ctx);
    let press = |width, key| {
        let event = |pressed| Event::Key {
            key, physical_key: None, pressed, repeat: false, modifiers: egui::Modifiers::NONE,
        };
        let command = render(&ctx, width, true, vec![event(true)]).1;
        render(&ctx, width, true, vec![event(false)]);
        command
    };
    render(&ctx, 640., true, vec![]);
    for _ in 0..3 {
        press(640., egui::Key::Tab);
    }
    render(&ctx, 760., true, vec![]);
    assert_eq!(press(760., egui::Key::Enter), Some(Command::Loop));
}

fn label(out: &FullOutput, name: &str) -> Option<Pos2> {
    out.shapes.iter().find_map(|s| match &s.shape {
        egui::Shape::Text(t) if t.galley.text() == name && !t.galley.elided => Some(t.pos + t.galley.size() / 2.0),
        _ => None,
    })
}

fn clock_bounds(out: &FullOutput) -> Rect {
    let mut bounds = Rect::NOTHING;
    for shape in &out.shapes {
        if let egui::Shape::Text(text) = &shape.shape
            && text.pos.y < CLOCK_H
        {
            bounds = bounds.union(Rect::from_min_size(text.pos, text.galley.size()));
        }
    }
    bounds
}

fn command_edge(out: &FullOutput, name: &str, left: bool) -> Option<f32> {
    out.shapes.iter().find_map(|shape| match &shape.shape {
        egui::Shape::Text(text) if text.galley.text() == name && !text.galley.elided => {
            let button_left = text.pos.x - 32.0;
            Some(if left { button_left } else { button_left + text.galley.size().x + 40.0 })
        }
        _ => None,
    })
}

fn zoom_icons(out: &FullOutput, width: f32) -> Vec<Pos2> {
    let mut centers: Vec<_> = out.shapes.iter().filter_map(|shape| match &shape.shape {
        egui::Shape::Mesh(mesh) if mesh.texture_id != egui::TextureId::default() => {
            let rect = Rect::from_points(&mesh.vertices.iter().map(|v| v.pos).collect::<Vec<_>>());
            (rect.width() == 16.0 && rect.height() == 16.0 && rect.center().x > width - SCALE_WIDTH - 60.).then_some(rect.center())
        }
        _ => None,
    }).collect();
    centers.sort_by(|a, b| a.x.total_cmp(&b.x));
    // With the slider hidden, the last edit action can also be in this area.
    centers.drain(..centers.len().saturating_sub(2));
    centers
}

#[test]
fn transport_preserves_labels_and_fits_the_timeline() {
    let ctx = Context::default();
    theme::apply(&ctx);
    for camera in [false, true] {
        for width in [584.0, 640.0, 760.0, 824.0, 924.0, 1024.0, 1280.0, 1550.0] {
            let (out, _) = render(&ctx, width, camera, vec![]);
            let clock = clock_bounds(&out).center();
            let play = label(&out, "Play").unwrap();
            let split = label(&out, "Split").unwrap();
            let icons = zoom_icons(&out, width);
            assert_eq!(icons.len(), 2, "missing zoom icons at {width}");
            let (minus, plus) = (icons[0], icons[1]);
            assert!((clock.x - width / 2.0).abs() < 1.0);
            assert!(play.x < split.x && (play.y - split.y).abs() < 2.0);
            assert!(minus.x > width - SCALE_WIDTH - 60. && plus.x > width - 40.0);
            assert!((split.y - minus.y).abs() < 2.0 && (minus.y - plus.y).abs() < 2.0);
            let row_center_gap = (CLOCK_H + theme::CONTROL_H) / 2.0 + theme::GROUP_GAP;
            assert!((split.y - clock.y - row_center_gap).abs() < 2.0, "split y {} clock y {} expected {}", split.y, clock.y, row_center_gap);
            let compact = label(&out, "Add").is_some();
            if width == 584.0 && camera { assert!(compact); }
            if width >= 760.0 || !camera { assert!(!compact); }
            assert_eq!(label(&out, "Add zoom").is_some(), !compact);
            assert_eq!(label(&out, "Add mask").is_some(), !compact);
            assert_eq!(label(&out, "Add camera").is_some(), camera && !compact);
        }
    }
}

#[test]
fn editing_commands_have_eight_point_gaps_and_zoom_icons_stay_compact() {
    let ctx = Context::default();
    theme::apply(&ctx);
    let (out, _) = render(&ctx, 1280.0, true, vec![]);
    let labels = ["Split", "Add zoom", "Add mask", "Add camera"];
    for pair in labels.windows(2) {
        let right = command_edge(&out, pair[0], false).unwrap();
        let next = command_edge(&out, pair[1], true).unwrap();
        // Galley bounds can differ fractionally from the allocated button width.
        assert!((next - right - theme::ROW_GAP).abs() < 0.25, "{} to {}: {}", pair[0], pair[1], next - right);
    }
    let icons = zoom_icons(&out, 1280.0);
    assert_eq!(icons.len(), 2);
    assert!((icons[1].x - icons[0].x - theme::CONTROL_H - 2.*theme::DETAIL_GAP - SCALE_WIDTH).abs() < 0.25);
}

#[test]
fn transport_spacing_and_play_size_are_stable() {
    let ctx = Context::default();
    theme::apply(&ctx);
    let (out, _) = render(&ctx, 924.0, false, vec![]);
    let clock = clock_bounds(&out);
    let play = out.shapes.iter().find_map(|shape| match &shape.shape {
        egui::Shape::Rect(r) if r.rect.width() == PLAY_W && r.fill != Color32::TRANSPARENT => Some(r.rect),
        _ => None,
    }).expect("play button");
    assert_eq!(play.size(), vec2(PLAY_W, theme::CONTROL_H));
    assert!((clock.center().y - CLOCK_H / 2.0).abs() < 1.0);
    assert!((command_edge(&out, "Split", true).unwrap() - play.right() - 3.0 * theme::ROW_GAP - 2.0 * theme::CONTROL_H).abs() < 0.25);
    assert_eq!(CLOCK_H, 24.0);
}

#[test]
fn status_fits_beside_the_clock_at_minimum_width() {
    let ctx = Context::default();
    theme::apply(&ctx);
    let message = "This recording has no audio: system audio and the microphone were off.";
    let output = crate::app::test_frame(&ctx, RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(584., 100.))),
        ..Default::default()
    }, |ui| {
        clock(ui, "0:00.0", "0:48.7", Some(message));
        assert_eq!(ui.min_rect().height(), CLOCK_H);
    });
    let mut digits = Rect::NOTHING;
    let mut note = Rect::NOTHING;
    for shape in output.shapes {
        if let egui::Shape::Text(text) = shape.shape {
            let bounds = Rect::from_min_size(text.pos, text.galley.size());
            if text.galley.text() == message {
                assert!(text.galley.elided);
                note = bounds;
            } else {
                digits = digits.union(bounds);
            }
        }
    }
    assert!(note.is_positive() && note.right() + theme::GROUP_GAP <= digits.left() + 1., "{note:?} {digits:?}");
    assert!((digits.center().x - 292.).abs() < 1.);
}

#[test]
fn clock_cells_keep_width_across_digits() {
    let ctx = Context::default();
    theme::apply(&ctx);
    crate::app::test_frame(&ctx, RawInput::default(), |ui| {
        let font = theme::TypeRole::Body.font();
        let digit_w = digit_width(ui, &font);
        for (a, b) in [("0:00.0", "1:11.1"), ("9:59.9", "0:00.0"), ("125:34.5", "888:88.8")] {
            assert_eq!(tabular_width(ui, a, &font, digit_w), tabular_width(ui, b, &font, digit_w), "{a} vs {b}");
        }
    });
}

#[test]
fn transport_pressed_selected_focus_and_disabled_states_are_distinct() {
    fn render(ctx: &Context, state: &str, looping: bool) -> (FullOutput, theme::Palette) {
        let mut palette = None;
        let output = crate::app::test_frame(ctx, RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(640.0, 200.0))),
            ..Default::default()
        }, |ui| {
            palette = Some(pal(ui));
            set_preview(ui, state);
            clock(ui, "0:00.0", "0:48.7", None);
            widgets::gap(ui, theme::GROUP_GAP);
            tools(ui, false, false, looping, &mut 20.0, 20.0..=400.0);
        });
        (output, palette.unwrap())
    }
    let ctx = Context::default();
    theme::apply(&ctx);
    crate::app::disable_animations(&ctx);
    let (pressed, _) = render(&ctx, "pressed", false);
    assert!(pressed.shapes.iter().any(|shape| matches!(&shape.shape,
        egui::Shape::Rect(r) if r.rect.width() == PLAY_W && r.fill != theme::accent() && r.fill != Color32::TRANSPARENT)));
    assert!(pressed.shapes.iter().any(|shape| matches!(&shape.shape,
        egui::Shape::Rect(rect) if rect.fill == theme::accent())));

    let (selected, p) = render(&ctx, "idle", true);
    assert!(selected.shapes.iter().any(|shape| matches!(&shape.shape,
        egui::Shape::Rect(rect) if rect.fill == p.pressed)));
    assert!(!selected.shapes.iter().any(|shape| matches!(&shape.shape,
        egui::Shape::Rect(rect) if rect.rect.width() == theme::CONTROL_H && rect.fill == theme::accent())));

    let (focused, _) = render(&ctx, "focus", false);
    assert!(focused.shapes.iter().any(|shape| matches!(&shape.shape,
        egui::Shape::Rect(r) if r.rect.width() > PLAY_W && r.stroke.color == p.accent_line)));

    let (disabled, _) = render(&ctx, "disabled", false);
    assert!(disabled.shapes.iter().any(|shape| matches!(&shape.shape,
        egui::Shape::Rect(r) if r.rect.width() == PLAY_W && r.fill == p.control)));
    assert!(!disabled.shapes.iter().any(|shape| matches!(&shape.shape,
        egui::Shape::Rect(r) if r.fill == theme::accent())));
}

#[test]
fn loop_keeps_repeat_icon_in_both_states() {
    for looping in [false, true] {
        let ctx = Context::default();
        theme::apply(&ctx);
        crate::app::test_frame(&ctx, RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(100.0, 100.0))),
            ..Default::default()
        }, |ui| {
            let _ = loop_button(ui, looping);
        });
        let has_icon = |slug| ctx.data(|data| {
            data.get_temp::<egui::TextureHandle>(Id::new(("chunk-icon", slug))).is_some()
        });
        assert!(has_icon("arrows-repeat"));
        assert!(!has_icon("checkmark"));
    }
}

#[test]
fn transport_buttons_dispatch_independently() {
    for (width, camera) in [(584., true), (924., false), (1280., true)] {
        let ctx = Context::default();
        theme::apply(&ctx);
        let frame = |events| render(&ctx, width, camera, events);
        let (out, _) = frame(vec![]);
        let center = label(&out, "Play").unwrap();
        let split = label(&out, "Split").unwrap();
        let loop_pos = pos2(
            command_edge(&out, "Split", true).unwrap() - theme::ROW_GAP - theme::CONTROL_H / 2.0,
            split.y,
        );
        let beginning = loop_pos - vec2(theme::CONTROL_H + theme::ROW_GAP, 0.);
        for (pos, expected) in [
            (center, Command::PlayPause),
            (beginning, Command::FromBeginning),
            (split, Command::Split),
            (loop_pos, Command::Loop),
        ] {
            let button = |pressed| Event::PointerButton {
                pos, pressed, button: egui::PointerButton::Primary, modifiers: egui::Modifiers::NONE,
            };
            frame(vec![Event::PointerMoved(pos), button(true)]);
            let (out, command) = frame(vec![button(false)]);
            assert_eq!(command, Some(expected));
            if expected == Command::FromBeginning {
                assert!(out.platform_output.events.iter().any(|event| matches!(
                    event,
                    egui::output::OutputEvent::Clicked(info) if info.label.as_deref() == Some(FROM_BEGINNING)
                )));
            }
        }
    }
}

#[test]
fn zoom_buttons_change_only_the_view_scale_and_stop_at_the_limits() {
    fn frame(ctx: &Context, scale: &mut f32, events: Vec<Event>) -> FullOutput {
        crate::app::test_frame(ctx, RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(924.0, 40.0))),
            events,
            ..Default::default()
        }, |ui| { tools(ui, false, false, false, scale, 20.0..=400.0); })
    }
    fn click(ctx: &Context, scale: &mut f32, increase: bool) {
        let icons = zoom_icons(&frame(ctx, scale, vec![]), 924.0);
        assert_eq!(icons.len(), 2);
        let pos = icons[usize::from(increase)];
        let button = |pressed| Event::PointerButton {
            pos, pressed, button: egui::PointerButton::Primary, modifiers: egui::Modifiers::NONE,
        };
        frame(ctx, scale, vec![Event::PointerMoved(pos), button(true)]);
        frame(ctx, scale, vec![button(false)]);
    }
    let ctx = Context::default();
    theme::apply(&ctx);
    let mut scale = 80.0;
    click(&ctx, &mut scale, true);
    assert_eq!(scale, 100.0);
    click(&ctx, &mut scale, false);
    assert_eq!(scale, 80.0);
    scale = 400.0;
    click(&ctx, &mut scale, true);
    assert_eq!(scale, 400.0);
    scale = 20.0;
    click(&ctx, &mut scale, false);
    assert_eq!(scale, 20.0);
}

#[test]
fn compact_add_menu_dispatches_the_same_commands() {
    for &(expected, _, name, _) in ADD {
        let ctx = Context::default();
        theme::apply(&ctx);
        let frame = |events| render(&ctx, 480.0, true, events);
        let click = |pos| {
            let button = |pressed| Event::PointerButton {
                pos, pressed, button: egui::PointerButton::Primary, modifiers: egui::Modifiers::NONE,
            };
            frame(vec![Event::PointerMoved(pos), button(true)]);
            frame(vec![button(false)]).1
        };
        let (out, _) = frame(vec![]);
        assert_eq!(click(label(&out, "Add").unwrap()), None);
        let (menu, _) = frame(vec![]);
        assert_eq!(click(label(&menu, name).unwrap()), Some(expected));
    }
}
