use super::*;

pub(in crate::app) const SWITCH_WIDTH: f32 = 44.;

pub(in crate::app) fn switch_rects(center: egui::Pos2, t: f32) -> (egui::Rect, egui::Rect) {
    let track = egui::Rect::from_center_size(center, vec2(SWITCH_WIDTH, 20.));
    let inner = track.shrink(2.);
    let x = egui::lerp(inner.left()..=inner.right() - 26., t);
    let thumb = egui::Rect::from_min_size(egui::pos2(x, inner.top()), vec2(26., inner.height()));
    (track, thumb)
}

/// Give the switch a full-height target.
pub fn switch(ui: &mut Ui, label: &str, on: &mut bool) -> Response {
    let (target, mut resp) = ui.allocate_exact_size(vec2(SWITCH_WIDTH + 2., theme::CONTROL_H), Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    resp.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Checkbox, ui.is_enabled(), *on, label));
    let t = motion::toggle(ui, resp.id, *on);
    let (rect, thumb) = switch_rects(target.center(), t);
    let p = pal(ui);
    let off = if ui.visuals().dark_mode { Color32::from_rgb(0x4a, 0x4a, 0x4d) } else { Color32::from_rgb(0xd9, 0xd9, 0xdc) };
    let bg = lerp_color(off, theme::accent(), t);
    ui.painter().rect_filled(rect, 10, bg);
    let edge = if *on && !ui.visuals().dark_mode { p.accent_line } else { p.control_border };
    ui.painter().rect_stroke(rect, 10, Stroke::new(1.0, edge), egui::StrokeKind::Inside);
    if resp.has_focus() {
        ui.painter().rect_stroke(rect.expand(2.0), 12, Stroke::new(1.5, p.text), egui::StrokeKind::Outside);
    }
    ui.painter().rect(thumb, 8, lerp_color(Color32::WHITE, theme::ON_YELLOW, t),
        Stroke::new(0.5, p.control_border), egui::StrokeKind::Inside);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Label + switch on one row.
pub fn toggle_row(ui: &mut Ui, label: &str, on: &mut bool) -> bool {
    let mut changed = false;
    control_row(ui, label, theme::CONTROL_H, |ui| changed = switch(ui, label, on).changed());
    changed
}

/// Segmented control. Returns true when the selection changed.
pub fn segmented<T: PartialEq + Copy>(ui: &mut Ui, value: &mut T, options: &[(T, &str)]) -> bool {
    segments(ui, value, options, false)
}

pub fn choice<T: PartialEq + Copy>(ui: &mut Ui, value: &mut T, options: &[(T, &str)]) -> bool {
    segments(ui, value, options, true)
}

fn segments<T: PartialEq + Copy>(ui: &mut Ui, value: &mut T, options: &[(T, &str)], fill: bool) -> bool {
    let mut changed = false;
    let p = pal(ui);
    egui::Frame::new()
        .fill(if ui.visuals().dark_mode { Color32::from_rgb(0x1f, 0x1f, 0x21) } else { Color32::from_rgb(0xe3, 0xe3, 0xe6) })
        .corner_radius(CornerRadius::same(7))
        .inner_margin(egui::Margin::same(2))
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            ui.spacing_mut().interact_size.y = theme::CONTROL_H - 4.0;
            // Inside right-aligned rows items flow right to left; add them in
            // reverse so they still read left to right.
            let rtl = ui.layout().main_dir() == egui::Direction::RightToLeft;
            ui.horizontal(|ui| {
                let count = options.len().max(1) as f32;
                let width = if fill { (ui.available_width() - 2.0 * (count - 1.0)) / count } else { 0.0 };
                let compact = fill && (count >= 4.0 || width < 60.0);
                let segment_role = if fill && !compact {
                    theme::TypeRole::Button
                } else {
                    theme::TypeRole::CompactButton
                };
                let segment_font = segment_role.font();
                // Share the spare room evenly around labels of different lengths.
                // Auto-sized segments still need their text and padding measured
                // explicitly now that their frames are painted without egui::Button.
                let mut widths = options
                    .iter()
                    .map(|(_, label)| {
                        if fill {
                            width
                        } else {
                            ui.painter()
                                .layout_no_wrap((*label).to_owned(), segment_font.clone(), p.text)
                                .size()
                                .x
                                + 12.0
                        }
                    })
                    .collect::<Vec<_>>();
                if compact {
                    for (w, (_, label)) in widths.iter_mut().zip(options) {
                        *w = ui.painter().layout_no_wrap((*label).to_owned(), segment_font.clone(), p.text).size().x;
                    }
                    let padding = width - widths.iter().sum::<f32>() / count;
                    for w in &mut widths {
                        *w += padding;
                    }
                }
                ui.spacing_mut().button_padding.x = if compact { 4.0 } else { 6.0 };
                for i in 0..options.len() {
                    let index = if rtl { options.len() - 1 - i } else { i };
                    let (v, label) = &options[index];
                    let width = widths[index];
                    let sel = *value == *v;
                    let (rect, response) = ui.allocate_exact_size(vec2(width, theme::CONTROL_H - 4.0), Sense::click());
                    let response = hand(response, ui.is_enabled());
                    response.widget_info(|| {
                        egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, ui.is_enabled(), sel, *label)
                    });
                    let amount = motion::toggle(ui, response.id.with("selected"), sel);
                    let selected_fill = if ui.visuals().dark_mode { Color32::from_rgb(0x5c, 0x5c, 0x60) } else { Color32::WHITE };
                    let base = if response.is_pointer_button_down_on() {
                        p.pressed
                    } else if response.hovered() {
                        p.hover
                    } else {
                        Color32::TRANSPARENT
                    };
                    let fill_color = lerp_color(base, selected_fill, amount);
                    if fill_color != Color32::TRANSPARENT {
                        ui.painter().rect_filled(rect, CornerRadius::same(5), fill_color);
                    }
                    // Stroke is painted inside in every state, so selection and
                    // hover cannot change the segment's layout size.
                    ui.painter().rect_stroke(
                        rect,
                        CornerRadius::same(5),
                        Stroke::new(0.5, p.control_border.gamma_multiply(amount)),
                        egui::StrokeKind::Inside,
                    );
                    if response.has_focus() {
                        ui.painter().rect_stroke(rect, 5, Stroke::new(1.5, p.text), egui::StrokeKind::Inside);
                    }
                    ui.painter().text(
                        rect.center(),
                        egui::Align2::CENTER_CENTER,
                        *label,
                        segment_font.clone(),
                        lerp_color(p.text, p.accent_text, amount),
                    );
                    if response.clicked() && !sel {
                        *value = *v;
                        changed = true;
                    }
                }
            });
        });
    changed
}
