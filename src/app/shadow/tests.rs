use super::*;
use egui::{Context, Event, Modifiers, PointerButton, RawInput, Shape};

fn render_stage(ctx: &Context, shadow: &mut Shadow, events: Vec<Event>) -> (egui::FullOutput, Rect) {
    let mut stage_rect = None;
    let output = crate::app::test_frame(
        ctx,
        RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(280.0, 320.0))),
            events,
            ..Default::default()
        },
        |ui| {
            stage_rect = Some(stage(ui, shadow).rect);
        },
    );
    (output, stage_rect.unwrap())
}

fn render(ctx: &Context, shadow: &mut Shadow, events: Vec<Event>) -> egui::FullOutput {
    render_stage(ctx, shadow, events).0
}

fn key_event(key: Key, pressed: bool) -> Event {
    Event::Key {
        key,
        physical_key: None,
        pressed,
        repeat: false,
        modifiers: Modifiers::NONE,
    }
}

fn pointer(pos: Pos2, pressed: bool) -> Event {
    Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    }
}

fn press_key(ctx: &Context, shadow: &mut Shadow, key: Key) -> egui::FullOutput {
    let output = render(ctx, shadow, vec![key_event(key, true)]);
    render(ctx, shadow, vec![key_event(key, false)]);
    output
}

#[test]
fn shadow_fields_form_an_even_grid_below_the_stage() {
    let ctx = Context::default();
    theme::apply(&ctx);
    let mut shadow = Shadow { intensity: 0.99375, distance: 99.125, ..Shadow::default() };
    let before = shadow;
    let output = crate::app::test_frame(&ctx, RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(280., 360.))),
        ..Default::default()
    }, |ui| {
        ui.spacing_mut().item_spacing.y = theme::ROW_GAP;
        controls(ui, &mut shadow);
    });
    assert_eq!(before, shadow);
    let mut boxes = output.shapes.iter().filter_map(|s| match &s.shape {
        Shape::Rect(r) if r.fill.a() == 255 => Some(r.rect),
        _ => None,
    });
    let stage = boxes.find(|r| r.size() == vec2(277., PAD_HEIGHT)).unwrap();
    let mut fields: Vec<_> = boxes.filter(|r| r.height() == theme::CONTROL_H).collect();
    fields.sort_by_key(|r| (r.top() as i32, r.left() as i32));
    let [a, b, c, d] = fields[..] else { panic!("{fields:?}") };
    let near = |actual: f32, expected: f32| (actual - expected).abs() < 0.01;
    assert!(near(a.top() - stage.bottom(), theme::ROW_GAP));
    assert_eq!(b.left() - a.right(), theme::ROW_GAP);
    assert_eq!(c.top() - a.bottom(), theme::ROW_GAP);
    assert!(near(a.union(b).center().x, stage.center().x));
    assert_eq!(c.x_range(), a.x_range());
    assert_eq!(d.x_range(), b.x_range());
}

#[test]
fn legacy_shadow_extremes_are_not_clamped_by_the_widget() {
    let ctx = Context::default();
    theme::apply(&ctx);
    let mut shadow = Shadow { intensity: 0.85 / 0.6, angle: 360.0, distance: 100.0, blur: 100.0 };
    let before = shadow;
    let output = crate::app::test_frame(&ctx, RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(280.0, 360.0))),
        ..Default::default()
    }, |ui| controls(ui, &mut shadow));
    assert_eq!(shadow, before);
    assert!(output.shapes.iter().any(|shape| matches!(&shape.shape,
        Shape::Text(text) if text.galley.text().contains("360")
    )));
    assert!(output.shapes.iter().any(|shape| matches!(&shape.shape,
        Shape::Text(text) if text.galley.text().contains("100")
    )));
}

#[test]
fn beam_reaches_past_every_corner_as_the_light_rotates() {
    let ctx = Context::default();
    theme::apply(&ctx);
    for angle in (0..360).step_by(5).chain([344]) {
        let mut shadow = Shadow { angle: angle as f64, ..Default::default() };
        let (out, rect) = render_stage(&ctx, &mut shadow, vec![]);
        let beam = out.shapes.iter().find_map(|s| match &s.shape {
            Shape::Mesh(m) if m.vertices.len() == 4 && m.vertices[0].color.r() > 0 => Some(m),
            _ => None,
        }).unwrap();
        let direction = Vec2::angled((angle as f32).to_radians());
        let end = beam.vertices[1].pos;
        for corner in [rect.left_top(), rect.right_top(), rect.left_bottom(), rect.right_bottom()] {
            assert!((end - corner).dot(direction) > 1., "beam ends inside the stage at {angle}°");
        }
    }
}

#[test]
fn stage_surface_and_handle_match_the_shared_canvas_family() {
    let ctx = Context::default();
    theme::apply(&ctx);
    let p = theme::palette(false);
    let mut shadow = Shadow::default();
    let (idle, rect) = render_stage(&ctx, &mut shadow, vec![]);
    assert!(idle.shapes.iter().any(|shape| matches!(&shape.shape, Shape::Rect(r)
        if (r.rect.size() - rect.size()).length() < 0.01
            && r.corner_radius == CornerRadius::same(8)
            && r.fill == p.field)));
    assert!(idle.shapes.iter().any(|shape| matches!(&shape.shape, Shape::Rect(r)
        if (r.rect.size() - rect.size()).length() < 0.01
            && r.corner_radius == CornerRadius::same(8)
            && r.stroke.width == 1.0
            && r.stroke.color == p.control_border)));
    let handle = map_point(rect, geometry(rect, &shadow).handle);
    assert_eq!(idle.shapes.iter().filter(|s| matches!(&s.shape, Shape::Circle(c)
        if c.radius == 9. && c.fill == theme::accent())).count(), 1);
    assert!(idle.shapes.iter().any(|shape| matches!(&shape.shape, Shape::Circle(circle)
        if (circle.center - handle).length() < 0.01
            && circle.radius == 9.0
            && circle.fill == theme::accent())));
    assert!(idle.shapes.iter().any(|shape| matches!(&shape.shape, Shape::Circle(circle)
        if (circle.center - handle).length() < 0.01
            && circle.radius == 2.5
            && circle.fill == theme::ON_YELLOW)));

    let hovered = render(&ctx, &mut shadow, vec![Event::PointerMoved(rect.center() + vec2(30.0, 0.0))]);
    assert!(hovered.shapes.iter().any(|shape| matches!(&shape.shape, Shape::Circle(circle)
        if (circle.center - handle).length() < 0.01
            && circle.radius == 11.0
            && circle.stroke.width == 1.5
            && circle.stroke.color == p.text)));
    let dot_center = snap_point(rect, 1., 0.5);
    let over_dot = render(&ctx, &mut shadow, vec![Event::PointerMoved(dot_center)]);
    assert!(over_dot.shapes.iter().any(|shape| matches!(&shape.shape, Shape::Circle(circle)
        if (circle.center - dot_center).length() < 0.01
            && circle.radius == 11.0
            && circle.stroke.width == 1.5
            && circle.stroke.color == p.text)));
    assert!(!over_dot.shapes.iter().any(|shape| matches!(&shape.shape, Shape::Circle(circle)
        if (circle.center - handle).length() < 0.01 && circle.radius == 11.0)), "handle ring duplicates a snap dot ring");
    let torch_center = map_point(rect, geometry(rect, &shadow).torch);
    let over_torch = render(&ctx, &mut shadow, vec![Event::PointerMoved(torch_center)]);
    assert!(!over_torch.shapes.iter().any(|shape| matches!(&shape.shape, Shape::Circle(circle)
        if (circle.center - handle).length() < 0.01 && circle.radius == 11.0)), "handle ring shows over the flashlight");

    let mut stage_id = None;
    let _ = crate::app::test_frame(&ctx, RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(280.0, 320.0))),
        ..Default::default()
    }, |ui| {
        stage_id = Some(stage(ui, &mut shadow).id);
    });
    ctx.memory_mut(|memory| memory.request_focus(stage_id.unwrap()));
    let focused = render(&ctx, &mut shadow, vec![]);
    assert!(focused.shapes.iter().any(|shape| matches!(&shape.shape, Shape::Rect(r)
        if (r.rect.size() - (rect.size() + vec2(4.0, 4.0))).length() < 0.01
            && r.corner_radius == CornerRadius::same(10)
            && r.stroke.width == 1.5
            && r.stroke.color == p.accent_line)));
}

#[test]
fn full_distance_reaches_the_stage_edge_and_corner() {
    let rect = stage_rect();
    let inside = rect.shrink(18.0);
    // At full distance the handle sits on the stage's edge for every angle
    // and never leaves the widget.
    for angle in (0..360).step_by(15) {
        let handle = map_point(rect, geometry(rect, &Shadow { angle: angle as f64, distance: 100.0, ..Shadow::default() }).handle);
        let on_edge = (handle.x - inside.left()).abs() < 0.5
            || (handle.x - inside.right()).abs() < 0.5
            || (handle.y - inside.top()).abs() < 0.5
            || (handle.y - inside.bottom()).abs() < 0.5;
        assert!(on_edge, "{angle}°: full distance is not on the stage edge at {handle:?}");
        assert!(inside.contains(handle), "{angle}°: handle leaves the stage at {handle:?}");
    }
    // The angle that aims at each corner puts the handle on that corner.
    for corner in [inside.right_bottom(), inside.left_bottom(), inside.left_top(), inside.right_top()] {
        let aim = ((corner - rect.center()).angle().to_degrees() as f64).rem_euclid(360.0);
        let handle = map_point(rect, geometry(rect, &Shadow { angle: aim, distance: 100.0, ..Shadow::default() }).handle);
        assert!((handle - corner).length() < 0.5, "{aim}°: {handle:?} is not at {corner:?}");
    }
    // Dragging to a corner reports the full distance. Halfway between the
    // subject's edge and the stage's right edge reports half.
    let mut shadow = Shadow::default();
    update_from_pointer(&mut shadow, DragMode::Handle, pointer_offset(rect, inside.right_bottom()));
    assert_eq!(
        (shadow.angle, shadow.distance),
        (((inside.right_bottom() - rect.center()).angle().to_degrees() as f64).round(), 100.0),
    );
    let mut shadow = Shadow::default();
    let travel = geometry(stage_rect(), &Shadow { angle: 0.0, distance: 100.0, ..Shadow::default() }).handle.x
        - geometry(stage_rect(), &Shadow { angle: 0.0, distance: 0.0, ..Shadow::default() }).handle.x;
    update_from_pointer(&mut shadow, DragMode::Handle, vec2(24.0 + travel / 2.0, 0.0));
    assert_eq!((shadow.angle, shadow.distance), (0.0, 50.0));
}

#[test]
fn pointer_math_clamps_distance_and_wraps_angle() {
    let mut shadow = Shadow::default();
    // Due right, halfway from the subject's edge to the stage's right edge.
    let halfway = geometry(stage_rect(), &Shadow { angle: 0.0, distance: 50.0, ..Shadow::default() }).handle;
    update_from_pointer(&mut shadow, DragMode::Handle, halfway);
    assert_eq!(shadow.angle, 0.0);
    assert_eq!(shadow.distance, 50.0);
    update_from_pointer(&mut shadow, DragMode::Handle, vec2(-1000.0, 0.0));
    assert_eq!(shadow.distance, 100.0);
    update_from_pointer(&mut shadow, DragMode::Handle, Vec2::ZERO);
    assert_eq!(shadow.distance, 0.0);
    assert_eq!(shadow.angle, 180.0);
    update_from_pointer(&mut shadow, DragMode::Torch, Vec2::ZERO);
    assert_eq!(shadow.angle, 180.0);
    update_from_pointer(&mut shadow, DragMode::Torch, vec2(0.0, -1.0));
    assert_eq!(shadow.angle, 90.0);
    update_from_pointer(&mut shadow, DragMode::Torch, vec2(-1.0, 0.01));
    assert_eq!(shadow.angle, 359.0);
    update_from_pointer(&mut shadow, DragMode::Torch, vec2(-1.0, 0.0));
    assert_eq!(shadow.angle, 0.0);
}

#[test]
fn keyboard_nudging_wraps_and_clamps() {
    let mut shadow = Shadow {
        angle: 359.0,
        distance: 0.0,
        ..Shadow::default()
    };
    nudge(&mut shadow, 1, -1.0);
    assert_eq!((shadow.angle, shadow.distance), (0.0, 0.0));
    nudge(&mut shadow, -1, 101.0);
    assert_eq!((shadow.angle, shadow.distance), (359.0, 100.0));
}

#[test]
fn default_torch_hides_only_the_nearby_snap_dot() {
    let geometry = geometry(stage_rect(), &Shadow::default());
    let rect = Rect::from_min_size(Pos2::ZERO, vec2(277., PAD_HEIGHT));
    for (name, _, x, y) in DIRECTIONS {
        let offset = pointer_offset(rect, snap_point(rect, x, y));
        assert_eq!((offset - geometry.torch).length() < 34., name == "Top");
    }
}

#[test]
fn maximum_distance_handle_drags_and_escape_stops_updates() {
    let ctx = Context::default();
    theme::apply(&ctx);
    let mut shadow = Shadow { distance: 100.0, ..Shadow::default() };
    let (_, rect) = render_stage(&ctx, &mut shadow, vec![]);
    let start = map_point(rect, geometry(rect, &shadow).handle);
    render(&ctx, &mut shadow, vec![Event::PointerMoved(start), pointer(start, true)]);
    let target = map_point(rect, geometry(stage_rect(), &Shadow { angle: 0.0, distance: 50.0, ..Shadow::default() }).handle);
    render(&ctx, &mut shadow, vec![Event::PointerMoved(target)]);
    assert_eq!((shadow.angle, shadow.distance), (0.0, 50.0));
    press_key(&ctx, &mut shadow, Key::Escape);
    render(&ctx, &mut shadow, vec![Event::PointerMoved(start)]);
    assert_eq!((shadow.angle, shadow.distance), (0.0, 50.0));
}

#[test]
fn grabbing_the_handle_off_center_preserves_the_offset() {
    let ctx = Context::default();
    theme::apply(&ctx);
    let mut shadow = Shadow { angle: 89.75, distance: 25.125, ..Shadow::default() };
    let before = shadow;
    let (_, rect) = render_stage(&ctx, &mut shadow, vec![]);
    let grip = vec2(5., 2.);
    let start = map_point(rect, geometry(rect, &shadow).handle) + grip;
    render(&ctx, &mut shadow, vec![Event::PointerMoved(start), pointer(start, true)]);
    assert_eq!(shadow, before);
    render(&ctx, &mut shadow, vec![pointer(start, false)]);
    assert_eq!(shadow, before);
    render(&ctx, &mut shadow, vec![pointer(start, true)]);
    let target = map_point(rect, geometry(stage_rect(), &Shadow { angle: 0.0, distance: 50.0, ..Shadow::default() }).handle) + grip;
    render(&ctx, &mut shadow, vec![Event::PointerMoved(target)]);
    assert_eq!((shadow.angle, shadow.distance), (0., 50.));
}

#[test]
fn handle_drag_updates_angle_and_distance() {
    let ctx = Context::default();
    theme::apply(&ctx);
    let mut shadow = Shadow::default();
    let (_, rect) = render_stage(&ctx, &mut shadow, vec![]);
    let handle = map_point(rect, geometry(rect, &shadow).handle);
    render(
        &ctx,
        &mut shadow,
        vec![Event::PointerMoved(handle), pointer(handle, true)],
    );
    let target = map_point(rect, geometry(stage_rect(), &Shadow { angle: 0.0, distance: 50.0, ..Shadow::default() }).handle);
    render(&ctx, &mut shadow, vec![Event::PointerMoved(target)]);
    render(&ctx, &mut shadow, vec![pointer(target, false)]);
    assert_eq!((shadow.angle, shadow.distance), (0.0, 50.0));
}

#[test]
fn torch_drag_moves_the_light_without_changing_distance() {
    let ctx = Context::default();
    theme::apply(&ctx);
    let mut shadow = Shadow::default();
    let (_, rect) = render_stage(&ctx, &mut shadow, vec![]);
    let start = map_point(rect, vec2(-40.0, 40.0));
    render(
        &ctx,
        &mut shadow,
        vec![Event::PointerMoved(start), pointer(start, true)],
    );
    assert_eq!((shadow.angle, shadow.distance), (315.0, 25.0));
    let target = map_point(rect, vec2(40.0, -40.0));
    render(&ctx, &mut shadow, vec![Event::PointerMoved(target)]);
    render(&ctx, &mut shadow, vec![pointer(target, false)]);
    assert_eq!((shadow.angle, shadow.distance), (135.0, 25.0));
}

#[test]
fn snap_dots_and_center_stay_in_sync() {
    let ctx = Context::default();
    theme::apply(&ctx);
    let mut shadow = Shadow::default();
    let (_, rect) = render_stage(&ctx, &mut shadow, vec![]);
    let top_left = snap_point(rect, 0., 0.);
    for pos in [top_left] {
        render(
            &ctx,
            &mut shadow,
            vec![Event::PointerMoved(pos), pointer(pos, true)],
        );
        render(&ctx, &mut shadow, vec![pointer(pos, false)]);
    }
    assert_eq!((shadow.angle, shadow.distance), (225.0, 25.0));

    shadow.distance = 0.0;
    render(&ctx, &mut shadow, vec![]);
    render(
        &ctx,
        &mut shadow,
        vec![Event::PointerMoved(top_left), pointer(top_left, true)],
    );
    render(&ctx, &mut shadow, vec![pointer(top_left, false)]);
    assert_eq!(shadow.distance, 25.0);

    let center = rect.center();
    render(
        &ctx,
        &mut shadow,
        vec![Event::PointerMoved(center), pointer(center, true)],
    );
    render(&ctx, &mut shadow, vec![pointer(center, false)]);
    assert_eq!(shadow.distance, 0.0);
}

#[test]
fn stage_and_snap_dots_work_by_keyboard_with_focus_rings() {
    let ctx = Context::default();
    theme::apply(&ctx);
    let mut shadow = Shadow {
        angle: 359.0,
        distance: 0.0,
        ..Shadow::default()
    };
    let mut stage_id = None;
    let mut stage_rect = None;
    let mut dot_id = None;
    crate::app::test_frame(
        &ctx,
        RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(280.0, 320.0))),
            ..Default::default()
        },
        |ui| {
            let response = stage(ui, &mut shadow);
            stage_id = Some(response.id);
            stage_rect = Some(response.rect);
            dot_id = Some(ui.make_persistent_id(("shadow-snap", 0)));
        },
    );
    ctx.memory_mut(|memory| memory.request_focus(stage_id.unwrap()));
    let output = press_key(&ctx, &mut shadow, Key::ArrowRight);
    assert_eq!(shadow.angle, 0.0);
    assert!(output.shapes.iter().any(|shape| matches!(
        &shape.shape,
        Shape::Rect(rect) if rect.stroke.width == 1.5
    )));
    press_key(&ctx, &mut shadow, Key::ArrowLeft);
    assert_eq!(shadow.angle, 359.0);
    press_key(&ctx, &mut shadow, Key::ArrowUp);
    assert_eq!(shadow.distance, 1.0);
    press_key(&ctx, &mut shadow, Key::ArrowDown);
    press_key(&ctx, &mut shadow, Key::ArrowDown);
    assert_eq!(shadow.distance, 0.0);

    let _ = stage_rect;
    ctx.memory_mut(|memory| memory.request_focus(dot_id.unwrap()));
    let output = press_key(&ctx, &mut shadow, Key::Space);
    assert_eq!(shadow.angle, 225.0);
    assert_eq!(shadow.distance, 25.0);
    assert!(output.shapes.iter().any(|shape| matches!(
        &shape.shape,
        Shape::Circle(circle) if (circle.radius - 11.0).abs() < 0.01 && circle.stroke.width == 1.5
    )));
}
