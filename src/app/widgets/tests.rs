use super::*;

#[test]
fn button_ink_is_centered_for_digits_and_descenders() {
    let ctx = egui::Context::default();
    theme::apply(&ctx);
    let mut rows = Vec::new();
    let out = crate::app::test_frame(&ctx, Default::default(), |ui| {
        ui.set_max_width(200.);
        rows.push(("Record", tool_button(ui, Icon::Play, "Record", None).rect));
        rows.push(("Ag", primary(ui, "Ag").rect));
        rows.push(("Cancel", panel::action(ui, "Cancel").rect));
        rows.push(("123", menu_item(ui, "123", false).rect));
    });
    for (label, rect) in rows {
        let center = out.shapes.iter().find_map(|item| match &item.shape {
            egui::Shape::Text(t) if t.galley.text() == label => Some(t.visual_bounding_rect().center().y),
            _ => None,
        }).unwrap();
        assert!((center - rect.center().y).abs() <= 0.5, "{label}: {center} in {rect:?}");
    }
}

#[test]
fn percentage_edits_only_commit_when_the_control_changes() {
    let original = 1.0 / 7.0;
    let mut value = original;
    assert!(!edit_percent(&mut value, |pct| {
        assert_eq!(*pct, original * 100.);
        *pct = pct.round();
        false
    }));
    assert_eq!(value, original);
    assert!(edit_percent(&mut value, |pct| {
        *pct = 125.5;
        true
    }));
    assert_eq!(value, 1.255);
}

#[test]
fn number_labels_keep_integer_zeroes_and_trim_fractional_zeroes() {
    for (value, label) in [(100., "100"), (0., "0"), (0.05, "0.05"), (-1.2, "-1.2"), (9.999, "10")] {
        assert_eq!(format_number(value), label);
    }
}

#[test]
fn scroll_fade_tracks_the_rendered_offset() {
    let ctx = egui::Context::default();
    let frame = |jump| {
        let mut y = 0.;
        let out = crate::app::test_frame(&ctx, egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(280., 200.))),
            ..Default::default()
        }, |ui| {
            inspector_scroll_style(ui);
            scroll_with_fades(ui, egui::ScrollArea::vertical().animated(false), false, |ui, view| {
                y = view.top();
                ui.set_height(600.);
                if jump { ui.scroll_to_rect(ui.min_rect(), Some(egui::Align::BOTTOM)); }
            });
        });
        let scrim = out.shapes.iter().any(|s| matches!(&s.shape,
            egui::Shape::Mesh(m) if m.calc_bounds().top() == 0. && m.calc_bounds().height() == theme::SCRIM_SIZE
        ));
        assert_eq!(scrim, y > 0., "top scrim out of sync with visible offset {y}");
        y
    };
    frame(false);
    frame(true);
    assert!(frame(false) > 0.);
}

#[test]
fn sticky_footer_pins_actions_above_a_scrolling_body() {
    let ctx = egui::Context::default();
    theme::apply(&ctx);
    crate::app::disable_animations(&ctx);
    let mut done = None;
    let mut body_height = 0.;
    let out = crate::app::test_frame(&ctx, egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(240., 180.))),
        ..Default::default()
    }, |ui| {
        let (response, height) = sticky_footer(ui, "footer-test", |ui| {
            primary_sized(ui, "Done", vec2(ui.available_width(), theme::CONTROL_H))
        });
        body_height = height;
        done = Some(response.rect);
        panel_scroll(ui, "body-test", height, true, pal(ui).inspector, |ui| {
            for i in 0..30 {
                ui.label(format!("Row {i}"));
            }
        });
    });
    let done = done.expect("footer");
    assert!((done.bottom() - 180.0).abs() < 0.01, "footer moved: {done:?}");
    assert!((done.height() - theme::CONTROL_H).abs() < 0.01, "footer height: {done:?}");
    assert!((body_height - (180.0 - theme::CONTROL_H - theme::GROUP_GAP)).abs() < 0.01, "body height: {body_height}");
    assert!(out.shapes.iter().any(|shape| matches!(&shape.shape,
        egui::Shape::Text(text) if text.galley.text() == "Done" && done.contains(text.visual_bounding_rect().center())
    )));
}

#[test]
fn scrim_curve_stays_opaque_at_the_edge_and_smooth_to_zero() {
    assert_eq!(scrim_alpha(0.), 1.);
    assert_eq!(scrim_alpha(1.), 0.);
    assert!((scrim_alpha(0.5) - 0.5).abs() < 1e-6);
    assert!(scrim_alpha(0.1) > 0.95, "the clipped edge must be fully covered");
    for t in [0.05, 0.1, 0.2] {
        assert!(scrim_alpha(t) > 1. - t, "edge should stay covered at {t}");
    }
    for t in [0.8, 0.9, 0.95] {
        assert!(scrim_alpha(t) < 1. - t, "tail should taper softly at {t}");
    }
    let mut previous = 1.;
    for i in 1..=100 {
        let alpha = scrim_alpha(i as f32 / 100.);
        assert!(alpha <= previous + 1e-6 && alpha >= 0.);
        previous = alpha;
    }
}

#[test]
fn shared_scrim_matches_the_painted_surface_on_every_overflowing_edge() {
    let ctx = egui::Context::default();
    theme::apply(&ctx);
    let surface = Color32::from_rgb(37, 37, 39);
    let scrims = |out: &egui::FullOutput| -> Vec<_> {
        out.shapes.iter().filter_map(|shape| match &shape.shape {
            egui::Shape::Mesh(mesh) if mesh.vertices.len() == 2 * (SCRIM_STEPS + 1) => {
                Some(mesh.clone())
            }
            _ => None,
        }).collect()
    };
    // Vertical content overflows both edges once scrolled into the middle.
    let out = crate::app::test_frame(&ctx, egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(120., 80.))),
        ..Default::default()
    }, |ui| {
        let area = egui::ScrollArea::vertical().vertical_scroll_offset(40.).animated(false);
        scroll_with_fades_on(ui, area, false, surface, |ui, _| { ui.set_height(300.); });
    });
    let vertical = scrims(&out);
    assert_eq!(vertical.len(), 2, "both vertical edges need a scrim");
    for mesh in &vertical {
        assert_eq!(mesh.calc_bounds().height(), theme::SCRIM_SIZE);
        assert_eq!(mesh.vertices.first().unwrap().color, surface);
        assert_eq!(mesh.vertices.last().unwrap().color.a(), 0);
    }
    assert!(vertical.iter().any(|mesh| (mesh.calc_bounds().top()).abs() < 0.01));
    assert!(vertical.iter().any(|mesh| (mesh.calc_bounds().bottom() - 80.).abs() < 0.01));

    // Horizontal content paints the matching left and right scrims.
    let out = crate::app::test_frame(&ctx, egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(120., 80.))),
        ..Default::default()
    }, |ui| {
        let area = egui::ScrollArea::horizontal().horizontal_scroll_offset(40.).animated(false);
        scroll_with_fades_on(ui, area, true, surface, |ui, _| { ui.set_width(300.); });
    });
    let horizontal = scrims(&out);
    assert_eq!(horizontal.len(), 2, "both horizontal edges need a scrim");
    for mesh in &horizontal {
        assert_eq!(mesh.calc_bounds().width(), theme::SCRIM_SIZE);
        assert_eq!(mesh.vertices.first().unwrap().color, surface);
        assert_eq!(mesh.vertices.last().unwrap().color.a(), 0);
    }
    assert!(horizontal.iter().any(|mesh| (mesh.calc_bounds().left()).abs() < 0.01));
    assert!(horizontal.iter().any(|mesh| (mesh.calc_bounds().right() - 120.).abs() < 0.01));

    // A small offset grows the scrim from the edge instead of dimming the whole strip.
    let out = crate::app::test_frame(&ctx, egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(120., 80.))),
        ..Default::default()
    }, |ui| {
        let area = egui::ScrollArea::vertical().vertical_scroll_offset(4.).animated(false);
        scroll_with_fades_on(ui, area, false, surface, |ui, _| { ui.set_height(300.); });
    });
    let small = scrims(&out);
    assert!(small.iter().any(|mesh| (mesh.calc_bounds().height() - 4.).abs() < 0.01));
}

fn press_key(key: egui::Key) -> egui::Event {
    egui::Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    }
}

fn pointer_button(pos: egui::Pos2, pressed: bool) -> egui::Event {
    egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    }
}

fn render_position_pad(ctx: &egui::Context, point: &mut (f64, f64), events: Vec<egui::Event>) -> egui::FullOutput {
    crate::app::test_frame(ctx, egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(280., 180.))),
        events,
        ..Default::default()
    }, |ui| position_editor(ui, "Position", &mut point.0, &mut point.1, (1.0, 1.0)))
}

fn position_pad_rect(output: &egui::FullOutput) -> egui::Rect {
    output.shapes.iter().find_map(|shape| match &shape.shape {
        egui::Shape::Rect(rect) if (rect.rect.size() - vec2(96.0, 96.0)).length() < 0.01 => Some(rect.rect),
        _ => None,
    }).expect("position pad")
}

fn render_compact_slider(ctx: &egui::Context, value: &mut f64, track_rect: &mut egui::Rect, events: Vec<egui::Event>) -> egui::FullOutput {
    crate::app::test_frame(ctx,
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(120.0, 40.0))),
            events,
            ..Default::default()
        },
        |ui| {
            ui.spacing_mut().slider_width = 96.0;
            ui.spacing_mut().slider_rail_height = theme::SLIDER_RAIL_H;
            let response = ui.add(
                egui::Slider::new(value, 0.0..=1.0)
                    .show_value(false)
                    .trailing_fill(false)
                    .handle_shape(egui::style::HandleShape::Rect { aspect_ratio: theme::SLIDER_KNOB_ASPECT }),
            );
            *track_rect = response.rect;
            repaint_compact_slider(ui, &response, *value, 0.0..=1.0, false, 96.0, false);
            assert!(response.interact_rect.height() >= theme::CONTROL_H);
        },
    )
}

#[test]
fn color_lerp_preserves_premultiplied_endpoints() {
    for color in [Color32::from_white_alpha(30), Color32::from_black_alpha(24), theme::accent()] {
        assert_eq!(lerp_color(Color32::TRANSPARENT, color, 1.0), color);
        assert_eq!(lerp_color(color, Color32::TRANSPARENT, 0.0), color);
    }
    assert_eq!(
        lerp_color(Color32::TRANSPARENT, Color32::from_white_alpha(30), 0.5),
        Color32::from_rgba_premultiplied(15, 15, 15, 15),
    );
}

#[test]
fn title_bar_and_timeline_button_metrics() {
    let ctx = egui::Context::default();
    theme::apply(&ctx);
    let mut tool_rect = None;
    let mut menu_rect = None;
    let mut primary_rect = None;
    let mut menu_elided = true;
    let output = crate::app::test_frame(&ctx, egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(600.0, 100.0))),
        ..Default::default()
    }, |ui| {
        tool_rect = Some(tool_button(ui, Icon::Scissors, "Split", None).rect);
        let (response, elided) = tool_menu_button(ui, "Legacy clamp", 400.0, false);
        menu_rect = Some(response.rect);
        menu_elided = elided;
        primary_rect = Some(primary_tool_button(ui, "Export").rect);
    });
    let text = |label: &str| output.shapes.iter().find_map(|s| match &s.shape {
        egui::Shape::Text(t) if t.galley.text() == label => Some(t),
        _ => None,
    }).unwrap();
    let icon = |icon: Icon| {
        let id = egui::Id::new(("chunk-icon", icon.slug()));
        let texture = ctx.data(|d| d.get_temp::<egui::TextureHandle>(id)).unwrap();
        output.shapes.iter().find_map(|s| match &s.shape {
            egui::Shape::Mesh(m) if m.texture_id == texture.id() => Some(m.calc_bounds()),
            _ => None,
        }).unwrap()
    };

    let tool = tool_rect.unwrap();
    let split = text("Split");
    assert_eq!(tool.size(), vec2(split.galley.size().x + 40.0, theme::CONTROL_H));
    assert_eq!(split.pos.x - tool.left(), 32.0);
    assert_eq!(tool.right() - (split.pos.x + split.galley.size().x), 8.0);
    assert_eq!(split.galley.job.sections[0].format.font_id.family, theme::TypeRole::Button.font().family);
    let scissors = icon(Icon::Scissors);
    assert_eq!(scissors.center().x - tool.left(), 16.0);
    assert_eq!(scissors.width(), 16.0);

    let menu = menu_rect.unwrap();
    let title = text("Legacy clamp");
    let chevron = icon(Icon::AngleDown);
    assert!(!menu_elided);
    assert_eq!(menu.size(), vec2(title.galley.size().x + 40.0, theme::TOOLBAR_BUTTON));
    assert_eq!(title.pos.x - menu.left(), 12.0);
    assert_eq!(chevron.center().x, menu.right() - 14.0);
    assert_eq!(chevron.width(), 12.0);
    assert_eq!(chevron.left() - (title.pos.x + title.galley.size().x), 8.0);
    assert_eq!(menu.right() - chevron.right(), 8.0);

    let primary = primary_rect.unwrap();
    let export = text("Export");
    assert_eq!(primary.size(), vec2(export.galley.size().x + 32.0, theme::TOOLBAR_BUTTON));
    assert!((export.pos.x - primary.left() - 16.0).abs() < 0.01);
    assert_eq!(export.galley.job.sections[0].format.font_id.family, theme::TypeRole::PrimaryButton.font().family);
    assert!(output.shapes.iter().any(|shape| matches!(&shape.shape,
        egui::Shape::Rect(rect) if rect.rect == primary && rect.fill == theme::accent())));
}

#[test]
fn menu_chevrons_flip_on_open_and_close() {
    let ctx = egui::Context::default();
    theme::apply(&ctx);
    crate::app::disable_animations(&ctx);
    let id = egui::Id::new("chevron-test");
    let render = |events| {
        let out = crate::app::test_frame(&ctx, egui::RawInput { events, ..Default::default() }, |ui| {
            let open = egui::Popup::is_id_open(ui.ctx(), id);
            let (button, _) = tool_menu_button(ui, "Recordings", 200., open);
            menu_popup(ui, &button).id(id).show(|ui| { ui.label("Recent"); });
        });
        let texture = ctx.data(|d| d.get_temp::<egui::TextureHandle>(
            egui::Id::new(("chunk-icon", Icon::AngleDown.slug())),
        )).unwrap();
        out.shapes.iter().find_map(|s| match &s.shape {
            egui::Shape::Mesh(m) if m.texture_id == texture.id() => {
                let top = m.vertices.iter().find(|v| v.uv == egui::Pos2::ZERO).unwrap();
                Some(top.pos.y > m.calc_bounds().center().y)
            }
            _ => None,
        }).unwrap()
    };
    assert!(!render(vec![]));
    let pos = pos2(12., 15.);
    for open in [true, false] {
        render(vec![egui::Event::PointerMoved(pos), pointer_button(pos, true)]);
        assert_eq!(render(vec![pointer_button(pos, false)]), open);
        assert_eq!(egui::Popup::is_id_open(&ctx, id), open);
        assert_eq!(render(vec![]), open);
    }
}

#[test]
fn toolbar_menu_button_elides_without_losing_chevron_padding() {
    let ctx = egui::Context::default();
    theme::apply(&ctx);
    let label = "A very long recording title that needs elision";
    for max_width in [120.0, 48.0, 40.0, 37.0, 20.0, 8.0] {
        let mut button = None;
        let mut returned_elided = false;
        let mut ellipsis_width = 0.0;
        let output = crate::app::test_frame(&ctx, egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(600.0, 100.0))),
            ..Default::default()
        }, |ui| {
            ellipsis_width = ui.painter().layout_job(theme::singleline_job(theme::TypeRole::Button, "…", pal(ui).text)).size().x;
            let (response, elided) = tool_menu_button(ui, label, max_width, false);
            button = Some(response.rect);
            returned_elided = elided;
        });
        let rect = button.unwrap();
        let texture = ctx.data(|data| data.get_temp::<egui::TextureHandle>(
            egui::Id::new(("chunk-icon", Icon::AngleDown.slug())),
        )).unwrap();
        let chevron = output.shapes.iter().find_map(|shape| match &shape.shape {
            egui::Shape::Mesh(mesh) if mesh.texture_id == texture.id() => Some(mesh.calc_bounds()),
            _ => None,
        }).unwrap();
        assert!(returned_elided, "max width {max_width}");
        assert_eq!(rect.width(), max_width);
        assert_eq!(rect.height(), theme::TOOLBAR_BUTTON);
        assert!(chevron.left() >= rect.left() - 0.01 && chevron.right() <= rect.right() + 0.01,
            "chevron escaped {rect:?} at {max_width}: {chevron:?}");
        if max_width >= TOOL_MENU_MIN_WIDTH {
            assert_eq!(chevron.width(), TOOL_CHEVRON_SIZE);
            assert_eq!(chevron.right(), rect.right() - TOOL_PAD);
        }

        let title = output.shapes.iter().find_map(|shape| match &shape.shape {
            egui::Shape::Text(text) if text.galley.text() == label => Some(text),
            _ => None,
        });
        let label_room = max_width - TOOL_MENU_CHROME;
        if label_room + 0.01 < ellipsis_width {
            assert!(title.is_none(), "label painted without room for an ellipsis at {max_width}");
        }
        if let Some(title) = title {
            let last = title.galley.rows.last().and_then(|row| row.row.glyphs.last()).map(|glyph| glyph.chr);
            assert!(title.galley.elided);
            assert_eq!(last, Some('…'));
            assert_eq!(title.pos.x, rect.left() + 12.);
            assert!(title.galley.size().x <= label_room + 0.01);
            assert!(title.pos.x + title.galley.size().x + TOOL_PAD <= chevron.left() + 0.01);
        }
    }
}

#[test]
fn toolbar_buttons_keep_quiet_hover_pressed_and_open_paint() {
    let ctx = egui::Context::default();
    theme::apply(&ctx);
    crate::app::disable_animations(&ctx);
    let render = |events, selected| {
        let mut tool = None;
        let mut menu = None;
        let output = crate::app::test_frame(&ctx, egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(400.0, 100.0))),
            events,
            ..Default::default()
        }, |ui| {
            tool = Some(tool_button(ui, Icon::Scissors, "Split", None).rect);
            menu = Some(tool_menu_button(ui, "Recordings", 400.0, selected).0.rect);
        });
        (output, tool.unwrap(), menu.unwrap())
    };
    let (idle, tool, menu) = render(vec![], false);
    let pos = tool.center();
    let (hovered, hovered_tool, _) = render(vec![egui::Event::PointerMoved(pos)], false);
    let (pressed, pressed_tool, _) = render(vec![egui::Event::PointerMoved(pos), pointer_button(pos, true)], false);
    let (open, _, open_menu) = render(vec![], true);
    assert_eq!((hovered_tool.min, hovered_tool.max), (tool.min, tool.max));
    assert_eq!((pressed_tool.min, pressed_tool.max), (tool.min, tool.max));
    assert_eq!((open_menu.min, open_menu.max), (menu.min, menu.max));
    let p = theme::palette(false);
    let fill = |output: &egui::FullOutput, rect: egui::Rect| output.shapes.iter().filter_map(|shape| match &shape.shape {
        egui::Shape::Rect(shape) if shape.rect == rect => Some(shape.fill),
        _ => None,
    }).last();
    assert_eq!(fill(&idle, tool), None);
    assert_eq!(fill(&hovered, tool), Some(p.hover));
    assert_eq!(fill(&pressed, tool), Some(p.pressed));
    assert_eq!(fill(&open, menu), Some(p.pressed));

    let _ = render(vec![pointer_button(pos, false)], false);
    let menu_pos = menu.center();
    let _ = render(vec![egui::Event::PointerMoved(menu_pos), pointer_button(menu_pos, true)], false);
    let (opening, _, opening_menu) = render(vec![pointer_button(menu_pos, false)], false);
    assert_eq!(fill(&opening, opening_menu), Some(p.pressed),
        "the opening release should already use open-menu paint");
}

#[test]
fn inspector_scrollbars_float_without_allocating_width() {
    let ctx = egui::Context::default();
    let _ = crate::app::test_frame(&ctx, Default::default(), |ui| {
        inspector_scroll_style(ui);
        let scroll = ui.spacing().scroll;
        assert!(scroll.floating);
        assert_eq!(scroll.allocated_width(), 0.0);
        assert_eq!(scroll.bar_width, 7.0);
        assert_eq!(scroll.handle_min_length, 24.0);
        assert_eq!(scroll.bar_inner_margin, 4.0);
    });
}

#[test]
fn position_grid_moves_within_available_space_only_on_click() {
    let ctx = egui::Context::default();
    theme::apply(&ctx);
    let mut point = (0.37, 0.41);
    let mut render = |events| {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(280., 120.))),
            events,
            ..Default::default()
        };
        let _ = crate::app::test_frame(&ctx, input, |ui| {
            position_picker(ui, "Position", &mut point.0, &mut point.1, (0.8, 0.6));
            assert!(ui.min_rect().width() <= 280.);
        });
        point
    };
    assert_eq!(render(vec![]), (0.37, 0.41));
    for row in 0..3 {
        for col in 0..3 {
            let pos = egui::pos2(126. + 68. * col as f32, 18. + 30. * row as f32);
            let click = |pressed| egui::Event::PointerButton {
                pos, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE,
            };
            render(vec![egui::Event::PointerMoved(pos), click(true)]);
            assert_eq!(render(vec![click(false)]), (0.4 * col as f64, 0.3 * row as f64));
        }
    }
}

#[test]
fn position_editor_drags_to_arbitrary_points_and_clamps_to_the_pad() {
    let ctx = egui::Context::default();
    theme::apply(&ctx);
    fn render(ctx: &egui::Context, point: &mut (f64, f64), events: Vec<egui::Event>) -> egui::FullOutput {
        crate::app::test_frame(ctx, egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(280., 180.))),
            events,
            ..Default::default()
        }, |ui| {
            position_editor(ui, "Position", &mut point.0, &mut point.1, (1.0, 1.0));
            assert!(ui.min_rect().width() <= 281.0);
        })
    }
    let mut point = (0.37, 0.41);
    let output = render(&ctx, &mut point, vec![]);
    for label in ["X", "Y"] {
        assert!(output.shapes.iter().any(|shape| matches!(&shape.shape,
            egui::Shape::Text(text) if text.galley.text() == label)));
    }
    let pad = position_pad_rect(&output);
    let bounds = pad.shrink(18.0);
    let target = bounds.lerp_inside(vec2(0.23, 0.71));
    let _ = render(&ctx, &mut point, vec![egui::Event::PointerMoved(target), pointer_button(target, true)]);
    let _ = render(&ctx, &mut point, vec![pointer_button(target, false)]);
    assert!((point.0 - 0.23).abs() < 0.02, "x was {}", point.0);
    assert!((point.1 - 0.71).abs() < 0.02, "y was {}", point.1);

    let outside = egui::pos2(bounds.right() + 40.0, bounds.top() - 40.0);
    let _ = render(&ctx, &mut point, vec![egui::Event::PointerMoved(target), pointer_button(target, true)]);
    let _ = render(&ctx, &mut point, vec![egui::Event::PointerMoved(outside)]);
    let _ = render(&ctx, &mut point, vec![pointer_button(outside, false)]);
    assert_eq!(point, (1.0, 0.0));
}

#[test]
fn position_widgets_share_surface_and_knob_geometry() {
    let ctx = egui::Context::default();
    theme::apply(&ctx);
    let p = theme::palette(false);
    let mut point = (0.4, 0.6);
    let picker = crate::app::test_frame(&ctx, egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(280., 120.))),
        ..Default::default()
    }, |ui| {
        position_picker(ui, "Position", &mut point.0, &mut point.1, (0.8, 0.6));
    });
    let pad = crate::app::test_frame(&ctx, egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(280., 180.))),
        ..Default::default()
    }, |ui| position_editor(ui, "Position", &mut point.0, &mut point.1, (1.0, 1.0)));
    let surface = |output: &egui::FullOutput, size: egui::Vec2| output.shapes.iter().find_map(|shape| match &shape.shape {
        egui::Shape::Rect(rect) if (rect.rect.size() - size).length() < 0.01 && rect.stroke.width == 1.0 => {
            Some((rect.corner_radius, rect.stroke))
        }
        _ => None,
    });
    let picker_surface = surface(&picker, vec2(172., 96.)).expect("position grid surface");
    let pad_surface = surface(&pad, vec2(96., 96.)).expect("position pad surface");
    for (radius, stroke) in [picker_surface, pad_surface] {
        assert_eq!(radius, CornerRadius::same(8));
        assert_eq!(stroke.color, p.control_border);
    }
    assert!(picker.shapes.iter().any(|shape| matches!(&shape.shape, egui::Shape::Rect(rect)
        if rect.rect.size() == vec2(172., 96.) && rect.fill == p.field)));
    let pad_rect = pad.shapes.iter().find_map(|shape| match &shape.shape {
        egui::Shape::Rect(rect) if rect.rect.size() == vec2(96., 96.) && rect.fill == p.field => Some(rect.rect),
        _ => None,
    }).expect("position pad fill");
    let guide_under_knob = pad_rect.shrink(18.0).center();
    assert!(!pad.shapes.iter().any(|shape| matches!(&shape.shape, egui::Shape::Circle(circle)
        if (circle.center - guide_under_knob).length() < 0.01 && circle.radius == 2.5
            && circle.fill == p.secondary)), "guide dot shows through the drag handle");
    for output in [&picker, &pad] {
        assert!(output.shapes.iter().any(|shape| matches!(&shape.shape, egui::Shape::Circle(circle)
            if circle.radius == 9.0 && circle.fill == theme::accent())));
        assert!(output.shapes.iter().any(|shape| matches!(&shape.shape, egui::Shape::Circle(circle)
            if circle.radius == 2.5 && circle.fill == theme::ON_YELLOW)));
    }
    assert_eq!(picker.shapes.iter().filter(|shape| matches!(&shape.shape, egui::Shape::Circle(circle)
        if circle.radius == Knob::CENTER_RADIUS && circle.fill == p.secondary)).count(), 8);
    let pad_guides = pad.shapes.iter().filter(|shape| matches!(&shape.shape, egui::Shape::Circle(circle)
        if circle.radius == 2.5 && circle.fill == p.secondary)).count();
    assert_eq!(pad_guides, 8, "the pad shows quiet guide dots except under the knob");
    assert!(!pad.shapes.iter().any(|shape| matches!(&shape.shape, egui::Shape::Circle(circle)
        if circle.radius == 9.0 && circle.fill == p.pressed)), "the pad should not draw full-size idle knobs");
}

#[test]
fn position_and_size_fields_share_gutters_and_fill_the_row() {
    let ctx = egui::Context::default();
    theme::apply(&ctx);
    for width in [super::super::panel::WIDTH, 220.] {
        let output = crate::app::test_frame(&ctx, egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(width, 300.))),
            ..Default::default()
        }, |ui| {
            position_and_size_editor(ui, &mut 0.1, &mut 0.2, &mut 0.5, &mut 0.5, 0.1);
        });
        let mut rects = output.shapes.iter().filter_map(|shape| match &shape.shape {
            egui::Shape::Rect(r) => Some(r),
            _ => None,
        });
        let pad = rects.find(|r| (r.rect.width() - width).abs() < 0.01
            && (r.rect.height() - crate::app::shadow::PAD_HEIGHT).abs() < 0.01).unwrap().rect;
        let fields: Vec<_> = rects.filter(|r| r.rect.height() == theme::CONTROL_H && r.fill.a() == 255)
            .map(|r| r.rect).collect();
        let [x, y, w, h] = fields[..] else { panic!("{fields:?}") };
        assert_eq!(h.left() - w.right(), theme::ROW_GAP);
        assert_eq!(x.left(), pad.left());
        assert_eq!(y.left() - x.right(), theme::ROW_GAP);
        assert_eq!(x.top(), y.top());
        assert_eq!(w.top() - x.bottom(), theme::ROW_GAP);
        assert_eq!(w.left(), pad.left());
        assert_eq!([y.right(), h.right()], [width; 2]);
    }
}

#[test]
fn control_pair_and_camera_shape_rows_use_their_measured_gutters() {
    let ctx = egui::Context::default();
    theme::apply(&ctx);
    let mut parent_spacing = egui::Vec2::ZERO;
    let output = crate::app::test_frame(&ctx, egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(280., 80.))),
        ..Default::default()
    }, |ui| {
        ui.spacing_mut().item_spacing = vec2(3., 17.);
        control_pair(ui, |cols| {
            scrub(&mut cols[0], "Width", &mut 0.25, 0.0..=1.0, "%");
            scrub(&mut cols[1], "Height", &mut 0.5, 0.0..=1.0, "%");
        });
        parent_spacing = ui.spacing().item_spacing;
    });
    assert_eq!(parent_spacing, vec2(3., 17.), "control_pair changed its parent's spacing");
    let mut fields: Vec<_> = output.shapes.iter().filter_map(|shape| match &shape.shape {
        egui::Shape::Rect(rect) if rect.rect.height() == theme::CONTROL_H && rect.fill.a() == 255 => {
            Some(rect.rect)
        }
        _ => None,
    }).collect();
    fields.sort_by(|a, b| a.left().total_cmp(&b.left()));
    let [left, right] = fields[..] else { panic!("unexpected pair fields: {fields:?}") };
    assert_eq!(left.width(), 136.);
    assert_eq!(right.left() - left.right(), theme::ROW_GAP);
    assert_eq!(right.right(), 280.);

    let mut camera = crate::project::model::CameraStyle::default();
    let output = crate::app::test_frame(&ctx, egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(280., 800.))),
        ..Default::default()
    }, |ui| {
        ui.set_width(super::super::panel::WIDTH);
        camera_look(ui, &mut camera);
    });
    for label in ["Circle", "Squircle", "Custom", "Normal", "In zoom", "Shadow"] {
        assert!(output.shapes.iter().any(|s| matches!(&s.shape, egui::Shape::Text(t) if t.galley.text() == label)), "missing {label}");
    }
    assert!(output.shapes.iter().any(|s| matches!(&s.shape, egui::Shape::Rect(r)
        if r.rect.size() == vec2(super::super::panel::WIDTH, 66.))));
}

#[test]
fn position_pad_clicks_near_guides_align_exactly_and_drag_stays_free() {
    let ctx = egui::Context::default();
    theme::apply(&ctx);
    let mut point = (0.31, 0.37);
    let output = render_position_pad(&ctx, &mut point, vec![]);
    let pad = position_pad_rect(&output);
    let bounds = pad.shrink(18.0);
    let click = |ctx: &egui::Context, point: &mut (f64, f64), pos| {
        let _ = render_position_pad(ctx, point, vec![egui::Event::PointerMoved(pos), pointer_button(pos, true)]);
        let _ = render_position_pad(ctx, point, vec![pointer_button(pos, false)]);
    };

    let bottom_right = bounds.lerp_inside(vec2(1.0, 1.0));
    let near_bottom_right = bottom_right + vec2(-5.0, 4.0);
    click(&ctx, &mut point, near_bottom_right);
    assert_eq!(point, (1.0, 1.0), "clicking near the bottom-right dot should align exactly");

    let middle_left = bounds.lerp_inside(vec2(0.0, 0.5));
    let near_middle_left = middle_left + vec2(4.0, -5.0);
    click(&ctx, &mut point, near_middle_left);
    assert_eq!(point, (0.0, 0.5), "clicking near the middle-left dot should align exactly");

    let top_center = bounds.lerp_inside(vec2(0.5, 0.0));
    let press = top_center + vec2(3.0, 4.0);
    let target = bounds.lerp_inside(vec2(0.27, 0.63));
    let _ = render_position_pad(&ctx, &mut point, vec![egui::Event::PointerMoved(press), pointer_button(press, true)]);
    let _ = render_position_pad(&ctx, &mut point, vec![egui::Event::PointerMoved(target)]);
    let _ = render_position_pad(&ctx, &mut point, vec![pointer_button(target, false)]);
    assert!((point.0 - 0.27).abs() < 0.02, "x was {}", point.0);
    assert!((point.1 - 0.63).abs() < 0.02, "y was {}", point.1);
}

#[test]
fn position_pad_hover_and_focus_use_shared_rings_and_keyboard_nudging() {
    let ctx = egui::Context::default();
    theme::apply(&ctx);
    let p = theme::palette(false);
    let mut point = (0.5, 0.5);
    let idle = render_position_pad(&ctx, &mut point, vec![]);
    let pad = position_pad_rect(&idle);
    let hovered = render_position_pad(&ctx, &mut point, vec![egui::Event::PointerMoved(pad.center())]);
    assert!(hovered.shapes.iter().any(|shape| matches!(&shape.shape, egui::Shape::Circle(circle)
        if circle.radius == 11.0 && circle.stroke.width == 1.5 && circle.stroke.color == p.text)));
    let _ = render_position_pad(&ctx, &mut point, vec![pointer_button(pad.center(), true)]);
    let _ = render_position_pad(&ctx, &mut point, vec![pointer_button(pad.center(), false)]);
    let key = |pressed| egui::Event::Key {
        key: egui::Key::ArrowLeft,
        physical_key: None,
        pressed,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    };
    let before = point.0;
    let held = render_position_pad(&ctx, &mut point, vec![key(true)]);
    let _ = render_position_pad(&ctx, &mut point, vec![key(false)]);
    assert!(point.0 < before, "left arrow did not nudge the position");
    assert!(held.shapes.iter().any(|shape| matches!(&shape.shape, egui::Shape::Rect(rect)
        if (rect.rect.size() - vec2(100.0, 100.0)).length() < 0.01
            && rect.stroke.width == 1.5
            && rect.stroke.color == p.accent_line)));
}

#[test]
fn position_pad_noop_knob_click_preserves_the_exact_model_value() {
    let ctx = egui::Context::default();
    theme::apply(&ctx);

    let original = (0.37, 0.41);
    let mut point = original;
    let output = render_position_pad(&ctx, &mut point, vec![]);
    let knob = output.shapes.iter().find_map(|shape| match &shape.shape {
        egui::Shape::Circle(circle) if circle.radius == Knob::RADIUS && circle.fill == theme::accent() => {
            Some(circle.center)
        }
        _ => None,
    }).expect("current position knob");
    render_position_pad(&ctx, &mut point, vec![egui::Event::PointerMoved(knob), pointer_button(knob, true)]);
    render_position_pad(&ctx, &mut point, vec![pointer_button(knob, false)]);
    render_position_pad(&ctx, &mut point, vec![]);
    assert_eq!(point, original, "a no-op knob click wrote f32 conversion noise");
}

#[test]
fn scrub_keeps_labels_and_units_apart_at_half_width() {
    let ctx = egui::Context::default();
    theme::apply(&ctx);
    for (label, unit) in [("Distance", " px"), ("Intensity", "%"), ("In zoom", "%")] {
        let output = crate::app::test_frame(&ctx, Default::default(), |ui| {
            ui.set_width(136.);
            scrub(ui, label, &mut 99.99, 0.0..=100.0, unit);
        });
        let field = output.shapes.iter().find_map(|s| match &s.shape {
            egui::Shape::Rect(r) if r.rect.size() == vec2(136., 30.) => Some(r),
            _ => None,
        }).unwrap();
        assert_eq!(field.corner_radius, CornerRadius::same(6));
        let bounds = |text: &str| output.shapes.iter().find_map(|s| match &s.shape {
            egui::Shape::Text(t) if t.galley.text() == text => Some(egui::Rect::from_min_size(t.pos, t.galley.size())),
            _ => None,
        }).unwrap();
        let name = bounds(label);
        let value = bounds(&format!("99.99{unit}"));
        assert_eq!(name.left(), field.rect.left() + 8.);
        assert!(name.right() + 4. <= value.left());
        assert!((value.right() - field.rect.right() + 8.).abs() < 1.);
    }
}

#[test]
fn numeric_hints_and_input_use_the_displayed_units() {
    assert_eq!(range_text(&(-3. ..=3.), " st"), "-3 st – 3 st");
    assert_eq!(range_text(&(0.5 ..=2.), "×"), "0.5× – 2×");
    assert_eq!(range_text(&(0. ..=0.), "%"), "Fixed at 0%");
    assert_eq!(parse_field_number("−1.5 st", " st"), Some(-1.5));
    assert_eq!(parse_field_number(" 80% ", "%"), Some(80.));
    assert_eq!(parse_field_number("80px", "%"), None);
    assert_eq!(parse_field_number("NaN", ""), None);
    assert_eq!(parse_field_number("inf MB", " MB"), None);
}

#[test]
fn scrub_scale_fills_the_whole_field_and_grows_marks_on_hover() {
    let ctx = egui::Context::default();
    theme::apply(&ctx);
    ctx.all_styles_mut(|style| style.animation_time = 0.16);
    let input = egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(136., theme::CONTROL_H));
    let render = |time: f64, events| {
        let mut output = crate::app::test_frame(&ctx, egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, input.size())),
            time: Some(time),
            events,
            ..Default::default()
        }, |ui| {
            ui.set_width(input.width());
            scrub(ui, "Width", &mut 25., 0.0..=100.0, "%");
        });
        output.textures_delta.clear();
        output
    };
    let vertical_marks = |output: &egui::FullOutput| -> Vec<(f32, u8)> {
        output.shapes.iter().filter_map(|s| match &s.shape {
            egui::Shape::LineSegment { points, stroke }
                if points[0].x == points[1].x
                    && input.x_range().contains(points[0].x)
                    && stroke.width == 1.0 =>
            {
                Some(((points[0].y - points[1].y).abs(), stroke.color.a()))
            }
            _ => None,
        }).collect()
    };

    let idle = render(0.0, vec![]);
    let fill = idle.shapes.iter().find_map(|s| match &s.shape {
        egui::Shape::Rect(r) if r.rect == input && r.fill.a() < 255 => Some((r, s.clip_rect)),
        _ => None,
    }).unwrap();
    assert_eq!(fill.0.corner_radius, CornerRadius::same(6));
    assert_eq!(fill.1, input.with_max_x(input.left() + input.width() * 0.25));
    assert!(vertical_marks(&idle).is_empty(), "idle scrub field should stay clean");

    // The tallest mark is the center one; the other eight share a height.
    let ends = |marks: &[(f32, u8)]| {
        let shortest = marks.iter().copied().fold((f32::MAX, 0u8), |a, b| if b.0 < a.0 { b } else { a });
        let tallest = marks.iter().copied().fold((f32::MIN, 0u8), |a, b| if b.0 > a.0 { b } else { a });
        (shortest, tallest)
    };
    // Each mark fades in over its first 3 points and out over its last 3.
    let check_fade = |marks: &[(f32, u8)]| {
        for (h, a) in marks {
            let expected = (46. * (h / 3.).min(1.)).round() as i32;
            assert!((i32::from(*a) - expected).abs() <= 1, "mark {h} pt tall should have alpha {expected}, not {a}");
        }
    };

    let center = input.center();
    let mut now = 0.01;
    let start = vertical_marks(&render(now, vec![egui::Event::PointerMoved(center)]));
    assert!(start.iter().all(|(h, _)| *h < 2.), "marks should start as dots: {start:?}");
    // Draw one frame at a time, the way the app does.
    let mut heights = Vec::new();
    for _ in 0..24 {
        now += 1. / 60.;
        let marks = vertical_marks(&render(now, vec![]));
        assert_eq!(marks.len(), 9, "hovered scrub field should draw every unit mark");
        check_fade(&marks);
        heights.push(ends(&marks).1 .0);
    }
    assert!(heights.windows(2).all(|w| w[0] <= w[1]), "marks should only grow: {heights:?}");
    let growing = heights.iter().filter(|h| **h > 2.4 && **h < 9.6).count();
    assert!(growing >= 5, "the center mark should be seen growing for several frames: {heights:?}");
    let marks = vertical_marks(&render(now, vec![]));
    assert_eq!(ends(&marks), ((8.5, 46), (12., 46)), "settled marks: {marks:?}");
    for shape in &render(now, vec![]).shapes {
        if let egui::Shape::LineSegment { points, .. } = &shape.shape {
            assert!((points[0].y + points[1].y) / 2. == input.center().y);
        }
    }

    let away = input.center() + vec2(0., input.height() + 10.);
    now += 1. / 60.;
    render(now, vec![egui::Event::PointerMoved(away)]);
    let mut frames = 1;
    loop {
        let marks = vertical_marks(&render(now + frames as f64 / 60., vec![]));
        if marks.is_empty() {
            break;
        }
        check_fade(&marks);
        assert!(marks.iter().all(|(h, a)| *h < 3. || *a == 46), "only marks under 3 points should fade: {marks:?}");
        assert!(frames < 18, "marks should fold away within three tenths of a second");
        frames += 1;
    }

    ctx.all_styles_mut(|style| style.animation_time = 0.0);
    let reduced = render(1.0, vec![egui::Event::PointerMoved(center)]);
    assert_eq!(vertical_marks(&reduced).len(), 9, "reduced motion should show marks immediately");
}

#[test]
fn unit_marks_fold_from_the_height_they_reached() {
    let ctx = egui::Context::default();
    theme::apply(&ctx);
    ctx.all_styles_mut(|style| style.animation_time = 0.16);
    let input = egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(136., theme::CONTROL_H));
    let mut value = 25.;
    let mut now = 0.;
    let mut tallest = |events| {
        now += 1. / 60.;
        let output = crate::app::test_frame(&ctx, egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, input.size())),
            time: Some(now),
            events,
            ..Default::default()
        }, |ui| {
            ui.set_width(input.width());
            scrub(ui, "Width", &mut value, 0.0..=100.0, "%");
        });
        output.shapes.iter().filter_map(|s| match &s.shape {
            egui::Shape::LineSegment { points, .. } if points[0].x == points[1].x => {
                Some((points[0].y - points[1].y).abs())
            }
            _ => None,
        }).fold(0., f32::max)
    };
    let center = input.center();
    let mut reached = 0.;
    for _ in 0..4 {
        reached = tallest(vec![egui::Event::PointerMoved(center)]);
    }
    assert!(reached > 1.5 && reached < 9.6, "marks should still be growing: {reached}");
    let away = input.center() + vec2(0., input.height() + 10.);
    let mut previous = reached;
    for _ in 0..30 {
        let height = tallest(vec![egui::Event::PointerMoved(away)]);
        assert!(height <= previous && previous - height < reached * 0.2, "fold jumped from {previous} to {height}");
        previous = height;
    }
    assert_eq!(previous, 0.);
}

#[test]
fn scrub_field_drags_from_label_and_commits_typed_percent_on_enter() {
    use egui::{Event, Key, Modifiers, PointerButton, RawInput, pos2};
    let ctx = egui::Context::default();
    theme::apply(&ctx);
    let render = |value: &mut f64, events| {
        crate::app::test_frame(&ctx, RawInput { events, ..Default::default() }, |ui| {
            ui.set_width(136.);
            scrub_percent(ui, "Width", value, 0.25, 2.);
            assert!(ui.min_rect().width() <= 137.);
        });
    };
    let button = |pos, pressed| Event::PointerButton {
        pos, pressed, button: PointerButton::Primary, modifiers: Modifiers::NONE,
    };
    let mut value = 0.456789;
    render(&mut value, vec![]);
    assert_eq!(value, 0.456789);
    let start = pos2(18., 15.);
    let end = start + vec2(32., 0.);
    render(&mut value, vec![Event::PointerMoved(start), button(start, true)]);
    render(&mut value, vec![Event::PointerMoved(end)]);
    render(&mut value, vec![button(end, false)]);
    assert!(value > 0.6);
    let dragged = value;
    render(&mut value, vec![button(end, true)]);
    render(&mut value, vec![button(end, false)]);
    render(&mut value, vec![]);
    render(&mut value, vec![Event::Text("125".into())]);
    assert_eq!(value, dragged);
    render(&mut value, vec![Event::Key {
        key: Key::Enter, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE,
    }]);
    assert_eq!(value, 1.25);
}

#[test]
fn scrub_escape_discards_the_draft_on_escape_and_the_next_empty_frame() {
    let ctx = egui::Context::default();
    theme::apply(&ctx);
    let mut value = 0.456789;
    let render = |value: &mut f64, events| {
        crate::app::test_frame(&ctx, egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(136., 30.))),
            events,
            ..Default::default()
        }, |ui| {
            ui.set_width(136.);
            scrub_percent(ui, "Width", value, 0.25, 2.);
        });
    };
    let field = egui::pos2(68., 15.);
    render(&mut value, vec![]);
    render(&mut value, vec![egui::Event::PointerMoved(field), pointer_button(field, true)]);
    render(&mut value, vec![pointer_button(field, false)]);
    render(&mut value, vec![]);
    render(&mut value, vec![egui::Event::Text("125".into())]);
    assert_eq!(value, 0.456789, "typing must not update the project");
    render(&mut value, vec![press_key(egui::Key::Escape)]);
    assert_eq!(value, 0.456789, "Escape must cancel immediately");
    render(&mut value, vec![]);
    assert_eq!(value, 0.456789, "Escape must not commit on the following frame");
}

#[test]
fn scrub_noop_enter_and_click_away_preserve_exact_values() {
    let run = |initial: f64, click_away: bool| {
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        let mut value = initial;
        let render = |value: &mut f64, events| {
            let mut other = egui::Rect::NOTHING;
            let output = crate::app::test_frame(&ctx, egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(200., 100.))),
                events,
                ..Default::default()
            }, |ui| {
                ui.set_width(136.);
                scrub_percent(ui, "Width", value, 0.25, 2.);
                other = ui.button("Other").rect;
            });
            (output, other)
        };
        let (_, other) = render(&mut value, vec![]);
        let field = egui::pos2(68., 15.);
        render(&mut value, vec![egui::Event::PointerMoved(field), pointer_button(field, true)]);
        render(&mut value, vec![pointer_button(field, false)]);
        render(&mut value, vec![]);
        if click_away {
            let other = other.center();
            render(&mut value, vec![egui::Event::PointerMoved(other), pointer_button(other, true)]);
            render(&mut value, vec![pointer_button(other, false)]);
        } else {
            render(&mut value, vec![press_key(egui::Key::Enter)]);
        }
        render(&mut value, vec![]);
        assert_eq!(value, initial, "no-op commit changed the value (click_away: {click_away})");
    };
    for initial in [0.456789, 3.0] {
        run(initial, false);
        run(initial, true);
    }
}

#[test]
fn mirror_switch_changes_only_camera_orientation() {
    let ctx = egui::Context::default();
    theme::apply(&ctx);
    let mut camera = crate::project::model::CameraStyle::default();
    let before = camera;
    let mut render = |events| crate::app::test_frame(&ctx, egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(280., 800.))),
        events,
        ..Default::default()
    }, |ui| { camera_look(ui, &mut camera); });
    let out = render(vec![]);
    assert!(out.shapes.iter().any(|s| matches!(&s.shape, egui::Shape::Text(t)
        if t.galley.text() == "Mirrored" && t.pos.y < theme::CONTROL_H)));
    let pos = egui::pos2(262., theme::CONTROL_H / 2.);
    render(vec![egui::Event::PointerMoved(pos), pointer_button(pos, true)]);
    render(vec![pointer_button(pos, false)]);
    assert_eq!(camera, crate::project::model::CameraStyle { mirror: !before.mirror, ..before });
}

#[test]
fn camera_shapes_fit_without_changing_project_values() {
    let ctx = egui::Context::default();
    theme::apply(&ctx);
    for shape in crate::project::model::CameraShape::ALL {
        let mut c = crate::project::model::CameraStyle { shape, size: 0.333, border: 2.5, ..Default::default() };
        let _ = crate::app::test_frame(&ctx, egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(280., 800.))),
            ..Default::default()
        }, |ui| {
            assert!(!camera_look(ui, &mut c));
            assert!(ui.min_rect().width() <= 281.);
        });
    }
}

#[test]
fn panel_gaps_follow_the_relationship_between_elements() {
    let ctx = egui::Context::default();
    theme::apply(&ctx);
    for width in [220., 280.] {
        let _ = crate::app::test_frame(&ctx, Default::default(), |ui| {
            ui.set_width(width);
            panel_spacing(ui);
            let title = heading_text(ui, "Title");
            let description_response = description(ui, "This description wraps onto another line in a narrow inspector.");
            assert_eq!(description_response.rect.top() - title.rect.bottom(), theme::ROW_GAP);
            let control = ui.button("Control").rect;
            assert_eq!(control.top() - description_response.rect.bottom(), theme::ROW_GAP);
            let detail = description(ui, "Detail");
            assert_eq!(detail.rect.top() - control.bottom(), theme::ROW_GAP);
            gap(ui, theme::GROUP_GAP);
            let group = ui.button("Group").rect;
            assert_eq!(group.top() - detail.rect.bottom(), theme::GROUP_GAP);
            gap(ui, theme::SECTION_GAP);
            let section = ui.button("Section").rect;
            assert_eq!(section.top() - group.bottom(), theme::SECTION_GAP);
        });
    }
}

#[test]
fn divider_keeps_sixteen_points_on_both_sides() {
    let ctx = egui::Context::default();
    for spacing in [4., 8.] {
        let mut bounds = (0., 0.);
        let output = crate::app::test_frame(&ctx, Default::default(), |ui| {
            ui.spacing_mut().item_spacing.y = spacing;
            bounds.0 = ui.label("Above").rect.bottom();
            panel_divider(ui);
            bounds.1 = ui.label("Below").rect.top();
        });
        let y = output.shapes.iter().find_map(|shape| match &shape.shape {
            egui::Shape::LineSegment { points, .. } => Some(points[0].y),
            _ => None,
        }).expect("panel divider");
        assert_eq!((y - bounds.0, bounds.1 - y), (16., 16.));
    }
}

#[test]
fn horizontal_gap_includes_automatic_item_spacing() {
    let ctx = egui::Context::default();
    for spacing in [4.0, 8.0] {
        let _ = crate::app::test_frame(&ctx, egui::RawInput::default(), |ui| {
            ui.spacing_mut().item_spacing.x = spacing;
            ui.horizontal(|ui| {
                let left = ui.label("Before").rect.right();
                gap_x(ui, theme::SECTION_GAP);
                let right = ui.label("After").rect.left();
                assert_eq!(right - left, theme::SECTION_GAP);
            });
        });
    }
}

#[test]
fn controls_keep_their_bounds_on_hover_press_and_selection() {
    let ctx = egui::Context::default();
    theme::apply(&ctx);
    let render_flat = |events, selected| {
        let mut bounds = None;
        let _ = crate::app::test_frame(&ctx,
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(320.0, 100.0))),
                events,
                ..Default::default()
            },
            |ui| {
                bounds = Some(flat_button(ui, "Recordings", Some(Icon::AngleDown), selected).rect);
            },
        );
        bounds.unwrap()
    };
    let idle = render_flat(vec![], false);
    let pos = idle.center();
    let hovered = render_flat(vec![egui::Event::PointerMoved(pos)], false);
    let pressed = render_flat(vec![egui::Event::PointerMoved(pos), pointer_button(pos, true)], false);
    let selected = render_flat(vec![pointer_button(pos, false)], true);
    assert_eq!((hovered.min, hovered.max), (idle.min, idle.max));
    assert_eq!((pressed.min, pressed.max), (idle.min, idle.max));
    assert_eq!((selected.min, selected.max), (idle.min, idle.max));

    let render_menu = |selected| {
        let mut bounds = None;
        let _ = crate::app::test_frame(&ctx, egui::RawInput::default(), |ui| {
            ui.allocate_ui(vec2(240.0, 100.0), |ui| {
                bounds = Some(menu_item(ui, "Window", selected).rect);
            });
        });
        bounds.unwrap()
    };
    let menu_idle = render_menu(false);
    let menu_selected = render_menu(true);
    assert_eq!((menu_selected.min, menu_selected.max), (menu_idle.min, menu_idle.max));
}

#[test]
fn menus_share_inset_row_height_gap_and_trailing_column() {
    let ctx = egui::Context::default();
    theme::install_fonts(&ctx);
    theme::apply(&ctx);
    let mut rows = Vec::new();
    let mut radio = 1;
    let mut check = true;
    let output = crate::app::test_frame(&ctx, egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(600., 400.))),
        ..Default::default()
    }, |ui| {
        let frame = menu_frame(ui);
        assert_eq!(frame.inner_margin, egui::Margin::same(MENU_INSET));
        frame.show(ui, |ui| {
            menu_contents(ui, MENU_W);
            rows.push(menu_item(ui, "Selected", true).rect);
            rows.push(menu_item(ui, "Other", false).rect);
            rows.push(menu_radio(ui, "Radio", &mut radio, 1).rect);
            rows.push(menu_checkbox(ui, "Check", &mut check).rect);
        });
    });
    assert_eq!(rows.len(), 4);
    let width = MENU_W - 2.0 * f32::from(MENU_INSET) - 2.0;
    for (i, row) in rows.iter().enumerate() {
        assert_eq!(row.width(), width, "row {i}");
        assert_eq!(row.height(), 26.0, "row {i}");
        if let Some(previous) = i.checked_sub(1).map(|j| rows[j]) {
            assert_eq!(row.top() - previous.bottom(), MENU_GAP, "gap before row {i}");
        }
    }
    let p = theme::palette(false);
    let paint = |row: egui::Rect, fill: Color32| output.shapes.iter().any(|shape| matches!(
        &shape.shape,
        egui::Shape::Rect(rect) if rect.rect == row && rect.fill == fill
    ));
    assert!(paint(rows[0], p.pressed), "selected row has no visible fill");
    assert!(!output.shapes.iter().any(|shape| matches!(
        &shape.shape,
        egui::Shape::Rect(rect) if rect.rect == rows[1] && rect.fill != Color32::TRANSPARENT
    )), "unselected row should stay transparent");
    assert!(paint(rows[2], p.pressed), "selected radio row has no visible fill");
    assert!(paint(rows[3], p.pressed), "checked checkbox row has no visible fill");

    let labels = ["Selected", "Other", "Radio", "Check"];
    for (i, label) in labels.into_iter().enumerate() {
        let text = output.shapes.iter().find_map(|shape| match &shape.shape {
            egui::Shape::Text(text) if text.galley.text() == label => Some(text),
            _ => None,
        }).unwrap_or_else(|| panic!("missing {label}"));
        assert_eq!(text.pos.x, rows[i].left() + 8.0, "{label} horizontal inset");
        assert!((text.visual_bounding_rect().center().y - rows[i].center().y).abs() <= 0.5, "{label} ink");
    }

    let tex = ctx.data(|data| data.get_temp::<egui::TextureHandle>(egui::Id::new(("chunk-icon", Icon::Checkmark.slug())))).expect("checkmark texture");
    let mark = output.shapes.iter().find_map(|shape| match &shape.shape {
        egui::Shape::Mesh(mesh) if mesh.texture_id == tex.id() => {
            Some(egui::Rect::from_points(&mesh.vertices.iter().map(|v| v.pos).collect::<Vec<_>>()))
        }
        _ => None,
    }).expect("checkmark");
    assert_eq!(mark.center().x, rows[0].right() - 14.0);
    assert_eq!(mark.center().y, rows[0].center().y);
    assert_eq!(mark.right(), rows[0].right() - 8.0);
    assert_eq!(mark.width(), 12.0);

    let box_rect = output.shapes.iter().find_map(|shape| match &shape.shape {
        egui::Shape::Rect(rect) if rect.rect.size() == vec2(16., 16.) && rect.fill == theme::accent() => Some(rect.rect),
        _ => None,
    }).expect("checkbox");
    assert_eq!(box_rect.center().x, rows[3].right() - 16.0);
    assert_eq!(box_rect.center().y, rows[3].center().y);
    assert_eq!(box_rect.right(), rows[3].right() - 8.0);
    assert!(output.shapes.iter().any(|shape| matches!(
        &shape.shape,
        egui::Shape::Circle(circle) if circle.radius == 3.0
            && circle.fill == p.accent_line
            && circle.center == egui::pos2(rows[2].right() - 16.0, rows[2].center().y)
    )), "radio dot is not in the trailing column");
    assert!(output.shapes.iter().any(|shape| matches!(
        &shape.shape,
        egui::Shape::Circle(circle) if circle.radius == 6.0
            && circle.stroke.color == p.accent_line
            && circle.center == egui::pos2(rows[2].right() - 16.0, rows[2].center().y)
    )), "radio ring is not in the trailing column");
}

#[test]
fn menu_selection_is_distinct_from_hover_in_both_appearances() {
    for dark in [false, true] {
        let ctx = egui::Context::default();
        theme::install_fonts(&ctx);
        theme::apply(&ctx);
        crate::app::disable_animations(&ctx);
        let render = |events| crate::app::test_frame(&ctx, egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(400., 200.))),
            system_theme: Some(if dark { egui::Theme::Dark } else { egui::Theme::Light }),
            events,
            ..Default::default()
        }, |ui| {
            menu_frame(ui).show(ui, |ui| {
                menu_contents(ui, MENU_W);
                menu_item(ui, "Selected", true);
                menu_item(ui, "Other", false);
            });
        });
        let p = theme::palette(dark);
        let contrast = |over: Color32| {
            let mixed = theme::blend(p.popover, over);
            (mixed.r() as i32 - p.popover.r() as i32).abs()
                + (mixed.g() as i32 - p.popover.g() as i32).abs()
                + (mixed.b() as i32 - p.popover.b() as i32).abs()
        };
        assert!(contrast(p.pressed) > contrast(p.hover) + 20,
            "selected fill must read stronger than hover (dark={dark}): selected {} vs hover {}",
            contrast(p.pressed), contrast(p.hover));
        let idle = render(vec![]);
        let selected = idle.shapes.iter().find_map(|shape| match &shape.shape {
            egui::Shape::Rect(rect) if rect.rect.height() == 26.0 => Some((rect.rect, rect.fill)),
            _ => None,
        }).expect("selected row");
        assert_eq!(selected.1, p.pressed);
        let pos = egui::pos2(selected.0.center().x, selected.0.bottom() + 1.0 + MENU_GAP + 13.0);
        let hovered = render(vec![egui::Event::PointerMoved(pos)]);
        let hover_rect = hovered.shapes.iter().find_map(|shape| match &shape.shape {
            egui::Shape::Rect(rect) if rect.rect.height() == 26.0 && rect.rect.top() > selected.0.bottom() => Some((rect.rect, rect.fill)),
            _ => None,
        }).expect("hovered row");
        assert_eq!(hover_rect.1, p.hover);
        let selected_after = hovered.shapes.iter().find_map(|shape| match &shape.shape {
            egui::Shape::Rect(rect) if rect.rect == selected.0 => Some(rect.fill),
            _ => None,
        }).expect("selected row while another row is hovered");
        assert_eq!(selected_after, p.pressed);
    }
}

#[test]
fn menu_headings_sections_and_dividers_keep_compact_spacing() {
    let ctx = egui::Context::default();
    theme::install_fonts(&ctx);
    theme::apply(&ctx);
    let mut rows = Vec::new();
    let output = crate::app::test_frame(&ctx, egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(500., 400.))),
        ..Default::default()
    }, |ui| {
        menu_contents(ui, MENU_W);
        menu_heading(ui, "Heading");
        menu_section(ui, "Section");
        rows.push(menu_item(ui, "One", false).rect);
        menu_divider(ui);
        rows.push(menu_item(ui, "Two", false).rect);
    });
    let text = |label: &str| output.shapes.iter().find_map(|shape| match &shape.shape {
        egui::Shape::Text(text) if text.galley.text() == label => Some(text),
        _ => None,
    }).unwrap_or_else(|| panic!("missing {label}"));
    let heading = text("Heading");
    let section = text("Section");
    assert_eq!(section.pos.y - (heading.pos.y + heading.galley.size().y), theme::ROW_GAP);
    assert_eq!(rows[0].top() - (section.pos.y + section.galley.size().y), theme::ROW_GAP);
    let line_y = output.shapes.iter().find_map(|shape| match &shape.shape {
        egui::Shape::LineSegment { points, .. } if (points[0].y - points[1].y).abs() < 0.01 => Some(points[0].y),
        _ => None,
    }).expect("menu divider");
    assert_eq!(line_y - rows[0].bottom(), theme::ROW_GAP);
    assert_eq!(rows[1].top() - line_y, theme::ROW_GAP);
}

#[test]
fn sized_menus_keep_their_outer_and_row_widths() {
    for outer_width in [MENU_W, MENU_SUB_W, CONTEXT_MENU_W, 196., 292.] {
        let ctx = egui::Context::default();
        theme::install_fonts(&ctx);
        theme::apply(&ctx);
        crate::app::disable_animations(&ctx);
        let id = egui::Id::new(("sized-menu-test", outer_width.to_bits()));
        egui::Popup::open_id(&ctx, id);
        let mut output = None;
        for _ in 0..2 {
            output = Some(crate::app::test_frame(&ctx, egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(500., 400.))),
                ..Default::default()
            }, |ui| {
                let response = ui.button("Open");
                menu_popup_sized(ui, &response, outer_width).id(id).show(|ui| {
                    menu_contents(ui, outer_width);
                    menu_item(ui, "One", true);
                });
            }));
        }
        let area = ctx.memory(|memory| memory.area_rect(id)).expect("menu area");
        assert_eq!(area.width(), outer_width, "menu outer width {outer_width}: {area:?}");
        let row_width = outer_width - 2.0 * f32::from(MENU_INSET) - 2.0;
        let output = output.unwrap();
        assert!(output.shapes.iter().any(|shape| matches!(
            &shape.shape,
            egui::Shape::Rect(rect) if rect.rect.height() == 26.0 && rect.rect.width() == row_width
        )), "row width {row_width} for menu {outer_width}");
    }
}

#[test]
fn inspector_margins_keep_the_panel_inset_on_all_sides() {
    for (top, expected_top) in [(0, 0), (theme::PANEL_INSET, theme::PANEL_INSET)] {
        let margin = inspector_margin(top);
        assert_eq!(margin.left, theme::PANEL_INSET);
        assert_eq!(margin.right, theme::PANEL_INSET - SCROLL_GUTTER);
        assert_eq!(margin.top, expected_top);
        assert_eq!(margin.bottom, theme::PANEL_INSET);
    }
}

#[test]
fn loop_toggle_keeps_its_bounds() {
    let ctx = egui::Context::default();
    theme::apply(&ctx);
    let render = |events, selected| {
        let mut bounds = None;
        let _ = crate::app::test_frame(&ctx,
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(80.0, 60.0))),
                events,
                ..Default::default()
            },
            |ui| {
                bounds = Some(icon_text_button(ui, Icon::ArrowsRepeat, "Loop", Some(selected)).rect);
            },
        );
        bounds.unwrap()
    };
    let idle = render(vec![], false);
    let pos = idle.center();
    let hovered = render(vec![egui::Event::PointerMoved(pos)], false);
    let pressed = render(vec![egui::Event::PointerMoved(pos), pointer_button(pos, true)], false);
    let selected = render(vec![pointer_button(pos, false)], true);
    assert_eq!((hovered.min, hovered.max), (idle.min, idle.max));
    assert_eq!((pressed.min, pressed.max), (idle.min, idle.max));
    assert_eq!((selected.min, selected.max), (idle.min, idle.max));
    let has_icon = |slug| ctx.data(|data| {
        data.get_temp::<egui::TextureHandle>(egui::Id::new(("chunk-icon", slug))).is_some()
    });
    assert!(has_icon("arrows-repeat"));
    assert!(!has_icon("checkmark"));
}

#[test]
fn auto_sized_controls_fit_their_labels() {
    let ctx = egui::Context::default();
    theme::apply(&ctx);
    let output = crate::app::test_frame(&ctx, egui::RawInput::default(), |ui| {
        let response = icon_text_button(ui, Icon::Scissors, "Split", None);
        assert!(response.rect.width() >= label_width(ui, "Split") + 36.0);
    });
    assert!(output.shapes.iter().any(|shape| matches!(
        &shape.shape,
        egui::Shape::Text(text) if text.galley.text() == "Split" && !text.galley.elided
    )));

    let output = crate::app::test_frame(&ctx, egui::RawInput::default(), |ui| {
        let mut format = 0;
        segmented(ui, &mut format, &[(0, "H.264"), (1, "HEVC")]);
        assert!(ui.min_rect().width() >= 70.0, "segments collapsed: {:?}", ui.min_rect());
    });
    for label in ["H.264", "HEVC"] {
        assert!(output.shapes.iter().any(|shape| matches!(
            &shape.shape,
            egui::Shape::Text(text) if text.galley.text() == label
        )));
    }
}

#[test]
fn inputs_and_dropdowns_have_exactly_the_same_height() {
    let ctx = egui::Context::default();
    theme::apply(&ctx);
    let _ = crate::app::test_frame(&ctx,
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(500.0, 100.0))),
            ..Default::default()
        },
        |ui| {
            ui.horizontal(|ui| {
                let combo = ui.allocate_ui_with_layout(vec2(theme::PROPERTY_W, 0.), egui::Layout::top_down(egui::Align::Min), |ui| {
                    panel::dropdown(ui, "", &mut 0, &[(0, "Auto")]);
                }).response;
                let mut number = 1.0;
                let input = ui.add(egui::DragValue::new(&mut number));
                let mut text = String::new();
                let edit = ui.add(singleline_text_edit(&mut text));
                for (name, height) in [("dropdown", combo.rect.height()), ("input", input.rect.height()), ("text", edit.rect.height())] {
                    assert!((height - theme::CONTROL_H).abs() < 0.01, "{name} height was {height}");
                }
            });
        },
    );
    let _ = crate::app::test_frame(&ctx, egui::RawInput::default(), |ui| {
        let mut value = 0.5;
        stepped_slider(ui, "Amount", &mut value, 0.0..=1.0, "%", 0.01);
        assert!((ui.min_rect().height() - theme::CONTROL_H).abs() < 0.01, "slider row was {:?}", ui.min_rect());
    });
}

#[test]
fn compact_slider_uses_appkit_proportions_and_preserves_dragging() {
    let ctx = egui::Context::default();
    theme::apply(&ctx);
    let mut value = 0.25f64;
    let mut track_rect = egui::Rect::NOTHING;
    let output = render_compact_slider(&ctx, &mut value, &mut track_rect, vec![]);
    assert!(output.shapes.iter().any(|shape| matches!(
        &shape.shape,
        egui::Shape::Rect(rect) if rect.rect.width() == theme::SLIDER_KNOB_W && rect.rect.height() == theme::SLIDER_KNOB_H
    )));
    assert!(output.shapes.iter().any(|shape| matches!(
        &shape.shape,
        egui::Shape::Rect(rect) if rect.rect.height() == theme::SLIDER_RAIL_H
    )));

    let pos = egui::pos2(track_rect.right() - 2.0, track_rect.center().y);
    render_compact_slider(&ctx, &mut value, &mut track_rect, vec![egui::Event::PointerMoved(pos), pointer_button(pos, true)]);
    render_compact_slider(&ctx, &mut value, &mut track_rect, vec![pointer_button(pos, false)]);
    assert!(value > 0.9, "slider drag no longer updates the value: {value}");
}

#[test]
fn compact_slider_release_frame_stays_at_the_pointer() {
    let ctx = egui::Context::default();
    theme::apply(&ctx);
    let mut value = 0.25f64;
    let mut track_rect = egui::Rect::NOTHING;
    render_compact_slider(&ctx, &mut value, &mut track_rect, vec![]);
    let start = egui::pos2(track_rect.left() + 2.0, track_rect.center().y);
    render_compact_slider(&ctx, &mut value, &mut track_rect, vec![
        egui::Event::PointerMoved(start),
        pointer_button(start, true),
    ]);
    let end = egui::pos2(track_rect.right() - 2.0, track_rect.center().y);
    let output = render_compact_slider(&ctx, &mut value, &mut track_rect, vec![
        egui::Event::PointerMoved(end),
        pointer_button(end, false),
    ]);
    assert!(value > 0.9, "release value was {value}");
    let expected_x = track_rect.right() - theme::SLIDER_KNOB_W / 2.0;
    assert!(output.shapes.iter().any(|shape| matches!(&shape.shape,
        egui::Shape::Rect(rect) if rect.rect.size() == vec2(theme::SLIDER_KNOB_W, theme::SLIDER_KNOB_H)
            && (rect.rect.center().x - expected_x).abs() < 0.01
    )), "release frame eased away from the pointer");
}

#[test]
fn compact_slider_paints_no_active_fill_at_zero() {
    let ctx = egui::Context::default();
    theme::apply(&ctx);
    crate::app::disable_animations(&ctx);
    let mut value = 0.0;
    let mut track_rect = egui::Rect::NOTHING;
    let has_active_fill = |output: &egui::FullOutput| {
        output.shapes.iter().any(|shape| matches!(&shape.shape,
            egui::Shape::Rect(rect) if rect.fill == theme::YELLOW && rect.rect.height() == theme::SLIDER_RAIL_H
        ))
    };

    let output = render_compact_slider(&ctx, &mut value, &mut track_rect, vec![]);
    assert!(!has_active_fill(&output), "zero-valued slider painted an active fill");
    for fraction in [0., 0.25, 1.] {
        value = fraction;
        let frame = render_compact_slider(&ctx, &mut value, &mut track_rect, vec![]);
        let x = track_rect.left() + 8. + (track_rect.width() - 16.) * fraction as f32;
        assert!(frame.shapes.iter().any(|s| matches!(&s.shape,
            egui::Shape::Rect(r) if r.rect.size() == vec2(16., 12.) && (r.rect.center().x - x).abs() < 0.01)));
    }

    value = 0.5;
    let output = render_compact_slider(&ctx, &mut value, &mut track_rect, vec![]);
    assert!(has_active_fill(&output), "positive-valued slider lost its active fill");
}

#[test]
fn color_field_matches_property_size_and_opens_the_full_picker() {
    fn frame(ctx: &egui::Context, color: &mut crate::project::model::Color, events: Vec<egui::Event>) -> egui::FullOutput {
        crate::app::test_frame(ctx, egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(400.0, 400.0))),
            events,
            ..Default::default()
        }, |ui| {
            ui.set_width(280.);
            color_row(ui, "Color", color);
        })
    }
    let ctx = egui::Context::default();
    theme::apply(&ctx);
    let mut color = crate::project::model::Color::rgb(255, 120, 80);
    let before = frame(&ctx, &mut color, vec![]);
    let field = before.shapes.iter().find_map(|shape| match &shape.shape {
        egui::Shape::Rect(r) if r.rect.size() == vec2(theme::PROPERTY_W, theme::CONTROL_H) => Some(r.rect),
        _ => None,
    }).expect("standard property field");
    let side = 16.0;
    let wells: Vec<_> = before.shapes.iter().filter_map(|shape| match &shape.shape {
        egui::Shape::Rect(rect) if (rect.rect.size() - vec2(side, side)).length() < 0.1 => Some(rect),
        _ => None,
    }).collect();
    assert!(wells.len() >= 2, "missing color well fill or border");
    assert!(wells.iter().all(|rect| rect.corner_radius == CornerRadius::same(4)));
    let pos = wells[0].rect.center();
    assert_eq!(pos, field.left_center() + vec2(16., 0.0));
    assert!(before.shapes.iter().any(|shape| matches!(&shape.shape,
        egui::Shape::Text(t) if t.galley.text() == "#ff7850" && t.pos.x > wells[0].rect.right()
            && field.contains_rect(egui::Rect::from_min_size(t.pos, t.galley.size())))));
    let mut opacity = String::new();
    for shape in &before.shapes {
        if let egui::Shape::Text(t) = &shape.shape && t.pos.x >= field.right() - 52.0 {
            assert!(field.contains_rect(egui::Rect::from_min_size(t.pos, t.galley.size())));
            opacity.push_str(t.galley.text());
        }
    }
    assert_eq!(opacity, "100%");
    frame(&ctx, &mut color, vec![egui::Event::PointerMoved(pos), pointer_button(pos, true)]);
    frame(&ctx, &mut color, vec![pointer_button(pos, false)]);
    let open = frame(&ctx, &mut color, vec![]);
    for channel in ["R", "G", "B"] {
        assert!(open.shapes.iter().any(|shape| matches!(&shape.shape,
            egui::Shape::Text(text) if text.galley.text() == channel)), "missing {channel} in the color picker");
    }
}

#[test]
fn color_opacity_keeps_divider_and_percent_fixed_while_typing() {
    use egui::{Event, Shape};
    let ctx = egui::Context::default();
    theme::apply(&ctx);
    let mut color = crate::project::model::Color::rgb(255, 255, 255);
    let mut render = |events| crate::app::test_frame(&ctx, egui::RawInput {
        events, ..Default::default()
    }, |ui| {
        ui.set_width(280.);
        color_row(ui, "Color", &mut color);
        assert_eq!(ui.min_rect().width(), 280.);
    });
    let check = |out: egui::FullOutput, number: &str, editing| {
        let field = out.shapes.iter().find_map(|s| match &s.shape {
            Shape::Rect(r) if r.rect.size() == vec2(172., 30.) => Some(r.rect),
            _ => None,
        }).unwrap();
        let divider = field.right() - 52.;
        assert!(out.shapes.iter().any(|s| matches!(&s.shape,
            Shape::LineSegment { points, .. } if points.iter().all(|p| p.x == divider))));
        let mut text = vec![];
        for s in &out.shapes {
            if let Shape::Text(t) = &s.shape && t.pos.x >= divider {
                let bounds = t.galley.rect.translate(t.pos.to_vec2());
                assert!((bounds.center().y - field.center().y).abs() <= 1., "{bounds:?}");
                text.push((bounds.left(), bounds.right(), t.galley.text()));
            }
        }
        text.sort_by(|a, b| a.0.total_cmp(&b.0));
        assert_eq!(text.iter().map(|t| t.2).collect::<String>(), format!("{number}%"), "{text:?}");
        assert!(text[0].0 >= divider + 7., "{text:?}");
        assert!((text.last().unwrap().1 - field.right() + 8.).abs() < 1., "{text:?}");
        if editing {
            assert!((text[0].1 - text[1].0).abs() < 1., "{text:?}");
        }
        field.right_center() - vec2(26., 0.)
    };
    let pos = check(render(vec![]), "100", false);
    let button = |pressed| Event::PointerButton {
        pos, pressed, button: egui::PointerButton::Primary, modifiers: egui::Modifiers::NONE,
    };
    render(vec![Event::PointerMoved(pos), button(true)]);
    render(vec![button(false)]);
    check(render(vec![]), "100", true);
    check(render(vec![Event::Text("0".into())]), "0", true);
    render(vec![Event::Key {
        key: egui::Key::Enter, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::NONE,
    }]);
    check(render(vec![]), "0", false);
    assert_eq!(color.0[3], 0);
}

#[test]
fn color_opacity_alpha_127_survives_noop_escape_and_invalid_drafts() {
    fn render(ctx: &egui::Context, alpha: &mut u8, events: Vec<egui::Event>) -> egui::FullOutput {
        crate::app::test_frame(ctx, egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(80., 40.))),
            events,
            ..Default::default()
        }, |ui| {
            let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(52., theme::CONTROL_H));
            color_opacity(ui, alpha, rect);
        })
    }
    fn click(ctx: &egui::Context, alpha: &mut u8) {
        let pos = egui::pos2(26., theme::CONTROL_H / 2.);
        render(ctx, alpha, vec![egui::Event::PointerMoved(pos), pointer_button(pos, true)]);
        render(ctx, alpha, vec![pointer_button(pos, false)]);
        render(ctx, alpha, vec![]);
    }

    let ctx = egui::Context::default();
    theme::apply(&ctx);
    let mut alpha = 127;
    render(&ctx, &mut alpha, vec![]);

    click(&ctx, &mut alpha);
    render(&ctx, &mut alpha, vec![press_key(egui::Key::Enter)]);
    render(&ctx, &mut alpha, vec![]);
    assert_eq!(alpha, 127, "no-op Enter rounded alpha");

    click(&ctx, &mut alpha);
    let outside = egui::pos2(70., 35.);
    render(&ctx, &mut alpha, vec![egui::Event::PointerMoved(outside), pointer_button(outside, true)]);
    render(&ctx, &mut alpha, vec![pointer_button(outside, false)]);
    render(&ctx, &mut alpha, vec![]);
    assert_eq!(alpha, 127, "no-op click-away rounded alpha");

    click(&ctx, &mut alpha);
    render(&ctx, &mut alpha, vec![egui::Event::Text("0".into())]);
    assert_eq!(alpha, 127, "typing updated alpha before commit");
    render(&ctx, &mut alpha, vec![press_key(egui::Key::Escape)]);
    assert_eq!(alpha, 127, "Escape rounded alpha");
    render(&ctx, &mut alpha, vec![]);
    assert_eq!(alpha, 127, "the empty frame after Escape rounded alpha");

    click(&ctx, &mut alpha);
    render(&ctx, &mut alpha, vec![egui::Event::Text("invalid".into())]);
    assert_eq!(alpha, 127, "an invalid draft updated alpha");
    render(&ctx, &mut alpha, vec![press_key(egui::Key::Enter)]);
    render(&ctx, &mut alpha, vec![]);
    assert_eq!(alpha, 127, "an invalid commit rounded alpha");
}

#[test]
fn picker_keeps_hue_from_white_and_preserves_opacity() {
    let ctx = egui::Context::default();
    theme::apply(&ctx);
    let mut color = [255, 255, 255, 93];
    let mut render = |events| crate::app::test_frame(&ctx, egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(270., 300.))),
        events, ..Default::default()
    }, |ui| picker(ui, &mut color, egui::color_picker::Alpha::OnlyBlend));
    render(vec![]);
    for pos in [pos2(90., 188.), pos2(269., 1.)] {
        render(vec![egui::Event::PointerMoved(pos), pointer_button(pos, true)]);
        render(vec![pointer_button(pos, false)]);
    }
    let [r, g, b, a] = color;
    assert!(r < 3 && g > 250 && b < 3, "{color:?}");
    assert_eq!(a, 93);
}

#[test]
fn color_hex_edits_rgb_and_alpha_and_preserves_invalid_drafts() {
    let ctx = egui::Context::default();
    theme::apply(&ctx);
    let mut color = crate::project::model::Color::rgb(255, 120, 80);
    let render = |color: &mut crate::project::model::Color, events| crate::app::test_frame(&ctx, egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(400.0, 200.0))),
        events,
        ..Default::default()
    }, |ui| {
        ui.set_width(280.0);
        color_row(ui, "Color", color);
    });
    let key = |key, pressed, modifiers| egui::Event::Key {
        key,
        physical_key: None,
        pressed,
        repeat: false,
        modifiers,
    };
    let output = render(&mut color, vec![]);
    let pos = output.shapes.iter().find_map(|shape| match &shape.shape {
        egui::Shape::Text(text) if text.galley.text() == "#ff7850" => Some(text.pos + text.galley.size() / 2.0),
        _ => None,
    }).expect("hex field");
    render(&mut color, vec![egui::Event::PointerMoved(pos), pointer_button(pos, true)]);
    render(&mut color, vec![pointer_button(pos, false)]);
    let replace = |text: &str| vec![
        key(egui::Key::A, true, egui::Modifiers::COMMAND),
        key(egui::Key::A, false, egui::Modifiers::COMMAND),
        egui::Event::Text(text.to_owned()),
    ];
    render(&mut color, replace("#00ff88"));
    assert_eq!(color, crate::project::model::Color::rgb(0, 255, 136));
    render(&mut color, replace("#11223344"));
    assert_eq!(color.0, [0x11, 0x22, 0x33, 0x44]);
    render(&mut color, replace("abcdef"));
    assert_eq!(color.0, [0xab, 0xcd, 0xef, 0x44]);
    render(&mut color, replace("#12"));
    assert_eq!(color.0, [0xab, 0xcd, 0xef, 0x44]);
    let invalid = render(&mut color, vec![]);
    assert!(invalid.shapes.iter().any(|shape| matches!(
        &shape.shape,
        egui::Shape::Text(text) if text.galley.text() == "#12"
    )), "invalid draft was erased while editing");
    render(&mut color, vec![
        key(egui::Key::Enter, true, egui::Modifiers::NONE),
        key(egui::Key::Enter, false, egui::Modifiers::NONE),
    ]);
    for _ in 0..120 { render(&mut color, vec![]); }
    let restored = render(&mut color, vec![]);
    assert!(restored.shapes.iter().any(|shape| matches!(
        &shape.shape,
        egui::Shape::Text(text) if text.galley.text() == "#abcdef"
    )), "canonical hex was not restored on focus loss");
    let pos = restored.shapes.iter().find_map(|shape| match &shape.shape {
        egui::Shape::Text(t) if t.galley.text().starts_with("27") => Some(t.pos + t.galley.size() / 2.0),
        _ => None,
    }).expect("rounded opacity");
    let pointer = |pos, pressed| egui::Event::PointerButton {
        pos, pressed, button: egui::PointerButton::Primary, modifiers: egui::Modifiers::NONE,
    };
    render(&mut color, vec![egui::Event::PointerMoved(pos), pointer(pos, true)]);
    let end = pos - vec2(40.0, 0.0);
    render(&mut color, vec![egui::Event::PointerMoved(end)]);
    render(&mut color, vec![pointer(end, false)]);
    assert_eq!(color.0, [0xab, 0xcd, 0xef, 0]);
    for _ in 0..120 { render(&mut color, vec![]); }
    let transparent = render(&mut color, vec![]);
    // Half the swatch shows the solid color; the other half shows it over a
    // checkerboard, so a fully transparent color leaves the grays untouched.
    let tiles = |gray| transparent.shapes.iter().filter(|shape| matches!(&shape.shape,
        egui::Shape::Rect(r) if r.rect.size() == vec2(4.0, 4.0) && r.fill == Color32::from_gray(gray)
    )).count();
    assert_eq!(tiles(245), 4, "missing light checkerboard tiles");
    assert_eq!(tiles(173), 4, "missing dark checkerboard tiles");
    assert!(transparent.shapes.iter().any(|shape| matches!(&shape.shape,
        egui::Shape::Rect(r) if r.rect.size() == vec2(8.0, 16.0) && r.fill == Color32::from_rgb(0xab, 0xcd, 0xef)
    )), "missing solid half");
}

#[test]
fn panel_text_contrast() {
    fn luminance(c: Color32) -> f32 {
        let [r, g, b, _] = egui::Rgba::from(c).to_array();
        0.2126 * r + 0.7152 * g + 0.0722 * b
    }
    for dark in [false, true] {
        let p = theme::palette(dark);
        if !dark {
            assert!(1.05 / (luminance(p.accent_line) + 0.05) >= 4.5);
        }
        for background in [p.sidebar, p.inspector, p.popover, p.window, p.field] {
            for text in [p.text, p.secondary, p.accent_text] {
                let a = luminance(text);
                let b = luminance(background);
                assert!((a.max(b) + 0.05) / (a.min(b) + 0.05) >= 4.5);
            }
            let (a, b) = (luminance(p.accent_line), luminance(background));
            assert!((a.max(b) + 0.05) / (a.min(b) + 0.05) >= 3.);
        }
    }
    assert!((luminance(theme::YELLOW) + 0.05) / (luminance(theme::ON_YELLOW) + 0.05) >= 7.);
}

#[test]
fn focused_switch_responds_to_space() {
    let ctx = egui::Context::default();
    let mut on = false;
    for pressed in [false, true] {
        let mut input = egui::RawInput::default();
        if pressed {
            input.events.push(egui::Event::Key {
                key: egui::Key::Space,
                physical_key: None,
                pressed,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            });
        }
        let _ = crate::app::test_frame(&ctx, input, |ui| {
            let response = panel::switch(ui, "Camera", &mut on, false);
            assert!(response.rect.height() >= theme::CONTROL_H);
            response.request_focus();
        });
        assert_eq!(on, pressed);
    }
}
