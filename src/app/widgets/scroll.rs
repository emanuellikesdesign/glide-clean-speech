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

/// A footer pinned to the bottom of the space a panel has left. The footer is
/// drawn first, so an action that commits a draft runs before the scrolling
/// rows below the header are rebuilt. Returns the footer's result and the
/// height left for the rows above it.
pub fn sticky_footer<R>(
    ui: &mut Ui,
    id_salt: impl std::hash::Hash + std::fmt::Debug,
    add: impl FnOnce(&mut Ui) -> R,
) -> (R, f32) {
    let area = ui.available_rect_before_wrap();
    let rect = area.with_min_y(area.bottom() - theme::CONTROL_H);
    let mut footer = ui.new_child(egui::UiBuilder::new().id_salt(id_salt).max_rect(rect));
    let result = add(&mut footer);
    let height = (rect.top() - theme::GROUP_GAP - ui.cursor().top()).max(0.0);
    (result, height)
}

/// A panel's scrolling rows: no scrollbar, the panel width fixed, and scrims
/// over `surface`. `height` caps the list, or is infinite for a list as long
/// as its rows; `shrink` lets a short list take only the height of its rows.
pub fn panel_scroll<R>(
    ui: &mut Ui,
    id_salt: impl std::hash::Hash + std::fmt::Debug,
    height: f32,
    shrink: bool,
    surface: Color32,
    body: impl FnOnce(&mut Ui) -> R,
) -> R {
    let area = egui::ScrollArea::vertical()
        .id_salt(id_salt)
        .max_height(height)
        .auto_shrink([false, shrink])
        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden);
    scroll_with_fades_on(ui, area, false, surface, |ui, _| body(ui))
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
