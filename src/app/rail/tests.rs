use super::*;

#[test]
fn hover_gesture_runs_once_and_respects_reduce_motion() {
    let ctx = egui::Context::default();
    let frame = |time, hovered, duration| {
        let mut progress = 0.;
        crate::app::test_frame(&ctx, egui::RawInput { time: Some(time), ..Default::default() }, |ui| {
            ui.style_mut().animation_time = duration;
            progress = gesture(ui, ui.id(), hovered);
        });
        progress
    };
    assert_eq!(frame(0., true, 0.16), 0.);
    assert!((frame(0.14, true, 0.16) - 0.5).abs() < 0.01);
    assert_eq!(frame(0.30, true, 0.16), 0.);
    assert_eq!(frame(0.42, true, 0.16), 0.);
    frame(0.45, false, 0.16);
    frame(0.48, true, 0.16);
    assert_eq!(frame(0.5, true, 0.), 0.);
    assert_eq!(frame(0.6, true, 0.16), 0.);
}

#[test]
fn setup_toggles_the_active_panel_and_opens_the_other_one() {
    let ctx = egui::Context::default();
    let mut script = false;
    let mut render = |events| {
        let mut hidden = false;
        crate::app::test_frame(&ctx, egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(800., 600.))),
            events, ..Default::default()
        }, |ui| {
            setup(ui, &mut script);
            hidden = setup_hidden(ui);
        });
        (script, hidden)
    };
    assert_eq!(render(vec![]), (false, false));
    for (index, expected) in [(0, (false, true)), (0, (false, false)), (1, (true, false)), (1, (true, true)), (0, (false, false))] {
        let pos = egui::pos2(770., 30. + index as f32 * 38.);
        let click = |pressed| egui::Event::PointerButton {
            pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default(),
        };
        render(vec![egui::Event::PointerMoved(pos), click(true)]);
        assert_eq!(render(vec![click(false)]), expected);
    }
}

#[test]
fn highlight_moves_between_tabs_and_snaps_with_reduced_motion() {
    let ctx = egui::Context::default();
    super::super::theme::apply(&ctx);
    let render = |time, selected, duration| {
        let out = crate::app::test_frame(&ctx, egui::RawInput {
            time: Some(time), ..Default::default()
        }, |ui| {
            ui.style_mut().animation_time = duration;
            ui.spacing_mut().item_spacing.y = 2.;
            highlight(ui, Some(selected));
        });
        out.shapes.iter().find_map(|s| match &s.shape {
            egui::Shape::Rect(r) if r.rect.size() == vec2(36., 36.) => Some(r.rect.top()),
            _ => None,
        }).unwrap()
    };
    let start = render(0., 0, 0.16);
    assert_eq!(render(0.01, 2, 0.16), start);
    let mid = render(0.09, 2, 0.16);
    let end = render(0.2, 2, 0.16);
    assert!(start < mid && mid < end);
    assert_eq!(end - start, 76.);
    assert_eq!(render(0.21, 0, 0.), start);
}

#[test]
fn transcript_tooltip_has_compact_balanced_padding() {
    let ctx = egui::Context::default();
    super::super::theme::apply(&ctx);
    let render = |events| crate::app::test_frame(&ctx, egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(800., 600.))),
        events,
        ..Default::default()
    }, |ui| { editor(ui, None); });
    render(vec![]);
    render(vec![egui::Event::PointerMoved(egui::pos2(774., 178.))]);
    let out = render(vec![]);
    let text = out.shapes.iter().find_map(|s| match &s.shape {
        egui::Shape::Text(t) if t.galley.text() == "Transcript" => Some(egui::Rect::from_min_size(t.pos, t.galley.size())),
        _ => None,
    }).unwrap();
    let frame = out.shapes.iter().find_map(|s| match &s.shape {
        egui::Shape::Rect(r) if r.rect.contains_rect(text) && r.rect.height() < 50. => Some(r.rect),
        _ => None,
    }).unwrap();
    assert!((frame.center() - text.center()).length() <= 1.);
    assert!((frame.width() - text.width() - 16.).abs() <= 1., "{frame:?} {text:?}");
    assert!((frame.height() - text.height() - 10.).abs() <= 1., "{frame:?} {text:?}");
}

#[test]
fn rail_has_equal_top_and_right_insets() {
    for capture in [true, false] {
        let ctx = egui::Context::default();
        let out = crate::app::test_frame(&ctx, egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(800., 600.))),
            ..Default::default()
        }, |ui| {
            if capture { setup(ui, &mut false); } else { editor(ui, None); }
        });
        let rail = out.shapes.iter().find_map(|s| match &s.shape {
            egui::Shape::Rect(r) if r.corner_radius == egui::CornerRadius::same(22) => Some(r.rect),
            _ => None,
        }).unwrap();
        assert_eq!(rail.top(), 800. - rail.right());
        assert_eq!(rail.top(), 8.);
    }
}

#[test]
fn capture_setup_rail_paints_its_navigation_glyphs() {
    let ctx = egui::Context::default();
    super::super::theme::apply(&ctx);
    let out = crate::app::test_frame(&ctx, egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(800., 600.))),
        ..Default::default()
    }, |ui| { setup(ui, &mut false); });
    let painted: std::collections::BTreeSet<_> = out.shapes.iter().filter_map(|s| match &s.shape {
        egui::Shape::Mesh(m) if m.texture_id != egui::TextureId::default() => Some(m.texture_id),
        _ => None,
    }).collect();
    let expected: std::collections::BTreeSet<_> = ["video-camera", "indent"].iter().map(|slug| {
        ctx.data(|d| d.get_temp::<egui::TextureHandle>(egui::Id::new(("chunk-icon", *slug))))
            .unwrap_or_else(|| panic!("rail did not load the {slug} mask")).id()
    }).collect();
    assert_eq!(painted, expected);
}

#[test]
fn editor_rail_paints_the_svg_repo_navigation_glyphs() {
    let ctx = egui::Context::default();
    super::super::theme::apply(&ctx);
    let out = crate::app::test_frame(&ctx, egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(800., 600.))),
        ..Default::default()
    }, |ui| { editor(ui, None); });
    let painted: std::collections::BTreeSet<_> = out.shapes.iter().filter_map(|s| match &s.shape {
        egui::Shape::Mesh(m) if m.texture_id != egui::TextureId::default() => Some(m.texture_id),
        _ => None,
    }).collect();
    let expected: std::collections::BTreeSet<_> = [
        "video", "camera", "volume-high", "indent",
        "align-text-justify", "comments-slash", "cursor", "bolt", "command",
    ].iter().map(|slug| {
        ctx.data(|d| d.get_temp::<egui::TextureHandle>(egui::Id::new(("chunk-icon", *slug))))
            .unwrap_or_else(|| panic!("rail did not load the {slug} mask")).id()
    }).collect();
    assert_eq!(painted, expected);
}

#[test]
fn hover_shows_panel_name_on_the_left_without_a_delay() {
    let ctx = egui::Context::default();
    super::super::theme::apply(&ctx);
    let render = |events| {
        crate::app::test_frame(&ctx, egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(800., 600.))),
            events,
            ..Default::default()
        }, |ui| { editor(ui, None); })
    };
    render(vec![]);
    render(vec![egui::Event::PointerMoved(egui::pos2(774., 74.))]);
    let out = render(vec![]);
    assert_eq!(out.platform_output.cursor_icon, egui::CursorIcon::PointingHand);
    assert!(out.shapes.iter().any(|s| matches!(&s.shape,
        egui::Shape::Text(t) if t.galley.text() == "Camera"
            && t.pos.x + t.galley.size().x < 800. - WIDTH)));
}
