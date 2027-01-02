//! Small UI building blocks in the macOS/paper-rs style.

use egui::{Color32, CornerRadius, Response, RichText, Sense, Stroke, Ui, pos2, vec2};

use super::theme::{self, pal};
pub use super::icons::Icon;

use super::{motion, panel};

mod box_model;
mod buttons;
mod color;
mod controls;
mod fields;
mod menus;
pub mod modal;
mod position;
mod scroll;
mod sliders;

pub use box_model::*;
pub use buttons::*;
pub use color::*;
pub use controls::*;
pub use fields::*;
pub use menus::*;
pub use position::*;
pub use scroll::*;
pub use sliders::*;

pub const SCROLL_GUTTER: i8 = (3. * theme::GRID) as i8;

pub fn panel_spacing(ui: &mut Ui) {
    // Root panels harmonize vertical rhythm without changing established row gutters.
    ui.spacing_mut().item_spacing.y = theme::ROW_GAP;
}

/// Apply a role's leading to egui widgets that derive it from font metrics.
pub fn with_role_leading<R>(ui: &mut Ui, role: theme::TypeRole, add: impl FnOnce(&mut Ui) -> R) -> R {
    let row_height = ui.fonts_mut(|fonts| fonts.row_height(&role.font()));
    let previous = ui.spacing().extra_text_line_spacing;
    ui.spacing_mut().extra_text_line_spacing = role.line_height() - row_height;
    let result = add(ui);
    ui.spacing_mut().extra_text_line_spacing = previous;
    result
}

/// Keep a fixed gap inside the scroll area so the handle stays draggable.
pub fn inspector_content(ui: &mut Ui) {
    ui.set_max_width((ui.available_width() - f32::from(SCROLL_GUTTER)).max(0.0));
}

pub fn inspector_margin(top: i8) -> egui::Margin {
    egui::Margin {
        top,
        right: theme::PANEL_INSET - SCROLL_GUTTER,
        ..egui::Margin::same(theme::PANEL_INSET)
    }
}

/// The one hover bubble: compact padding, no shadow, placed beside or above its target.
fn tooltip(ui: &Ui, response: &Response, label: &str, align: egui::RectAlign, gap: f32) {
    let frame = egui::Frame::popup(ui.style())
        .stroke(ui.visuals().widgets.noninteractive.bg_stroke)
        .inner_margin(theme::TOOLTIP_INSET)
        .corner_radius(7)
        .shadow(egui::epaint::Shadow::NONE);
    egui::Popup::from_response(response)
        .kind(egui::PopupKind::Tooltip)
        .frame(frame)
        .align(align)
        .gap(gap)
        .interactable(false)
        .show(|ui| {
            ui.set_max_width(240.);
            ui.label(label);
        });
}

pub fn left_tooltip(ui: &Ui, response: &Response, gap: f32, label: &str) {
    tooltip(ui, response, label, egui::RectAlign::LEFT, gap);
}

/// Tooltip for a control in a horizontal toolbar: above the control, flipping below
/// when the toolbar sits at the top edge of the window.
pub fn toolbar_tooltip(ui: &Ui, response: &Response, label: &str) {
    if response.hovered() && !response.is_pointer_button_down_on() {
        tooltip(ui, response, label, egui::RectAlign::TOP, theme::ROW_GAP);
    }
}

/// egui already advances by item_spacing after each widget.
pub fn gap(ui: &mut Ui, points: f32) {
    let extra = points - ui.spacing().item_spacing.y;
    if extra > 0.0 {
        ui.add_space(extra);
    }
}

/// Horizontal counterpart to `gap`: the resulting distance includes egui's
/// automatic item spacing rather than adding to it a second time.
pub fn gap_x(ui: &mut Ui, points: f32) {
    let extra = points - ui.spacing().item_spacing.x;
    if extra > 0.0 {
        ui.add_space(extra);
    }
}

pub fn heading(ui: &mut Ui, title: &str) {
    gap(ui, theme::SECTION_GAP);
    heading_text(ui, title);
}

pub fn heading_text(ui: &mut Ui, title: &str) -> Response {
    let response = ui.label(title_style(ui, title));
    gap(ui, theme::HEADING_GAP);
    response
}

fn title_style(ui: &Ui, title: &str) -> RichText {
    theme::text(theme::TypeRole::Heading, title, pal(ui).text)
}

pub fn heading_row(ui: &mut Ui, title: &str, trailing: impl FnOnce(&mut Ui)) {
    ui.horizontal(|ui| {
        ui.label(title_style(ui, title));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), trailing);
    });
    gap(ui, theme::HEADING_GAP);
}

/// A titled inspector section.
pub fn section(ui: &mut Ui, title: &str, add: impl FnOnce(&mut Ui)) {
    if ui.min_rect().height() > 0.0 {
        gap(ui, theme::SECTION_GAP);
    }
    heading_text(ui, title);
    add(ui);
}

/// Center the line between widget bounds, accounting for egui's automatic row spacing.
pub fn panel_divider(ui: &mut Ui) {
    divider(ui, theme::TASK_GAP / 2.);
}

pub fn menu_divider(ui: &mut Ui) {
    divider(ui, theme::ROW_GAP);
}

fn divider(ui: &mut Ui, inset: f32) {
    gap(ui, inset);
    let y = ui.cursor().top();
    ui.painter().hline(ui.available_rect_before_wrap().x_range(), y, Stroke::new(1.0, pal(ui).separator));
    ui.add_space(inset);
}

pub fn divided_section(ui: &mut Ui, title: &str, add: impl FnOnce(&mut Ui)) {
    panel_divider(ui);
    heading_text(ui, title);
    add(ui);
}

pub fn disclosure(title: impl Into<egui::WidgetText>) -> egui::CollapsingHeader {
    egui::CollapsingHeader::new(title).icon(|ui, openness, response| {
        let color = if response.hovered() || response.has_focus() { pal(ui).text } else { pal(ui).secondary };
        let openness = egui_animation::easing::cubic_in_out(openness);
        Icon::AngleRight.paint_rotated(
            ui,
            response.rect.center(),
            12.0,
            color,
            openness * std::f32::consts::FRAC_PI_2,
        );
    })
}

/// Label on the left, control on the right.
pub fn row(ui: &mut Ui, label: &str, add: impl FnOnce(&mut Ui)) {
    control_row(ui, label, theme::CONTROL_H, |ui| {
        ui.spacing_mut().interact_size.y = theme::CONTROL_H;
        add(ui);
    });
}

fn control_row_styled(ui: &mut Ui, label: &str, height: f32, role: theme::TypeRole, color: Color32, add: impl FnOnce(&mut Ui)) {
    ui.allocate_ui_with_layout(vec2(ui.available_width(), height), egui::Layout::left_to_right(egui::Align::Center), |ui| {
        ui.label(theme::text(role, label, color));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), add);
    });
}

pub fn control_row(ui: &mut Ui, label: &str, height: f32, add: impl FnOnce(&mut Ui)) {
    control_row_styled(ui, label, height, theme::TypeRole::Body, pal(ui).text, add);
}

pub fn metadata_row(ui: &mut Ui, label: &str, height: f32, add: impl FnOnce(&mut Ui)) {
    control_row_styled(ui, label, height, theme::TypeRole::SmallLabel, pal(ui).secondary, add);
}

pub fn small_label(ui: &mut Ui, text: &str) -> Response {
    ui.label(theme::text(theme::TypeRole::SmallLabel, text, pal(ui).secondary))
}

pub fn gradient_polygon(painter: &egui::Painter, points: [egui::Pos2; 4], near: Color32, far: Color32) {
    let mut mesh = egui::Mesh::default();
    for (point, color) in points.into_iter().zip([near, far, far, near]) {
        mesh.colored_vertex(point, color);
    }
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    painter.add(mesh);
}

pub fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgba_premultiplied(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()), l(a.a(), b.a()))
}

#[cfg(test)]
mod tests;

/// Single-line input with the same height, font and padding as every dropdown.
pub fn singleline_text_edit<'t>(text: &'t mut dyn egui::TextBuffer) -> egui::TextEdit<'t> {
    egui::TextEdit::singleline(text)
        .min_size(vec2(0.0, theme::CONTROL_H))
        .margin(egui::Margin::symmetric(8, theme::DETAIL_GAP as i8))
        .vertical_align(egui::Align::Center)
        .font(theme::TypeRole::Body.font())
}

/// Small secondary caption text.
pub fn caption(ui: &mut Ui, text: &str) -> Response {
    ui.label(theme::text(theme::TypeRole::Caption, text, pal(ui).secondary))
}

/// A description attached to the preceding title or control in a vertical panel.
/// It uses the same element gap as other sibling rows; 4 pt is reserved for
/// details inside a composite control.
pub fn description(ui: &mut Ui, text: &str) -> Response {
    caption(ui, text)
}

/// Format milliseconds as m:ss.t
pub fn fmt_time(ms: f64) -> String {
    let s = (ms / 1000.0).max(0.0);
    format!("{}:{:04.1}", (s / 60.0) as u64, s % 60.0)
}

pub fn camera_look(ui: &mut Ui, c: &mut crate::project::model::CameraStyle) -> bool {
    let before = *c;
    super::panel::begin(ui);
    super::panel::camera_look(ui, c);
    super::panel::camera_shadow(ui, c);
    *c != before
}
