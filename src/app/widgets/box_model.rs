//! The box model: a small picture of a whole (a recording, a display) with
//! the part of it that is used outlined inside. The editor's Crop control
//! and recording setup's Area dimensions are both drawn with it.

use crate::engine::geom::Rect;

use super::*;

/// Height of the pad.
pub const PAD_HEIGHT: f32 = super::super::shadow::PAD_HEIGHT;

/// A box model. `source` is the whole, and `kept` is the part of it that
/// is used, as fractions of the source from its top-left corner.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BoxModel {
    pub source: (f64, f64),
    pub kept: Rect,
}

impl BoxModel {
    /// The size of the kept part, in the source's units.
    pub fn kept_size(&self) -> (f64, f64) {
        (self.source.0 * self.kept.w, self.source.1 * self.kept.h)
    }
}

/// Where the parts of a box model were drawn.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BoxPad {
    /// The whole source.
    pub outer: egui::Rect,
    /// The part that is used. It never shrinks below a readable size,
    /// however small it is in truth.
    pub inner: egui::Rect,
}

/// The heading of a box model: its title, and on the right the size of
/// the whole it shows (`Display · 1512 × 982`).
pub fn box_header(ui: &mut Ui, title: &str, whole: &str, source: (f64, f64)) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(title).font(theme::semibold(theme::BODY)).color(pal(ui).text));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            caption(ui, &format!("{whole} · {} × {}", source.0.round() as u32, source.1.round() as u32));
        });
    });
    gap(ui, theme::HEADING_GAP);
}

/// Draw a box model as wide as the ui, with `label` on the kept part.
/// What the model leaves out is tinted in the accent color.
pub fn box_pad(ui: &mut Ui, model: &BoxModel, label: &str) -> BoxPad {
    let (outer, _) = ui.allocate_exact_size(vec2(ui.available_width(), PAD_HEIGHT), Sense::hover());
    // Nested radii stay concentric: 8 pt outside, 4 pt after this moat.
    let canvas = outer.shrink(4.0);
    // Preserve a readable center even when both opposing edges are at 45 %.
    let max_x = ((canvas.width() - 120.0) / 2.0).max(24.0);
    let max_y = ((canvas.height() - 72.0) / 2.0).max(24.0);
    let kept = model.kept;
    let inset = |value: f64, max: f32| max * (value as f32 / 0.45).clamp(0.0, 1.0);
    let inner = egui::Rect::from_min_max(
        canvas.min + vec2(inset(kept.x, max_x), inset(kept.y, max_y)),
        canvas.max - vec2(inset(1.0 - kept.x - kept.w, max_x), inset(1.0 - kept.y - kept.h, max_y)),
    );
    let p = pal(ui);
    let painter = ui.painter();
    painter.rect_filled(outer, CornerRadius::same(8), p.field);
    let accent = |alpha| Color32::from_rgba_unmultiplied(p.accent_line.r(), p.accent_line.g(), p.accent_line.b(), alpha);
    let strength = (kept.x).max(kept.y).max(1.0 - kept.x - kept.w).max(1.0 - kept.y - kept.h);
    if strength > 0.001 {
        painter.rect_filled(canvas, CornerRadius::same(4), accent(14 + (strength as f32 * 20.0) as u8));
    }
    // Untouched edges inherit the outer radius; edges moved in use 6 pt.
    let radius = |value: f64| if value > 0.001 { 6 } else { 4 };
    let corners = CornerRadius {
        nw: radius(kept.x).max(radius(kept.y)),
        ne: radius(1.0 - kept.x - kept.w).max(radius(kept.y)),
        sw: radius(kept.x).max(radius(1.0 - kept.y - kept.h)),
        se: radius(1.0 - kept.x - kept.w).max(radius(1.0 - kept.y - kept.h)),
    };
    painter.rect_filled(inner, corners, p.inspector);
    if strength > 0.001 {
        painter.rect_stroke(inner, corners, Stroke::new(1.0, accent(96)), egui::StrokeKind::Inside);
    }
    if !label.is_empty() {
        painter.text(
            outer.center(),
            egui::Align2::CENTER_CENTER,
            label,
            theme::semibold(if outer.width() < 255. { 11. } else { theme::BODY }),
            p.text,
        );
    }
    BoxPad { outer, inner }
}

/// One value field of the pad, `width` points wide and centered on
/// `center`. `title` is drawn inside the field when there is one; `name`
/// labels it for tooltips and accessibility.
pub fn box_field(
    ui: &mut Ui,
    center: egui::Pos2,
    width: f32,
    title: &str,
    name: &str,
    value: &mut f64,
    range: std::ops::RangeInclusive<f64>,
    step: f64,
    unit: &str,
) -> bool {
    let rect = egui::Rect::from_center_size(center, vec2(width, theme::CONTROL_H));
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect).id_salt(name));
    panel::number_field(&mut child, rect, (title, name), value, range, step, unit)
}
