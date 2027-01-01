use super::*;

pub fn inspector_scroll_style(ui: &mut Ui) {
    ui.spacing_mut().scroll = egui::style::ScrollStyle {
        bar_width: 7.0,
        handle_min_length: 24.0,
        bar_inner_margin: 4.0,
        bar_outer_margin: 0.0,
        floating_allocated_width: 0.0,
        fade: egui::style::ScrollFadeStyle { strength: theme::SCRIM_STRENGTH, size: theme::SCRIM_SIZE },
        ..egui::style::ScrollStyle::floating()
    };
}

/// One eased falloff shared by every scrolling surface, panel, popup or track.
pub(super) const SCRIM_STEPS: usize = 24;

/// Opacity of the scrim from its outer edge (`0`) to its inner edge (`1`).
/// The smoothstep complement keeps the clipped edge fully covered and tapers
/// to zero without a visible seam on either end.
pub fn scrim_alpha(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    let s = t * t * (3. - 2. * t);
    1. - s
}

fn scrim_mesh(strip: egui::Rect, direction: egui::Direction, color: Color32, strength: f32) -> egui::Mesh {
    let mut mesh = egui::Mesh::default();
    for i in 0..=SCRIM_STEPS {
        let t = i as f32 / SCRIM_STEPS as f32;
        let tint = color.gamma_multiply(scrim_alpha(t) * strength);
        let (a, b) = match direction {
            egui::Direction::LeftToRight => {
                let x = egui::lerp(strip.left()..=strip.right(), t);
                (egui::pos2(x, strip.top()), egui::pos2(x, strip.bottom()))
            }
            egui::Direction::RightToLeft => {
                let x = egui::lerp(strip.right()..=strip.left(), t);
                (egui::pos2(x, strip.top()), egui::pos2(x, strip.bottom()))
            }
            egui::Direction::TopDown => {
                let y = egui::lerp(strip.top()..=strip.bottom(), t);
                (egui::pos2(strip.left(), y), egui::pos2(strip.right(), y))
            }
            egui::Direction::BottomUp => {
                let y = egui::lerp(strip.bottom()..=strip.top(), t);
                (egui::pos2(strip.left(), y), egui::pos2(strip.right(), y))
            }
        };
        mesh.colored_vertex(a, tint);
        mesh.colored_vertex(b, tint);
        if i > 0 {
            let base = (i as u32 - 1) * 2;
            mesh.add_triangle(base, base + 1, base + 2);
            mesh.add_triangle(base + 1, base + 3, base + 2);
        }
    }
    mesh
}

/// egui updates its offset after drawing the contents. Use the offset that
/// positioned this frame's content so the scrims never lead it by one frame.
pub fn scroll_with_fades<R>(
    ui: &mut Ui, area: egui::ScrollArea, horizontal: bool, draw: impl FnOnce(&mut Ui, egui::Rect) -> R,
) -> R {
    let surface = ui.stack().bg_color();
    scroll_scrimmed(ui, area, horizontal, surface, draw)
}

/// Like [`scroll_with_fades`], over an explicitly painted surface.
pub fn scroll_with_fades_on<R>(
    ui: &mut Ui, area: egui::ScrollArea, horizontal: bool, surface: Color32,
    draw: impl FnOnce(&mut Ui, egui::Rect) -> R,
) -> R {
    scroll_scrimmed(ui, area, horizontal, surface, draw)
}

fn scroll_scrimmed<R>(
    ui: &mut Ui, area: egui::ScrollArea, horizontal: bool, surface: Color32,
    draw: impl FnOnce(&mut Ui, egui::Rect) -> R,
) -> R {
    let fade = ui.spacing().scroll.fade;
    ui.spacing_mut().scroll.fade.strength = 0.;
    let output = area.show_viewport(ui, |ui, view| {
        ui.spacing_mut().scroll.fade = fade;
        let value = draw(ui, view);
        // Reserve the paint position before egui draws its scrollbar.
        let slots = [ui.painter().add(egui::Shape::Noop), ui.painter().add(egui::Shape::Noop)];
        (view.min, (value, slots))
    });
    ui.spacing_mut().scroll.fade = fade;
    let rect = output.inner_rect;
    let (origin, (value, slots)) = output.inner;
    let axis = usize::from(!horizontal);
    let overflow = output.content_size[axis] - rect.size()[axis];
    if overflow <= 0. || fade.size <= 0. || fade.strength <= 0. { return value; }
    let offset = origin[axis].clamp(0., overflow);
    use egui::Direction::*;
    let directions = if horizontal { [LeftToRight, RightToLeft] } else { [TopDown, BottomUp] };
    for ((distance, direction), slot) in [offset, overflow - offset].into_iter().zip(directions).zip(slots) {
        if distance <= 0. { continue; }
        let mut strip = rect;
        // The scrim grows with the hidden offset until it reaches its full size.
        let size = fade.size.min(distance).min(rect.size()[axis] * 0.5);
        if direction == LeftToRight || direction == TopDown {
            strip.max[axis] = strip.min[axis] + size;
        } else {
            strip.min[axis] = strip.max[axis] - size;
        }
        let mesh = scrim_mesh(strip, direction, surface, fade.strength);
        ui.painter().set(slot, egui::Shape::mesh(mesh));
    }
    value
}
