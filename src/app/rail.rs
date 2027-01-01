//! Navigation shared by recording setup and the editor.
use super::{editor::Tab, icons::Icon, theme::pal};
use egui::{Sense, Stroke, StrokeKind, Ui, vec2};

pub const WIDTH: f32 = 60.;
pub(super) const ICON_SIZE: f32 = 16.;

pub(super) fn canvas(ui: &Ui) -> egui::Color32 {
    if ui.visuals().dark_mode { egui::Color32::from_rgb(28, 28, 30) } else { egui::Color32::from_rgb(228, 228, 231) }
}

fn panel(ui: &mut Ui, id: &'static str, contents: impl FnOnce(&mut Ui)) {
    let p = pal(ui);
    egui::Panel::right(id)
        .exact_size(WIDTH)
        .resizable(false)
        .show_separator_line(false)
        .frame(egui::Frame::new().fill(if id == "capture-rail" { p.window } else { canvas(ui) }).inner_margin(8))
        .show(ui, |ui| {
            let height = ui.available_height();
            egui::Frame::new().fill(p.inspector).corner_radius(22).inner_margin(3).stroke(Stroke::new(1., p.separator)).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 2.;
                let area = egui::ScrollArea::vertical().max_height((height - 8.).max(36.))
                    .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden);
                super::widgets::scroll_with_fades_on(ui, area, false, p.inspector, |ui, _| contents(ui));
            });
        });
}

fn highlight(ui: &Ui, index: Option<usize>) {
    let id = ui.id().with("rail-highlight");
    let Some(index) = index else {
        ui.data_mut(|d| d.remove::<bool>(id));
        return;
    };
    if !ui.data(|d| d.get_temp::<bool>(id).unwrap_or(false)) {
        super::motion::set_value(ui, id, index as f32);
        ui.data_mut(|d| d.insert_temp(id, true));
    }
    let y = super::motion::value(ui, id, index as f32) * (36. + ui.spacing().item_spacing.y);
    let rect = egui::Rect::from_min_size(ui.next_widget_position() + vec2(0., y), vec2(36., 36.));
    ui.painter().rect_filled(rect, 18, pal(ui).pressed);
}

pub fn setup_hidden(ui: &Ui) -> bool {
    ui.data(|d| d.get_temp(egui::Id::new("setup-hidden")).unwrap_or(false))
}

pub fn setup(ui: &mut Ui, script: &mut bool) {
    let hidden = setup_hidden(ui);
    panel(ui, "capture-rail", |ui| {
        highlight(ui, (!hidden).then_some(usize::from(*script)));
        let capture = button(ui, None, "Capture", !hidden && !*script);
        let prompter = button(ui, Some(Tab::Teleprompter), "Teleprompter", !hidden && *script);
        if capture || prompter {
            ui.data_mut(|d| d.insert_temp(egui::Id::new("setup-hidden"), !hidden && *script == prompter));
            *script = prompter;
        }
    });
}

pub fn editor(ui: &mut Ui, selected: Option<Tab>) -> Option<Tab> {
    let mut next = None;
    panel(ui, "editor-rail", |ui| {
        highlight(ui, Tab::ALL.iter().position(|(tab, _)| Some(*tab) == selected));
        for (tab, label) in Tab::ALL {
            if button(ui, Some(tab), label, selected == Some(tab)) {
                next = Some(tab);
            }
        }
    });
    next
}

pub(super) const fn icon(tab: Option<Tab>) -> Icon {
    match tab {
        None => Icon::VideoCamera,
        Some(Tab::Background) => Icon::Video,
        Some(Tab::Cursor) => Icon::Cursor,
        Some(Tab::Camera) => Icon::Camera,
        Some(Tab::Animation) => Icon::Bolt,
        Some(Tab::Audio) => Icon::VolumeHigh,
        Some(Tab::Transcript) => Icon::AlignTextJustify,
        Some(Tab::Fillers) => Icon::CommentsSlash,
        Some(Tab::Shortcuts) => Icon::Command,
        Some(Tab::Teleprompter) => Icon::Indent,
    }
}

fn button(ui: &mut Ui, tab: Option<Tab>, label: &str, selected: bool) -> bool {
    let (rect, response) = ui.allocate_exact_size(vec2(36., 36.), Sense::click());
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    response.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, selected, label));
    let p = pal(ui);
    let painter = ui.painter();
    if response.is_pointer_button_down_on() {
        painter.rect_filled(rect, 18, p.pressed);
    } else if !selected && response.hovered() {
        painter.rect_filled(rect, 18, p.hover);
    }
    if response.has_focus() {
        painter.rect_stroke(rect, 18, Stroke::new(1.5, p.text), StrokeKind::Inside);
    }
    let amount = super::motion::toggle(ui, response.id.with("selected"), selected);
    let color = super::widgets::lerp_color(if response.hovered() { p.text } else { p.secondary }, p.accent_text, amount);
    let hover = gesture(ui, response.id, response.hovered());
    paint_icon(ui, tab, rect.center(), color, hover);
    if response.clicked() {
        ui.ctx().request_repaint();
    }
    if response.hovered() && !response.is_pointer_button_down_on() {
        super::widgets::left_tooltip(ui, &response, 12., label);
    }
    response.clicked()
}

// Finish a short gesture even when the pointer moves across several icons.
fn gesture(ui: &Ui, id: egui::Id, hovered: bool) -> f32 {
    let now = ui.input(|i| i.time);
    let duration = ui.style().animation_time as f64 * 1.75;
    let progress = ui.data_mut(|d| {
        let (inside, start) = d.get_temp_mut_or_insert_with(id.with("gesture"), || (false, None));
        if hovered && !*inside && start.is_none() { *start = Some(now); }
        *inside = hovered;
        if duration <= 0. || start.is_some_and(|t| now - t >= duration) {
            *start = None;
        }
        start.map(|t| ((now - t) / duration) as f32)
    });
    if progress.is_some() { ui.ctx().request_repaint(); }
    progress.unwrap_or(0.)
}

fn paint_icon(ui: &Ui, tab: Option<Tab>, center: egui::Pos2, color: egui::Color32, hover: f32) {
    let glyph = icon(tab);
    if hover <= 0. || hover >= 1. {
        glyph.paint(ui, center, ICON_SIZE, color);
        return;
    }
    let beat = (hover * std::f32::consts::PI).sin().max(0.);
    let wave = (hover * std::f32::consts::TAU).sin() * beat;
    let bounds = egui::Rect::from_center_size(center, egui::Vec2::splat(ICON_SIZE));
    let part = |x, y, w, h, offset| {
        let pixels = egui::Rect::from_min_size(bounds.min + vec2(x, y) + offset, vec2(w, h));
        let uv = egui::Rect::from_min_size(egui::pos2(x / ICON_SIZE, y / ICON_SIZE), vec2(w, h) / ICON_SIZE);
        glyph.paint_part(ui, pixels, uv, color);
    };
    // One gesture on entry. A stationary pointer never loops the animation.
    let (x, y, size, angle) = match tab {
        None => (0., 0., 1.5 * beat, -0.08 * wave),
        Some(Tab::Background) => (1.5 * beat, 0., 0., 0.),
        Some(Tab::Camera) => (0., 0., 2. * beat, 0.),
        Some(Tab::Audio) => {
            part(0., 0., 8., 16., egui::Vec2::ZERO);
            part(8., 0., 8., 16., vec2(2. * beat, 0.));
            return;
        }
        Some(Tab::Teleprompter) => (0., -2. * beat, 0., 0.),
        Some(Tab::Transcript) => {
            part(0., 0., 16., 12., egui::Vec2::ZERO);
            part(0., 12., 16., 4., vec2(3. * beat, 0.));
            return;
        }
        Some(Tab::Fillers) => (0., 0., -1.5 * beat, -0.15 * beat),
        Some(Tab::Cursor) => (-1.6 * beat, -1.6 * beat, 0., 0.),
        Some(Tab::Animation) => (wave, -beat, beat, 0.18 * wave),
        Some(Tab::Shortcuts) => (0., beat, -2. * beat, 0.),
    };
    glyph.paint_rotated(ui, center + vec2(x, y), ICON_SIZE + size, color, angle);
}

#[cfg(test)]
mod tests;
