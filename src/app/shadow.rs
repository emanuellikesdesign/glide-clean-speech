//! Interactive shadow direction, distance, intensity and blur controls.

use egui::{Color32, CornerRadius, EventFilter, Key, Pos2, Rect, Response, Sense, Stroke, Ui, Vec2, vec2};

use super::theme::{self, pal};
use super::{panel, widgets};
use crate::project::model::{CameraStyle, Shadow};

const STAGE: f32 = 288.0;
pub(super) const PAD_HEIGHT: f32 = 172.0 * 0.8;
const DIRECTIONS: [(&str, f64, f32, f32); 8] = [
    ("Top left", 225.0, 0., 0.),
    ("Top", 270.0, 0.5, 0.),
    ("Top right", 315.0, 1., 0.),
    ("Left", 180.0, 0., 0.5),
    ("Right", 0.0, 1., 0.5),
    ("Bottom left", 135.0, 0., 1.),
    ("Bottom", 90.0, 0.5, 1.),
    ("Bottom right", 45.0, 1., 1.),
];

#[derive(Clone, Copy)]
enum DragMode {
    Handle,
    Torch,
}

#[derive(Clone, Copy)]
struct StageDrag {
    mode: DragMode,
    start: Pos2,
    initial: Shadow,
}

#[derive(Clone, Copy, Debug)]
struct Geometry {
    ux: f32,
    uy: f32,
    torch: Vec2,
    handle: Vec2,
}

fn normalize_angle(angle: f64) -> f64 {
    angle.rem_euclid(360.0)
}

/// Where the drag handle sits for a distance, in the scaled units `map_point`
/// and `pointer_offset` use. Zero sits on the subject's edge and 100 on the
/// stage's edge along the current angle, so full distance reaches the corner
/// on a diagonal.
fn handle_radius(rect: Rect, angle: f64, distance: f64) -> f32 {
    let (uy, ux) = (normalize_angle(angle).to_radians() as f32).sin_cos();
    let scale = STAGE / rect.height();
    let half = (rect.size() - vec2(36.0, 36.0)) / 2.0 * scale;
    // How far the stage edge is from the centre along this angle: the first
    // edge the ray meets, which is the corner on a diagonal.
    let edge = if ux == 0.0 {
        half.y
    } else if uy == 0.0 {
        half.x
    } else {
        (half.x / ux.abs()).min(half.y / uy.abs())
    };
    // Walk back from the corner to the subject, and add the subject's half size.
    24.0 + (edge - 24.0) * (distance.clamp(0.0, 100.0) as f32 / 100.0)
}

fn geometry(rect: Rect, shadow: &Shadow) -> Geometry {
    let angle = normalize_angle(shadow.angle).to_radians() as f32;
    let (uy, ux) = angle.sin_cos();
    let u = vec2(ux, uy);
    let radius = handle_radius(rect, shadow.angle, shadow.distance);
    Geometry {
        ux,
        uy,
        torch: u * -100.0,
        handle: u * radius,
    }
}

/// The stage the paint code and tests measure against: the widget's own size.
fn stage_rect() -> Rect {
    Rect::from_center_size(Pos2::ZERO, vec2(277.0, PAD_HEIGHT))
}

fn map_point(rect: Rect, offset: Vec2) -> Pos2 {
    rect.center() + offset * (rect.height() / STAGE)
}

fn pointer_offset(rect: Rect, pointer: Pos2) -> Vec2 {
    (pointer - rect.center()) * (STAGE / rect.height())
}

/// Distance for a handle position, the inverse of `handle_radius`.
fn pointer_distance(rect: Rect, offset: Vec2) -> f64 {
    let angle = offset.angle().to_degrees() as f64;
    let edge = handle_radius(rect, angle, 100.0);
    let inner = handle_radius(rect, angle, 0.0);
    ((offset.length() - inner) / (edge - inner) * 100.0).round().clamp(0.0, 100.0) as f64
}

fn update_from_pointer(shadow: &mut Shadow, mode: DragMode, offset: Vec2) {
    if offset == Vec2::ZERO {
        if matches!(mode, DragMode::Handle) {
            shadow.distance = 0.0;
        }
        return;
    }
    let pointer_angle = offset.y.atan2(offset.x).to_degrees() as f64;
    match mode {
        DragMode::Handle => {
            shadow.angle = pointer_angle.round().rem_euclid(360.0);
            shadow.distance = pointer_distance(stage_rect(), offset);
        }
        DragMode::Torch => {
            shadow.angle = (pointer_angle + 180.0).round().rem_euclid(360.0);
        }
    }
}

fn nudge(shadow: &mut Shadow, angle_delta: i32, distance_delta: f64) {
    if angle_delta != 0 {
        shadow.angle = normalize_angle((shadow.angle + angle_delta as f64).round());
    }
    if distance_delta != 0. {
        shadow.distance = (shadow.distance + distance_delta).round().clamp(0.0, 100.0);
    }
}

pub(super) fn controls(ui: &mut Ui, shadow: &mut Shadow) {
    controls_for(ui, shadow, None);
}

pub(super) fn controls_for(ui: &mut Ui, shadow: &mut Shadow, camera: Option<CameraStyle>) {
    ui.spacing_mut().item_spacing.y = theme::ROW_GAP;
    stage_for(ui, shadow, camera);
    let [a, b] = panel::pair(ui);
    panel::percent(ui, a, "Intensity", &mut shadow.intensity, 0. ..=150., 1.);
    panel::number(ui, b, "Angle", &mut shadow.angle, 0. ..=360., 1., "°");
    let [a, b] = panel::pair(ui);
    panel::number(ui, a, "Distance", &mut shadow.distance, 0. ..=100., 1., "px");
    panel::number(ui, b, "Blur", &mut shadow.blur, 0. ..=100., 1., "px");
}

fn snap_point(rect: Rect, x: f32, y: f32) -> Pos2 {
    rect.shrink(18.).lerp_inside(vec2(x, y))
}

#[cfg(test)]
fn stage(ui: &mut Ui, shadow: &mut Shadow) -> Response {
    stage_for(ui, shadow, None)
}

fn stage_for(ui: &mut Ui, shadow: &mut Shadow, camera: Option<CameraStyle>) -> Response {
    let available = ui.available_rect_before_wrap();
    let width = available.width().min(277.);
    let rect = Rect::from_min_size(
        egui::pos2(available.left() + (available.width() - width) / 2.0, available.top()),
        vec2(width, PAD_HEIGHT),
    );
    let mut response = ui.allocate_rect(rect, Sense::click_and_drag());
    let before = *shadow;
    let pressed = ui.input(|input| input.pointer.primary_pressed()) && response.is_pointer_button_down_on();
    if pressed {
        response.request_focus();
        if let Some(pointer) = response.interact_pointer_pos() {
            let handle = map_point(rect, geometry(rect, shadow).handle);
            let mode = if pointer.distance(handle) < 18.0 {
                DragMode::Handle
            } else {
                DragMode::Torch
            };
            ui.data_mut(|data| data.insert_temp(response.id, StageDrag { mode, start: pointer, initial: before }));
        }
    }
    if response.drag_stopped()
        || ui.input(|input| !input.pointer.primary_down() || input.key_pressed(Key::Escape))
    {
        ui.data_mut(|data| data.remove::<StageDrag>(response.id));
    } else if response.is_pointer_button_down_on()
        && let Some(pointer) = response.interact_pointer_pos()
        && let Some(drag) = ui.data(|data| data.get_temp::<StageDrag>(response.id))
    {
        match drag.mode {
            DragMode::Handle if pointer == drag.start => {
                shadow.angle = drag.initial.angle;
                shadow.distance = drag.initial.distance;
            }
            DragMode::Handle => {
                let delta = (pointer - drag.start) * (STAGE / rect.height());
                update_from_pointer(shadow, drag.mode, geometry(rect, &drag.initial).handle + delta);
            }
            DragMode::Torch => update_from_pointer(shadow, drag.mode, pointer_offset(rect, pointer)),
        }
    }

    if response.has_focus() {
        ui.memory_mut(|memory| {
            memory.set_focus_lock_filter(
                response.id,
                EventFilter {
                    horizontal_arrows: true,
                    vertical_arrows: true,
                    ..Default::default()
                },
            );
        });
        let (left, right, up, down) = ui.input(|input| {
            (
                input.num_presses(Key::ArrowLeft),
                input.num_presses(Key::ArrowRight),
                input.num_presses(Key::ArrowUp),
                input.num_presses(Key::ArrowDown),
            )
        });
        if left + right + up + down > 0 {
            nudge(shadow, right as i32 - left as i32, up as f64 - down as f64);
        }
    }

    let scale = rect.height() / STAGE;
    let initial = geometry(rect, shadow);
    let size = camera.map_or(Vec2::splat(48. * scale), |style| {
        use crate::engine::{camera, geom::v2};
        let bubble = camera::bubble_rect_for_style(v2(160., 90.), &style, v2(16., 9.), style.size, style.position);
        let size = vec2(bubble.w as f32, bubble.h as f32);
        size * (64. / size.max_elem().max(1.)).min(1.)
    });
    let object_rect = Rect::from_center_size(map_point(rect, Vec2::ZERO), size);
    let object_hit = Rect::from_center_size(object_rect.center(), vec2(32.0, 32.0));
    let object = ui.interact(
        object_hit,
        ui.make_persistent_id("shadow-object"),
        Sense::click_and_drag(),
    );
    if ui.input(|input| input.pointer.any_pressed()) && object.is_pointer_button_down_on() {
        object.request_focus();
    }
    if object.clicked() {
        shadow.distance = 0.0;
    }
    object.widget_info(|| {
        egui::WidgetInfo::selected(
            egui::WidgetType::RadioButton,
            ui.is_enabled(),
            shadow.distance == 0.0,
            "No offset",
        )
    });
    let object = object.on_hover_text("No offset");

    let mut dots = Vec::with_capacity(DIRECTIONS.len());
    for (index, &(name, angle, x, y)) in DIRECTIONS.iter().enumerate() {
        let center = snap_point(rect, x, y);
        let offset = pointer_offset(rect, center);
        // Keep the light and the drag handle reachable at the edge of the stage.
        if (offset - initial.torch).length() < 34.0 || (offset - initial.handle).length() < 34.0 {
            continue;
        }
        let hit = Rect::from_center_size(center, vec2(32.0, 32.0));
        let dot = ui.interact(
            hit,
            ui.make_persistent_id(("shadow-snap", index)),
            Sense::click_and_drag(),
        );
        if ui.input(|input| input.pointer.any_pressed()) && dot.is_pointer_button_down_on() {
            dot.request_focus();
        }
        if dot.clicked() {
            shadow.angle = angle;
            if shadow.distance == 0.0 {
                shadow.distance = Shadow::default().distance;
            }
        }
        let selected = shadow.distance > 0.0 && normalize_angle(shadow.angle) == angle;
        dot.widget_info(|| {
            egui::WidgetInfo::selected(egui::WidgetType::RadioButton, ui.is_enabled(), selected, name)
        });
        let dot = dot
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(name);
        dots.push((center, dot));
    }

    let geometry = geometry(rect, shadow);
    let canvas = widgets::ControlCanvas::new(rect);
    let painter = ui.painter_at(rect);
    let p = pal(ui);
    canvas.fill(&painter, p);
    paint_beam(&painter, rect, shadow, geometry, p.accent_line);
    if let Some(style) = camera {
        let offset = vec2(geometry.ux, geometry.uy) * (shadow.distance as f32 * scale);
        camera_silhouette(&painter, object_rect.translate(offset), &style, shadow.blur as f32 * scale, shadow.intensity as f32 * 0.6);
    } else {
        paint_shadow(&painter, rect, shadow, geometry);
    }
    paint_object(ui, &object, object_rect, shadow, geometry, scale, camera);
    let drag_mode = ui.data(|data| data.get_temp::<StageDrag>(response.id)).map(|drag| drag.mode);
    let over_torch = ui
        .input(|input| input.pointer.hover_pos().or(input.pointer.interact_pos()))
        .is_some_and(|pointer| pointer.distance(map_point(rect, geometry.torch)) <= 16.0);
    let over_child = object.hovered()
        || object.is_pointer_button_down_on()
        || over_torch
        || dots.iter().any(|(_, dot)| dot.hovered() || dot.is_pointer_button_down_on());
    paint_handle(
        &painter,
        rect,
        geometry,
        p,
        ui.visuals().dark_mode,
        response.hovered() && !over_child,
        response.is_pointer_button_down_on() && !over_child && !matches!(drag_mode, Some(DragMode::Torch)),
    );
    paint_torch(ui, rect, geometry, p);
    for (center, dot) in &dots {
        widgets::radio_dot(ui, dot, *center, false);
    }
    paint_corner_masks(&painter, rect, p.inspector);

    let painter = ui.painter();
    canvas.chrome(painter, p, response.has_focus());
    if *shadow != before {
        response.mark_changed();
    }
    response.widget_info(|| {
        egui::WidgetInfo::labeled(
            egui::WidgetType::Other,
            ui.is_enabled(),
            format!("Shadow angle {}°, distance {} px. Left and right arrows change angle. Up and down arrows change distance.", normalize_angle(shadow.angle), shadow.distance),
        )
    });
    let cursor = if response.is_pointer_button_down_on() {
        egui::CursorIcon::Grabbing
    } else {
        egui::CursorIcon::Grab
    };
    response.on_hover_cursor(cursor).on_hover_text(
        "Drag to adjust the shadow.",
    )
}

fn paint_corner_masks(painter: &egui::Painter, rect: Rect, color: Color32) {
    use std::f32::consts::{FRAC_PI_2, PI};
    let radius = 8.0;
    let corners = [
        (rect.right_top(), egui::pos2(rect.right() - radius, rect.top() + radius), -FRAC_PI_2),
        (rect.right_bottom(), egui::pos2(rect.right() - radius, rect.bottom() - radius), 0.0),
        (rect.left_bottom(), egui::pos2(rect.left() + radius, rect.bottom() - radius), FRAC_PI_2),
        (rect.left_top(), egui::pos2(rect.left() + radius, rect.top() + radius), PI),
    ];
    for (square, center, start) in corners {
        let arc: Vec<Pos2> = (0..=16)
            .map(|index| {
                let angle = start + index as f32 / 16.0 * FRAC_PI_2;
                center + vec2(angle.cos(), angle.sin()) * radius
            })
            .collect();
        for pair in arc.windows(2) {
            painter.add(egui::Shape::convex_polygon(
                vec![square, pair[0], pair[1]],
                color,
                Stroke::NONE,
            ));
        }
    }
}

fn with_alpha(color: Color32, alpha: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(
        color.r(),
        color.g(),
        color.b(),
        (alpha.clamp(0.0, 1.0) * 255.0).round() as u8,
    )
}

fn paint_beam(painter: &egui::Painter, rect: Rect, shadow: &Shadow, geometry: Geometry, accent: Color32) {
    let u = vec2(geometry.ux, geometry.uy);
    let perpendicular = vec2(-geometry.uy, geometry.ux);
    let blur = shadow.blur.clamp(0.0, 100.0) as f32;
    let intensity = shadow.intensity.clamp(0.0, 1.5) as f32;
    // Keep the far edge beyond the stage at every rotation, including its stroke.
    let reach = (rect.size().length() * 0.5 + 2.) * STAGE / rect.height();
    let spread = (225. + blur * 0.8) / 286.;
    let width = 11. + (reach + 86.) * spread;
    let points = [
        (-86.0, -11.0),
        (reach, -width),
        (reach, width),
        (-86.0, 11.0),
    ]
    .map(|(distance, offset)| map_point(rect, u * distance + perpendicular * offset));
    let glow = 0.4 + intensity / 1.66;
    widgets::gradient_polygon(
        painter,
        points,
        with_alpha(theme::YELLOW, 0.16 * glow),
        with_alpha(theme::YELLOW, 0.04 * glow),
    );
    painter.add(egui::Shape::closed_line(
        points.to_vec(),
        Stroke::new(1.0, with_alpha(accent, 0.4 * glow)),
    ));
}

fn paint_shadow(painter: &egui::Painter, rect: Rect, shadow: &Shadow, geometry: Geometry) {
    let u = vec2(geometry.ux, geometry.uy);
    let perpendicular = vec2(-geometry.uy, geometry.ux);
    let blur = shadow.blur.clamp(0.0, 100.0) as f32;
    let intensity = shadow.intensity.clamp(0.0, 1.5) as f32;
    let length = geometry.handle.length() + 76.0;
    const LAYERS: usize = 8;
    for layer in 0..LAYERS {
        let t = layer as f32 / (LAYERS - 1) as f32;
        let softness = (1.0 + blur / 8.0) * (1.0 - t);
        let points = [
            (-softness, -23.0 - softness),
            (length + softness, -38.0 - softness * 1.5),
            (length + softness, 38.0 + softness * 1.5),
            (-softness, 23.0 + softness),
        ]
        .map(|(distance, offset)| map_point(rect, u * distance + perpendicular * offset));
        let alpha = intensity * 0.6 * 0.18;
        widgets::gradient_polygon(
            painter,
            points,
            Color32::from_black_alpha((alpha * 255.0).round() as u8),
            Color32::TRANSPARENT,
        );
    }
}

fn camera_outline(rect: Rect, style: &CameraStyle) -> Vec<Pos2> {
    let radius = style.radius(rect.width() as f64, rect.height() as f64);
    widgets::bubble_outline(rect, radius as f32, style.squircle_exponent() as f32)
}

pub(super) fn camera_silhouette(painter: &egui::Painter, rect: Rect, style: &CameraStyle, blur: f32, opacity: f32) {
    let layers = if blur > 0. { 12 } else { 1 };
    let alpha = 1. - (1. - opacity.clamp(0., 0.99)).powf(1. / layers as f32);
    for i in 0..layers {
        let spread = ((i as f32 + 0.5) / layers as f32 - 0.5) * blur * 2.;
        let layer = rect.expand(spread);
        if layer.is_positive() {
            painter.add(egui::Shape::convex_polygon(camera_outline(layer, style),
                Color32::from_black_alpha((255. * alpha).round() as u8), Stroke::NONE));
        }
    }
}

fn paint_object(
    ui: &Ui,
    response: &Response,
    rect: Rect,
    shadow: &Shadow,
    geometry: Geometry,
    scale: f32,
    camera: Option<CameraStyle>,
) {
    let p = pal(ui);
    let painter = ui.painter();
    let radius = CornerRadius::same((12.0 * scale).round() as u8);
    let fill = if response.is_pointer_button_down_on() {
        theme::blend(p.control, p.pressed)
    } else if response.hovered() {
        theme::blend(p.control, p.hover)
    } else {
        p.control
    };
    let outline = if let Some(style) = camera {
        let points = camera_outline(rect, &style);
        painter.add(egui::Shape::convex_polygon(points.clone(), fill, Stroke::new(1., p.control_border)));
        points
    } else {
        painter.rect(rect, radius, fill, Stroke::new(1., p.control_border), egui::StrokeKind::Inside);
        widgets::bubble_outline(rect, 12.0 * scale, 0.0)
    };
    let torch_direction = vec2(-geometry.ux, -geometry.uy);
    let lit = |point: Pos2| {
        (point - rect.center()).normalized().dot(torch_direction) > 0.15
    };
    let start = (0..outline.len()).find(|&index| !lit(outline[index])).unwrap_or(0);
    let mut run = Vec::new();
    for step in 0..=outline.len() {
        let point = outline[(start + step) % outline.len()];
        if lit(point) {
            run.push(point);
        } else if !run.is_empty() {
            if run.len() > 1 {
                painter.add(egui::Shape::line(std::mem::take(&mut run), Stroke::new(1.5, p.secondary)));
            }
            run.clear();
        }
    }
    if run.len() > 1 {
        painter.add(egui::Shape::line(run, Stroke::new(1.5, p.secondary)));
    }
    if shadow.distance == 0.0 {
        painter.circle_filled(rect.center(), 4.0 * scale, theme::accent());
        painter.circle_filled(rect.center(), 1.5 * scale, theme::ON_YELLOW);
    }
    if response.has_focus() {
        painter.rect_stroke(
            rect.expand(2.0),
            CornerRadius::same((12.0 * scale + 2.0).round() as u8),
            Stroke::new(1.5, p.accent_line),
            egui::StrokeKind::Outside,
        );
    }
}

fn paint_handle(
    painter: &egui::Painter,
    rect: Rect,
    geometry: Geometry,
    p: theme::Palette,
    dark: bool,
    hovered: bool,
    pressed: bool,
) {
    widgets::Knob::new(map_point(rect, geometry.handle), true)
        .hovered(hovered)
        .pressed(pressed)
        .paint(painter, p, dark);
}

fn paint_torch(ui: &Ui, rect: Rect, geometry: Geometry, p: theme::Palette) {
    super::icons::Icon::Flashlight.paint_rotated(
        ui,
        map_point(rect, geometry.torch),
        20.0,
        p.text,
        geometry.uy.atan2(geometry.ux),
    );
}

#[cfg(test)]
mod tests;
