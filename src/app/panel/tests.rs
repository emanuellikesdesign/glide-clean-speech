use super::*;
use crate::app::{home, test_frame};
use egui::{Context, Event, Key, Modifiers, Pos2};

fn frame(ctx: &Context, events: Vec<Event>, draw: impl FnMut(&mut Ui)) -> egui::FullOutput {
    test_frame(
        ctx,
        egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(WIDTH, 1000.))), events, ..Default::default() },
        draw,
    )
}

fn click(pos: Pos2, mut render: impl FnMut(Vec<Event>)) {
    let button = |pressed| Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
    render(vec![Event::PointerMoved(pos), button(true)]);
    render(vec![button(false)]);
}

fn has_icon(ctx: &Context, slug: &str) -> bool {
    ctx.data(|data| data.get_temp::<egui::TextureHandle>(egui::Id::new(("chunk-icon", slug)))).is_some()
}

#[test]
fn reset_crop_uses_rotate_left() {
    let ctx = Context::default();
    theme::apply(&ctx);
    frame(&ctx, vec![], |ui| {
        begin(ui);
        reset_heading(ui, "Crop");
    });
    assert!(has_icon(&ctx, "arrow-rotate-left"));
    assert!(!has_icon(&ctx, "arrow-u-left-up"));
}

#[test]
fn reset_crop_button_is_square_and_icon_is_inset() {
    let ctx = Context::default();
    theme::apply(&ctx);
    let render = |events| frame(&ctx, events, |ui| {
        begin(ui);
        reset_heading(ui, "Crop");
    });
    let icon_bounds = |output: &egui::FullOutput| {
        let texture = ctx.data(|d| d.get_temp::<egui::TextureHandle>(egui::Id::new(("chunk-icon", "arrow-rotate-left")))).unwrap();
        output.shapes.iter().find_map(|s| match &s.shape {
            egui::Shape::Mesh(m) if m.texture_id == texture.id() => Some(m.calc_bounds()),
            _ => None,
        }).expect("reset icon")
    };

    let output = render(vec![]);
    let center = icon_bounds(&output).center();
    let output = render(vec![Event::PointerMoved(center)]);
    let icon = icon_bounds(&output);
    let p = theme::palette(false);
    let button = output.shapes.iter().find_map(|s| match &s.shape {
        egui::Shape::Rect(r) if r.fill == p.hover && r.rect.contains(icon.center()) => Some(r.rect),
        _ => None,
    }).expect("reset button hover surface");

    assert_eq!(button.size(), vec2(18.0, 18.0), "reset button must be square");
    assert_eq!(icon.size(), vec2(12.0, 12.0), "icon needs proportional inset padding");
    assert_eq!(icon.center(), button.center(), "icon must be centered in the square button");

    let mut reset = false;
    let mut render_click = |events| {
        frame(&ctx, events, |ui| {
            begin(ui);
            reset = reset_heading(ui, "Crop");
        });
    };
    click(icon.center(), |events| {
        render_click(events);
    });
    assert!(reset, "the smaller square button must still reset the crop");
}

#[test]
fn segment_icons_use_semantic_chunk_masks() {
    let ctx = Context::default();
    theme::apply(&ctx);
    for (name, slug) in [
        ("Display", "desktop"),
        ("Window", "window"),
        ("Area", "vector-square"),
        ("iPhone/iPad", "mobile"),
        ("Camera", "video-camera"),
        ("Both", "images"),
        ("Auto", "robot"),
        ("Manual", "hand"),
        ("Cursor", "cursor"),
    ] {
        frame(&ctx, vec![], |ui| icon(ui, pos2(20., 20.), name, false));
        assert!(has_icon(&ctx, slug), "{name} did not paint {slug}");
    }
}

#[test]
fn home_layout() {
    let ctx = Context::default();
    theme::apply(&ctx);
    let out = frame(&ctx, vec![], |ui| {
        ui.add_space(theme::TOOLBAR_H);
        home::record_settings(ui, &mut home::Settings::default(), &mut home::Devices::default(), None);
    });
    let blocks: Vec<_> = out
        .shapes
        .iter()
        .filter_map(|s| match &s.shape {
            egui::Shape::Rect(r) if r.rect.width() == WIDTH => Some((r.rect.top(), r.rect.height())),
            _ => None,
        })
        .collect();
    assert_eq!(blocks, [(91., 66.), (165., 30.), (211., 1.), (373., 1.), (573., 1.)]);
    assert_eq!(blocks[1].0 - (blocks[0].0 + blocks[0].1), 8.);
    for (name, top, h) in
        [("Capture", 68., 15.), ("Sources", 228., 15.), ("Camera", 251., 30.), ("Recording", 390., 15.), ("Desktop", 590., 15.)]
    {
        let center = out
            .shapes
            .iter()
            .find_map(|s| match &s.shape {
                egui::Shape::Text(t) if t.galley.text() == name => Some(t.pos.y + t.galley.size().y / 2.),
                _ => None,
            })
            .unwrap();
        assert!((center - top - h / 2.).abs() <= 0.5, "{name}: {center}");
    }
    assert_eq!(228. - (blocks[1].0 + blocks[1].1), 33.);
}

#[test]
fn camera_custom_edits_both_dimensions_and_paints_one_selected_tab() {
    use crate::project::model::{CameraShape, CameraStyle};
    let ctx = Context::default();
    theme::apply(&ctx);
    let mut camera = CameraStyle { shape: CameraShape::Circle, ..Default::default() };
    let mut render = |events| {
        frame(&ctx, events, |ui| {
            begin(ui);
            camera_look(ui, &mut camera);
        })
    };
    render(vec![]);
    let mut out = None;
    let mode_row = theme::CONTROL_H + theme::ROW_GAP;
    click(pos2(230., 112. + mode_row), |events| out = Some(render(events)));
    let out = out.unwrap();
    let selected = out
        .shapes
        .iter()
        .filter(|s| {
            matches!(&s.shape, egui::Shape::Rect(r)
        if r.rect.height() == 62. && r.stroke.width > 0.)
        })
        .count();
    assert_eq!(selected, 1);
    for _ in 0..12 { render(vec![]); }
    for (x, raw) in [(40., "140"), (135., "91"), (230., "80")] {
        render(vec![]);
        click(pos2(x, 175. + mode_row), |events| {
            render(events);
        });
        render(vec![]);
        render(vec![Event::Text(raw.into())]);
        render(vec![Event::Key { key: Key::Enter, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE }]);
    }
    assert_eq!((camera.width, camera.height), (1.4, 0.91));
    assert_eq!(camera.roundness, 0.4);
}

#[test]
fn free_position_snaps_and_holds_at_edge_midpoints() {
    let ctx = Context::default();
    theme::apply(&ctx);
    let (mut x, mut y) = (0.2, 0.3);
    let mut render = |events| {
        frame(&ctx, events, |ui| {
            begin(ui);
            coordinates(ui, &mut x, &mut y, false);
        });
        (x, y)
    };
    let start = pos2(70., 45.);
    let button = |pos, pressed| Event::PointerButton {
        pos, pressed, button: egui::PointerButton::Primary, modifiers: Modifiers::NONE,
    };
    render(vec![]);
    render(vec![Event::PointerMoved(start), button(start, true)]);
    let top = pos2(WIDTH / 2., 18.);
    for delta in [5., 8., 6.] {
        assert_eq!(render(vec![Event::PointerMoved(top + vec2(delta, delta))]), (0.5, 0.));
    }
    assert!(render(vec![Event::PointerMoved(top + vec2(14., 0.))]).0 > 0.5);
    let corner = pos2(WIDTH - 20., 19.);
    assert_eq!(render(vec![Event::PointerMoved(corner)]), (1., 0.));
    assert_eq!(render(vec![button(corner, false)]), (1., 0.));
}

#[test]
fn nine_anchors_and_slider_endpoints() {
    let ctx = Context::default();
    theme::apply(&ctx);
    let (mut x, mut y, mut v) = (0., 0., 50.);
    for i in 0..11 {
        let mut render = |events| {
            frame(&ctx, events, |ui| {
                begin(ui);
                position(ui, &mut x, &mut y, true);
                slider(ui, "Opacity", &mut v, 25. ..=95., 1., "%");
            });
        };
        render(vec![]);
        if i < 9 {
            let step = (crate::app::shadow::PAD_HEIGHT - 36.) / 2.;
            click(pos2(18. + (i % 3) as f32 * 121.5, 41. + (i / 3) as f32 * step), render);
            assert_eq!((x, y), ((i % 3) as f64 / 2., (i / 3) as f64 / 2.));
        } else {
            click(pos2(if i == 9 { 103. } else { 199. }, 256. - (172. - crate::app::shadow::PAD_HEIGHT)), render);
            assert_eq!(v, if i == 9 { 25. } else { 95. });
        }
    }
}

#[test]
fn value_dropdown_preserves_custom_speeds_until_a_preset_is_chosen() {
    let ctx = Context::default();
    theme::apply(&ctx);
    let render = |value: &mut f64, events| frame(&ctx, events, |ui| {
        begin(ui);
        value_dropdown(ui, "Speed", "combo:clip-speed", value, [1., 2.], |v| format!("{v}×"));
    });
    let mut speed = 1.35;
    let initial = render(&mut speed, vec![]);
    assert!(initial.shapes.iter().any(|s| matches!(&s.shape, egui::Shape::Text(t) if t.galley.text() == "1.35×")));
    click(pos2(145., 15.), |events| { render(&mut speed, events); });
    render(&mut speed, vec![]);
    let open = render(&mut speed, vec![]);
    assert_eq!(speed, 1.35);
    let target = open.shapes.iter().find_map(|s| match &s.shape {
        egui::Shape::Text(t) if t.galley.text() == "2×" => Some(t.visual_bounding_rect().center()),
        _ => None,
    }).unwrap();
    click(target, |events| { render(&mut speed, events); });
    assert_eq!(speed, 2.);
}

#[test]
fn dropdown_selection_and_dismissal() {
    let ctx = Context::default();
    theme::apply(&ctx);
    let mut all = false;
    for select in [false, true] {
        let mut render = |events| {
            frame(&ctx, events, |ui| {
                begin(ui);
                dropdown(ui, "Show", &mut all, &[(false, "Shortcuts only"), (true, "All keys")]);
                assert_eq!(ui.cursor().top(), 38.);
            })
        };
        render(vec![]);
        assert!(has_icon(&ctx, "angle-down"));
        click(pos2(145., 15.), |events| {
            render(events);
        });
        render(vec![]);
        let out = render(vec![]);
        let option = out
            .shapes
            .iter()
            .find_map(|s| match &s.shape {
                egui::Shape::Text(t) if t.galley.text() == "All keys" => Some(t.pos + t.galley.size() / 2.),
                _ => None,
            })
            .unwrap();
        click(if select { option } else { pos2(5., 300.) }, |events| {
            render(events);
        });
        assert_eq!(all, select);
    }
}

#[test]
fn paste_script_without_enabling_recording() {
    let ctx = Context::default();
    theme::apply(&ctx);
    let mut settings = home::TeleprompterSettings::default();
    let mut render = |events| {
        frame(&ctx, events, |ui| {
            home::script_settings(ui, &mut settings);
        });
    };
    render(vec![]);
    click(pos2(30., 330.), &mut render);
    render(vec![Event::Paste("First line\nSecond line".into())]);
    assert_eq!(settings.script, "First line\nSecond line");
    assert!(!settings.enabled);
}

#[test]
fn position_dots_and_switches_show_a_pointing_hand() {
    let ctx = Context::default();
    theme::apply(&ctx);
    let render = |events| frame(&ctx, events, |ui| {
        begin(ui);
        coordinates(ui, &mut 0.5, &mut 0.5, false);
        switch(ui, "Camera", &mut true, true);
        toggle_row(ui, "Fit to file size", &mut false);
    });
    render(vec![]);
    let cursor = |pt| render(vec![Event::PointerMoved(pt)]).platform_output.cursor_icon;
    let shift = 172. - crate::app::shadow::PAD_HEIGHT;
    let row = (crate::app::shadow::PAD_HEIGHT - 36.) / 2.;
    for y in [18., 18. + row, crate::app::shadow::PAD_HEIGHT - 18.] {
        for x in [18., WIDTH / 2., WIDTH - 18.] {
            assert_eq!(cursor(pos2(x, y)), egui::CursorIcon::PointingHand);
        }
    }
    assert_ne!(cursor(pos2(75., 18. + row / 2.)), egui::CursorIcon::PointingHand);
    assert_eq!(cursor(pos2(WIDTH - 18., 233. - shift)), egui::CursorIcon::PointingHand);
    assert_eq!(cursor(pos2(18., 271. - shift)), egui::CursorIcon::PointingHand);
}

#[test]
fn numeric_fields_show_tenths_and_clip_the_fill_to_the_value() {
    let ctx = Context::default();
    theme::apply(&ctx);
    for (value, min, max, unit, fraction) in [
        (10., 10., 80., "%", 0.), (45., 10., 80., "%", 0.5), (80., 10., 80., "%", 1.),
        (25., 0., 40., "%", 0.625), (150., 0., 200., "%", 0.75),
        (180., 0., 360., "°", 0.5), (15., 0., 20., "px", 0.75),
    ] {
        let mut n = value;
        let out = frame(&ctx, vec![], |ui| {
            let rect = block(ui, ROW);
            number(ui, rect, "Amount", &mut n, min..=max, 1., unit);
        });
        let input = Rect::from_min_size(Pos2::ZERO, vec2(WIDTH, ROW));
        let fill = out.shapes.iter().find_map(|s| match &s.shape {
            egui::Shape::Rect(r) if r.rect == input && r.fill.a() < 255 => Some((r, s.clip_rect)),
            _ => None,
        });
        if fraction == 0. {
            assert!(fill.is_none());
        } else {
            let (fill, clip) = fill.unwrap();
            assert_eq!(fill.rect, input);
            assert_eq!(fill.corner_radius, egui::CornerRadius::same(7));
            assert_eq!(clip, input.with_max_x(input.left() + input.width() * fraction));
        }
        let marks: Vec<_> = out.shapes.iter().filter_map(|s| match &s.shape {
            egui::Shape::LineSegment { points, .. } => Some(points),
            _ => None,
        }).collect();
        assert!(marks.is_empty(), "idle numeric field should not draw unit marks");
        assert_eq!(n, value);
    }
}

#[test]
fn slider_thumb_stops_flush_inside_both_ends() {
    for width in [WIDTH, WIDTH - 40.] {
        let ctx = Context::default();
        theme::apply(&ctx);
        let mut value = 50.;
        let mut render = |events| frame(&ctx, events, |ui| {
            ui.set_width(width);
            begin(ui);
            slider(ui, "Opacity", &mut value, 0. ..=100., 1., "%");
        });
        let first = render(vec![]);
        let rail = first.shapes.iter().find_map(|s| match &s.shape {
            egui::Shape::Rect(r) if r.rect.height() == theme::SLIDER_RAIL_H && r.rect.width() > 20. => Some(r.rect),
            _ => None,
        }).unwrap();
        assert_eq!(rail.width(), width - 107. - GAP - 68.);
        for (point, expected) in [(rail.left_center(), "0%"), (rail.right_center(), "100%")] {
            click(point + vec2(if expected == "0%" { 1. } else { -1. }, 0.), |events| { render(events); });
            // Let the spring digits settle before matching the complete value string.
            for _ in 0..120 { render(vec![]); }
            let out = render(vec![]);
            assert!(out.shapes.iter().any(|s| matches!(&s.shape, egui::Shape::Text(t) if t.galley.text() == expected)));
            let thumb = out.shapes.iter().find_map(|s| match &s.shape {
                egui::Shape::Rect(r) if r.rect.size() == vec2(16., 12.) => Some(r.rect),
                _ => None,
            }).unwrap();
            assert!(thumb.left() >= rail.left() && thumb.right() <= rail.right(), "{thumb:?} outside {rail:?}");
            assert_eq!(if expected == "0%" { thumb.left_center() } else { thumb.right_center() }, point);
            let fill = out.shapes.iter().find_map(|s| match &s.shape {
                egui::Shape::Rect(r) if r.fill == theme::accent() && r.rect.height() == 4. => Some(r.rect),
                _ => None,
            });
            assert_eq!(fill, (expected == "100%").then_some(rail.with_max_x(thumb.center().x)));
        }
    }
}

#[test]
fn unchanged_draft_keeps_fractional_precision() {
    let ctx = Context::default();
    theme::apply(&ctx);
    let mut v = 99.125;
    let mut render = |events| {
        frame(&ctx, events, |ui| {
            let rect = block(ui, ROW);
            number(ui, rect, "Distance", &mut v, 0. ..=100., 1., "px");
        });
    };
    render(vec![]);
    click(pos2(249., 15.), &mut render);
    render(vec![]);
    render(vec![Event::Key { key: Key::Enter, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE }]);
    render(vec![]);
    assert_eq!(v, 99.125);
}

#[test]
fn bounded_percent_shows_limits_while_editing_and_clamps_input() {
    let ctx = Context::default();
    theme::apply(&ctx);
    ctx.enable_accesskit();
    let mut value = 45.;
    let mut render = |events| frame(&ctx, events, |ui| {
        let rect = block(ui, ROW);
        number(ui, rect, "Normal", &mut value, 10. ..=80., 1., "%");
    });
    let output = render(vec![]);
    let tree = output.platform_output.accesskit_update.unwrap();
    assert!(tree.nodes.iter().any(|(_, n)| n.label() == Some("Normal")
        && n.min_numeric_value() == Some(10.) && n.max_numeric_value() == Some(80.)));
    click(pos2(100., 15.), |events| { render(events); });
    render(vec![]);
    let output = render(vec![Event::Text("95%".into())]);
    assert!(output.shapes.iter().any(|s| matches!(&s.shape, egui::Shape::Text(t)
        if t.galley.text() == "10% – 80%")));
    render(vec![Event::Key { key: Key::Enter, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE }]);
    assert_eq!(value, 80.);
}

#[test]
fn numeric_entry_commits_or_cancels() {
    let ctx = Context::default();
    theme::apply(&ctx);
    let mut v = 25.;
    for (key, expected) in [(Key::Escape, 25.), (Key::Enter, 85.)] {
        let mut render = |events| {
            frame(&ctx, events, |ui| {
                begin(ui);
                slider(ui, "Opacity", &mut v, 25. ..=95., 1., "%");
            });
        };
        render(vec![]);
        click(pos2(249., 15.), &mut render);
        render(vec![]);
        render(vec![Event::Text("85".into())]);
        render(vec![Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE }]);
        render(vec![]);
        assert_eq!(v, expected);
    }
}
