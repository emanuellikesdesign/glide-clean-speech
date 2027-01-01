use super::*;

/// Fit the gradient presets in one row.
pub fn color_tile_side(ui: &Ui) -> f32 {
    let columns = crate::project::model::GRADIENTS.len() as f32;
    (ui.available_width() - (columns - 1.0) * theme::ROW_GAP) / columns
}

pub fn color_row(ui: &mut Ui, label: &str, c: &mut crate::project::model::Color) {
    row(ui, label, |ui| {
        let size = vec2(theme::PROPERTY_W.min(ui.available_width()), theme::CONTROL_H);
        ui.allocate_ui_with_layout(size, egui::Layout::left_to_right(egui::Align::Center), |ui| {
            let rect = ui.max_rect();
            let p = pal(ui);
            ui.painter().rect_filled(rect, 6, p.control);
            ui.spacing_mut().item_spacing.x = 0.0;
            color_edit(ui, c);
            let opacity_width = 52.0;
            let x = rect.right() - opacity_width;
            let focused = color_hex(ui, c, (x - ui.cursor().left()).max(0.0));
            ui.painter().vline(x, rect.top() + 6.0..=rect.bottom() - 6.0, Stroke::new(1.0, p.control_border));
            let opacity = color_opacity(ui, &mut c.0[3], rect.with_min_x(x));
            let focused = focused || opacity.has_focus() || opacity.dragged();
            field_border(ui, rect, focused);
        });
    });
}

pub(in crate::app) fn color_hex(ui: &mut Ui, c: &mut crate::project::model::Color, width: f32) -> bool {
    let id = ui.auto_id_with("color-hex");
    let [r, g, b, alpha] = c.0;
    let mut hex = ui.data_mut(|d| d.get_temp::<String>(id)).unwrap_or_else(|| format!("#{r:02x}{g:02x}{b:02x}"));
    let edit = singleline_text_edit(&mut hex)
        .font(theme::TypeRole::Value.font())
        .text_color(pal(ui).text)
        .frame(egui::Frame::NONE)
        .margin(egui::Margin { right: 8, ..Default::default() });
    let response = ui.add_sized([width, theme::CONTROL_H], edit);
    let parsed = crate::project::model::Color::parse(&hex);
    if response.changed() {
        ui.data_mut(|d| d.insert_temp(id, hex.clone()));
        if let Some(mut parsed) = parsed {
            if hex.trim_start_matches('#').len() == 6 {
                parsed.0[3] = alpha;
            }
            *c = parsed;
        }
    }
    if response.lost_focus() {
        ui.data_mut(|d| d.remove::<String>(id));
    }
    response.on_hover_text(if parsed.is_some() {
        "Hex color · #RRGGBB or #RRGGBBAA"
    } else {
        "Enter 6 or 8 hexadecimal digits"
    }).has_focus()
}

pub(in crate::app) fn picker(ui: &mut Ui, rgba: &mut [u8; 4], alpha: egui::color_picker::Alpha) {
    use egui::ecolor::{hsv_from_rgb, rgb_from_hsv};
    let rgb = |h, s, v| rgb_from_hsv((h, s, v)).map(|n| (255. * n).round() as u8);
    let hue_color = |h| {
        let [r, g, b] = rgb(h, 1., 1.);
        Color32::from_rgb(r, g, b)
    };
    let id = ui.id().with("picker-hue");
    // Keep the chosen hue while saturation or brightness is zero.
    let [r, g, b, _] = *rgba;
    let (mut h, mut s, mut v) = ui.data(|d| d.get_temp::<(f32, f32, f32)>(id))
        .filter(|&(h, s, v)| rgb(h, s, v) == [r, g, b])
        .unwrap_or_else(|| hsv_from_rgb([r, g, b].map(|n| n as f32 / 255.)));
    ui.spacing_mut().item_spacing = vec2(6., 8.);
    let width = ui.available_width();
    let (pad, sv) = ui.allocate_exact_size(vec2(width, 172.), Sense::click_and_drag());
    let (strip, hue) = ui.allocate_exact_size(vec2(width, 16.), Sense::click_and_drag());
    if let Some(pos) = sv.interact_pointer_pos() {
        s = ((pos.x - pad.left()) / pad.width()).clamp(0., 1.);
        v = ((pad.bottom() - pos.y) / pad.height()).clamp(0., 1.);
    }
    if let Some(pos) = hue.interact_pointer_pos() {
        h = ((pos.x - strip.left()) / width).clamp(0., 1.);
    }
    sv.on_hover_cursor(egui::CursorIcon::Crosshair);
    hue.on_hover_cursor(egui::CursorIcon::ResizeHorizontal);
    ui.data_mut(|d| d.insert_temp(id, (h, s, v)));
    rgba[..3].copy_from_slice(&rgb(h, s, v));
    let painter = ui.painter();
    gradient_polygon(painter, [pad.left_top(), pad.right_top(), pad.right_bottom(), pad.left_bottom()], Color32::WHITE, hue_color(h));
    gradient_polygon(painter, [pad.left_top(), pad.left_bottom(), pad.right_bottom(), pad.right_top()], Color32::TRANSPARENT, Color32::BLACK);
    for i in 0..6 {
        let a = i as f32 / 6.;
        let b = (i + 1) as f32 / 6.;
        let at = |x, y| strip.lerp_inside(vec2(x, y));
        gradient_polygon(painter, [at(a, 0.), at(b, 0.), at(b, 1.), at(a, 1.)], hue_color(a), hue_color(b));
    }
    for center in [pad.lerp_inside(vec2(s, 1. - v)), strip.lerp_inside(vec2(h, 0.5))] {
        painter.circle_stroke(center, 5., Stroke::new(3., Color32::BLACK));
        painter.circle_stroke(center, 5., Stroke::new(2., Color32::WHITE));
    }
    let channels = if alpha == egui::color_picker::Alpha::Opaque { 3 } else { 4 };
    let (row, _) = ui.allocate_exact_size(vec2(width, theme::CONTROL_H), Sense::hover());
    let pitch = (width + 6.) / channels as f32;
    for (i, name) in ["R", "G", "B", "A"].into_iter().take(channels).enumerate() {
        let rect = egui::Rect::from_min_size(row.min + vec2(i as f32 * pitch, 0.), vec2(pitch - 6., row.height()));
        let mut n = rgba[i] as f64;
        if panel::number(ui, rect, name, &mut n, 0. ..=255., 1., "") {
            rgba[i] = n as u8;
        }
    }
}

/// Compare the solid color with its actual opacity on a checkerboard.
pub(in crate::app) fn swatch(ui: &Ui, rect: egui::Rect, [r, g, b, a]: [u8; 4]) {
    let paint = ui.painter();
    let solid = Color32::from_rgb(r, g, b);
    if a == 255 {
        paint.rect_filled(rect, 4, solid);
        return;
    }
    let left = rect.with_max_x(rect.center().x);
    let right = rect.with_min_x(left.right());
    paint.rect_filled(left, CornerRadius { nw: 4, sw: 4, ..Default::default() }, solid);
    let tile = rect.size() / 4.;
    for y in 0..4 {
        for x in 0..2 {
            let cell = egui::Rect::from_min_size(right.min + tile * vec2(x as f32, y as f32), tile);
            let radius = CornerRadius {
                ne: if x == 1 && y == 0 { 4 } else { 0 },
                se: if x == 1 && y == 3 { 4 } else { 0 },
                ..Default::default()
            };
            let gray = if (x + y) % 2 == 0 { 245 } else { 173 };
            paint.rect_filled(cell, radius, lerp_color(Color32::from_gray(gray), solid, a as f32 / 255.));
        }
    }
}

fn color_edit(ui: &mut Ui, c: &mut crate::project::model::Color) {
    let [r, g, b, a] = c.0;
    let mut rgba = [r, g, b, 255];
    let popup_id = ui.auto_id_with("color-picker");
    if snapshot_claim(ui, "color") {
        egui::Popup::open_id(ui.ctx(), popup_id);
    }
    let open = egui::Popup::is_id_open(ui.ctx(), popup_id);
    let side = vec2(32., theme::CONTROL_H);
    let mut response = symbol_button(ui, "Edit color", true, side, false, |ui, center, _color| {
        let rect = egui::Rect::from_center_size(center, vec2(16.0, 16.0));
        swatch(ui, rect, [r, g, b, a]);
        let p = pal(ui);
        let stroke = if open { Stroke::new(2.0, p.accent_line) } else { Stroke::new(1.0, p.control_border) };
        ui.painter().rect_stroke(rect, 4, stroke, egui::StrokeKind::Inside);
    }).on_hover_text("Click to edit color");
    const PICKER: f32 = 275.0;
    const PICKER_OUTER: f32 = PICKER + 2.0 * MENU_INSET as f32 + 2.0;
    let mut picked = false;
    menu_popup_sized(ui, &response, PICKER_OUTER)
        .id(popup_id)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| {
            menu_contents(ui, PICKER_OUTER);
            picker(ui, &mut rgba, egui::color_picker::Alpha::Opaque);
            picked = rgba != [r, g, b, 255];
        });
    if picked {
        response.mark_changed();
        let [r, g, b, _] = rgba;
        c.0 = [r, g, b, a];
    }
}
