use super::*;

/// The bar spans the hit area. Only the thumb center travels a shorter distance.
pub(in crate::app) fn slider_geometry(track: egui::Rect) -> (egui::Rect, egui::Rangef) {
    let rail = egui::Rect::from_center_size(track.center(), vec2(track.width(), theme::SLIDER_RAIL_H));
    let travel = rail.x_range().shrink(theme::SLIDER_KNOB_W.min(rail.width()) / 2.);
    (rail, travel)
}

fn slider_background_id() -> egui::Id {
    egui::Id::new("compact-slider-background")
}

/// Set the exact panel color used when repainting a compact slider track.
pub fn set_slider_background(ui: &Ui, color: Color32) {
    ui.data_mut(|data| data.insert_temp(slider_background_id(), color));
}

fn slider_background(ui: &Ui) -> Color32 {
    ui.data(|data| data.get_temp::<Color32>(slider_background_id()))
        .unwrap_or_else(|| pal(ui).inspector)
}

/// Repaint only the track with AppKit mini-slider proportions. egui retains
/// value editing, keyboard handling and the full 30 pt interaction rectangle.
pub fn repaint_compact_slider(
    ui: &Ui,
    response: &egui::Response,
    value: f64,
    range: std::ops::RangeInclusive<f64>,
    logarithmic: bool,
    track_width: f32,
    dotted: bool,
) {
    let track_width = track_width.min(response.rect.width());
    let track = egui::Rect::from_min_size(
        response.rect.min,
        vec2(track_width, response.rect.height()),
    );
    let painter = ui.painter();
    painter.rect_filled(track, 0.0, slider_background(ui));
    let center_y = track.center().y;
    let (rail, travel) = slider_geometry(track);

    let (min, max) = (*range.start(), *range.end());
    let fraction = if min == max {
        0.5
    } else if value <= min {
        0.0
    } else if value >= max {
        1.0
    } else if logarithmic && min > 0.0 {
        (value.log10() - min.log10()) / (max.log10() - min.log10())
    } else {
        (value - min) / (max - min)
    };
    let fraction = fraction.clamp(0.0, 1.0) as f32;
    let fraction = if response.dragged() || response.is_pointer_button_down_on() || response.drag_stopped() {
        motion::set_value(ui, response.id.with("fraction"), fraction);
        fraction
    } else {
        motion::value(ui, response.id.with("fraction"), fraction)
    };
    let hover = motion::toggle(ui, response.id.with("hover"), response.hovered());
    let rail_color = lerp_color(
        ui.visuals().widgets.inactive.bg_fill,
        ui.visuals().widgets.hovered.bg_fill,
        hover * 0.65,
    );
    painter.rect_filled(rail, theme::SLIDER_RAIL_H / 2.0, rail_color);
    let x = egui::lerp(travel, fraction);
    if fraction > 0.0 && min != max {
        let active = rail.with_max_x(x);
        painter.rect_filled(active, theme::SLIDER_RAIL_H / 2.0, ui.visuals().selection.bg_fill);
    }

    if dotted && min != max {
        let count = ((max - min).round() as usize + 1).clamp(2, 13);
        for index in 0..count {
            let dot_fraction = index as f32 / (count - 1) as f32;
            let dot_x = egui::lerp(travel, dot_fraction);
            let color = if dot_fraction <= fraction { slider_background(ui) } else { pal(ui).tertiary };
            painter.circle_filled(egui::pos2(dot_x, center_y), 1.5, color);
        }
    }

    let knob = egui::Rect::from_center_size(egui::pos2(x, center_y), vec2(theme::SLIDER_KNOB_W, theme::SLIDER_KNOB_H));
    if ui.is_enabled() {
        painter.add(
            egui::epaint::Shadow {
                offset: [0, 1],
                blur: 3,
                spread: 0,
                color: Color32::from_black_alpha(45),
            }
            .as_shape(knob, CornerRadius::same(6)),
        );
    }
    let color = if !ui.is_enabled() {
        pal(ui).tertiary
    } else if ui.visuals().dark_mode {
        Color32::from_rgb(0xf2, 0xf2, 0xf4)
    } else {
        Color32::WHITE
    };
    painter.rect_filled(knob, CornerRadius::same(6), color);
    if response.has_focus() {
        painter.rect_stroke(track.expand(2.0), CornerRadius::same(4), Stroke::new(1.0, pal(ui).accent_line), egui::StrokeKind::Outside);
    }
}

/// A labelled slider; returns true when changed.
pub fn slider(ui: &mut Ui, label: &str, v: &mut f64, range: std::ops::RangeInclusive<f64>, suffix: &str) -> bool {
    slider_impl(ui, label, v, range, suffix, 0., true)
}

pub fn stepped_slider(ui: &mut Ui, label: &str, v: &mut f64, range: std::ops::RangeInclusive<f64>, suffix: &str, step: f64) -> bool {
    slider_impl(ui, label, v, range, suffix, step, true)
}

/// A labelled slider without a numeric value field.
pub fn compact_slider(ui: &mut Ui, label: &str, v: &mut f64, range: std::ops::RangeInclusive<f64>, step: f64) -> bool {
    slider_impl(ui, label, v, range, "", step, false)
}

fn slider_impl(ui: &mut Ui, label: &str, v: &mut f64, range: std::ops::RangeInclusive<f64>, suffix: &str, step: f64, show_value: bool) -> bool {
    let mut changed = false;
    let label_width = ui.painter().layout_no_wrap(label.to_owned(), theme::TypeRole::Body.font(), pal(ui).text).size().x;
    let available = ui.available_width() - label_width - theme::ROW_GAP;
    let width = available.clamp(126.0, theme::PROPERTY_W);
    control_row(ui, label, theme::PROPERTY_H, |ui| {
        let spacing = ui.spacing_mut();
        spacing.interact_size = vec2(if show_value { theme::VALUE_W } else { 0.0 }, theme::PROPERTY_H);
        spacing.item_spacing.x = theme::ROW_GAP;
        spacing.slider_width = if show_value { width - theme::VALUE_W - theme::ROW_GAP } else { width };
        spacing.slider_rail_height = theme::SLIDER_RAIL_H;
        spacing.button_padding.x = theme::DETAIL_GAP;
        let track_width = spacing.slider_width;
        // Opening a panel must preserve values between slider increments.
        let line = pal(ui).accent_line;
        let selection = &mut ui.visuals_mut().selection;
        selection.bg_fill = line;
        if line != theme::YELLOW {
            selection.stroke.color = Color32::WHITE;
        }
        let value_range = range.clone();
        let slider = egui::Slider::new(v, range)
            .clamping(egui::SliderClamping::Edits)
            .handle_shape(egui::style::HandleShape::Rect { aspect_ratio: theme::SLIDER_KNOB_ASPECT });
        let slider = if show_value { slider } else { slider.show_value(false) };
        // Anchor the pair on the right, with the track before the editable value.
        let r = ui.allocate_ui_with_layout(vec2(width, theme::PROPERTY_H), egui::Layout::left_to_right(egui::Align::Center), |ui| {
            ui.add(
                (if step > 0. { slider.step_by(step) } else { slider })
                    .suffix(suffix)
                    .custom_parser(|text| parse_field_number(text, suffix))
                    .max_decimals(2)
                    .custom_formatter(|n, _| format_number(n))
                    .trailing_fill(true),
            )
        }).inner;
        range_hint(ui, &r, &value_range, suffix);
        repaint_compact_slider(ui, &r, *v, value_range, false, track_width, !show_value);
        changed = r.changed();
    });
    changed
}

/// Show a normalized value as a percentage without rounding untouched values.
pub fn percent(ui: &mut Ui, label: &str, value: &mut f64, limits: std::ops::RangeInclusive<f64>) -> bool {
    let range = *limits.start() * 100.0..=*limits.end() * 100.0;
    edit_percent(value, |pct| stepped_slider(ui, label, pct, range, "%", 1.))
}
