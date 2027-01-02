use super::*;

const FIELD_PAD: f32 = theme::ROW_GAP;

pub(in crate::app) fn format_number(value: f64) -> String {
    let mut n = format!("{value:.2}");
    n.truncate(n.trim_end_matches('0').trim_end_matches('.').len());
    n
}

pub(super) fn range_text(range: &std::ops::RangeInclusive<f64>, unit: &str) -> String {
    let endpoint = |value: &f64| format!("{}{unit}", format_number(*value));
    if range.start() == range.end() { return format!("Fixed at {}", endpoint(range.start())); }
    format!("{} – {}", endpoint(range.start()), endpoint(range.end()))
}

pub(in crate::app) fn integer_input(
    ui: &mut Ui, value: &mut u32, range: std::ops::RangeInclusive<u32>, unit: &str, width: Option<f32>,
) -> Response {
    let bounds = f64::from(*range.start())..=f64::from(*range.end());
    let input = egui::DragValue::new(value).range(range).speed(1.).suffix(unit)
        .custom_parser(|text| parse_field_number(text, unit).map(f64::round));
    let response = match width {
        Some(w) => ui.add_sized([w, theme::CONTROL_H], input),
        None => ui.add(input),
    };
    scrub_hint(ui, &response, &bounds, unit);
    response
}

/// Show bounds without taking space away from the editable value.
pub(in crate::app) fn range_hint(ui: &Ui, response: &Response, range: &std::ops::RangeInclusive<f64>, unit: &str) {
    input_hint(ui, response, || range_text(range, unit));
}

pub(in crate::app) fn input_hint(ui: &Ui, response: &Response, text: impl FnOnce() -> String) {
    if !response.enabled() || !ui.is_rect_visible(response.rect) { return; }
    if response.dragged() || response.is_pointer_button_down_on() || response.has_focus() {
        tooltip(ui, response, &text(), egui::RectAlign::TOP, theme::ROW_GAP);
    } else if response.hovered() {
        response.clone().on_hover_text(text());
    }
}

pub(in crate::app) fn scrub_hint(ui: &Ui, response: &Response, range: &std::ops::RangeInclusive<f64>, unit: &str) {
    if response.hovered() && !response.has_focus() && !response.is_pointer_button_down_on() {
        let bounds = range_text(range, unit);
        response.clone().on_hover_text(format!("{bounds}\nDrag to adjust or click to type. Hold Shift for precision."));
    } else {
        range_hint(ui, response, range, unit);
    }
}

pub(in crate::app) fn field_scale(
    ui: &Ui,
    id: egui::Id,
    response: &Response,
    rect: egui::Rect,
    value: f64,
    range: &std::ops::RangeInclusive<f64>,
    corner_radius: f32,
) {
    let span = range.end() - range.start();
    if !value.is_finite() || !span.is_finite() || span <= 0. {
        return;
    }
    let fraction = (value - range.start()) / span;
    let edge = egui::lerp(rect.x_range(), fraction.clamp(0., 1.) as f32);
    let (fill, mark) = if ui.visuals().dark_mode {
        (Color32::from_white_alpha(18), Color32::from_white_alpha(55))
    } else {
        (Color32::from_black_alpha(15), Color32::from_black_alpha(46))
    };
    if edge > rect.left() {
        ui.painter_at(rect.with_max_x(edge)).rect_filled(rect, corner_radius, fill);
    }
    // Unit marks unfold on hover and leave the idle field clean.
    let grow = motion::unfold(ui, id.with("scale-marks"), response.hovered() || response.dragged());
    if grow <= 0. {
        return;
    }
    let y = rect.center().y;
    for i in 1..10 {
        let x = egui::lerp(rect.x_range(), i as f32 / 10.);
        let height = if i == 5 { 12. } else { 8.5 } * grow;
        // A mark fades in over its first 3 points and out over its last, so it
        // never appears or lingers as a bare dot.
        let mark = mark.gamma_multiply((height / 3.).min(1.));
        ui.painter().vline(x, (y - height / 2.)..=(y + height / 2.), Stroke::new(1., mark));
    }
}

pub(super) fn field_border(ui: &Ui, rect: egui::Rect, active: bool) {
    let p = pal(ui);
    let stroke = if active { Stroke::new(1.5, p.accent_line) } else { Stroke::new(1., p.control_border) };
    ui.painter().rect_stroke(rect, 6, stroke, egui::StrokeKind::Inside);
}

fn field_value(ui: &Ui, rect: egui::Rect, text: String) -> egui::Rect {
    ui.painter().text(rect.right_center() - vec2(FIELD_PAD, 0.), egui::Align2::RIGHT_CENTER,
        text, theme::TypeRole::Value.font(), theme::numeric(ui))
}

fn rolling_field(ui: &Ui, id: egui::Id, rect: egui::Rect, value: f64, unit: &str, text: String) -> egui::Rect {
    let font = theme::TypeRole::Value.font();
    let bounds = rect.shrink2(vec2(FIELD_PAD, 0.));
    let align = egui::Align2::RIGHT_CENTER;
    motion::rolling_number(ui, id, bounds, align, value, unit, &font)
        .unwrap_or_else(|| field_value(ui, rect, text))
}

#[derive(Clone)]
struct FieldDraft {
    original: f64,
    initial_text: String,
    text: String,
}

struct FieldOutcome {
    response: Response,
    editing: bool,
    changed: bool,
}

pub(in crate::app) fn parse_field_number(text: &str, unit: &str) -> Option<f64> {
    let raw = text.trim().strip_suffix(unit.trim()).unwrap_or(text).trim();
    raw.replace('−', "-").parse::<f64>().ok().filter(|n| n.is_finite())
}

fn clamp_field_number(value: f64, range: &std::ops::RangeInclusive<f64>) -> f64 {
    value.clamp(*range.start(), *range.end())
}

fn field_decimals(ui: &Ui, id: egui::Id, speed: f64, max_decimals: usize) -> usize {
    let aim_radius = ui.input(|input| input.aim_radius()) as f64;
    let automatic = (aim_radius / speed.abs()).log10().ceil().clamp(0.0, 15.0) as usize;
    let slow = ui.input(|input| input.modifiers.shift_only()) && ui.ctx().is_being_dragged(id);
    automatic.saturating_add(slow as usize).min(max_decimals)
}

fn field_number_text(ui: &Ui, id: egui::Id, value: f64, speed: f64, max_decimals: usize) -> String {
    let decimals = field_decimals(ui, id, speed, max_decimals);
    ui.style().number_formatter.format(value, decimals..=max_decimals)
}

fn select_field_text(ui: &Ui, id: egui::Id, text: &str) {
    let mut state = egui::TextEdit::load_state(ui.ctx(), id).unwrap_or_default();
    state.cursor.set_char_range(Some(egui::text::CCursorRange::two(
        egui::text::CCursor::default(),
        egui::text::CCursor::new(text.chars().count()),
    )));
    state.store(ui.ctx(), id);
}

fn commit_field_draft<Num: egui::emath::Numeric>(
    value: &mut Num,
    draft: &FieldDraft,
    range: &std::ops::RangeInclusive<f64>,
    unit: &str,
) -> bool {
    if draft.text == draft.initial_text || value.to_f64() != draft.original {
        return false;
    }
    let Some(parsed) = parse_field_number(&draft.text, unit) else { return false };
    let converted = Num::from_f64(clamp_field_number(parsed, range));
    if converted.to_f64() == draft.original {
        return false;
    }
    *value = converted;
    true
}

fn field_drag<Num: egui::emath::Numeric>(
    ui: &mut Ui,
    rect: egui::Rect,
    label: &str,
    unit: &str,
    value: &mut Num,
    range: std::ops::RangeInclusive<f64>,
    speed: f64,
    max_decimals: usize,
    clamp_existing_to_range: bool,
) -> FieldOutcome {
    let mut child = ui.new_child(egui::UiBuilder::new()
        .id_salt(("property", label))
        .max_rect(rect)
        .layout(egui::Layout::right_to_left(egui::Align::Center).with_main_align(egui::Align::Max)));
    let id = child.next_auto_id();
    let draft_id = id.with("owned-numeric-draft");
    let escape = child.input(|input| input.key_pressed(egui::Key::Escape));
    let focused = child.memory(|memory| memory.has_focus(id));
    let mut session = child.data_mut(|data| data.get_temp::<FieldDraft>(draft_id));

    // DragValue's own edit state can replay on the frame after Escape because
    // egui keeps a two-frame lost-focus window. Own the text state instead so
    // cancellation removes the only copy of the draft immediately.
    if escape {
        session = None;
        child.memory_mut(|memory| memory.surrender_focus(id));
    } else if focused && session.is_none() {
        let original = value.to_f64();
        let text = field_number_text(&child, id, original, speed, max_decimals);
        select_field_text(&child, id, &text);
        session = Some(FieldDraft { original, initial_text: text.clone(), text });
    }
    let had_session = session.is_some();
    let editing = focused && !escape && session.is_some();
    let mut input = rect;
    if editing {
        motion::reset_number(ui, id, unit);
        // Keep the unit fixed even when the editor expands to fit a long draft.
        input.max.x = field_value(ui, rect, unit.to_owned()).left();
        input.min.x += FIELD_PAD;
        child.add_space(rect.right() - input.right());
        child.visuals_mut().selection.stroke = Stroke::NONE;
        child.visuals_mut().text_edit_bg_color = Some(Color32::TRANSPARENT);
        child.visuals_mut().override_text_color = Some(pal(ui).text);
    } else {
        child.set_opacity(0.);
    }
    child.shrink_clip_rect(input);
    child.style_mut().drag_value_text_style = egui::TextStyle::Name("value".into());
    child.spacing_mut().interact_size = input.size();
    child.spacing_mut().button_padding = egui::Vec2::ZERO;

    let mut changed = false;
    let response = if editing {
        let mut draft = session.take().expect("editing field has a draft");
        let arrow = child.input_mut(|input| {
            input.count_and_consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp) as f64
                - input.count_and_consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown) as f64
        });
        if arrow != 0.0 {
            let current = value.to_f64();
            let decimals = field_decimals(&child, id, speed, max_decimals);
            let next = egui::emath::round_to_decimals(current + speed * arrow, decimals);
            let converted = Num::from_f64(clamp_field_number(next, &range));
            if converted.to_f64() != current {
                *value = converted;
                changed = true;
            }
            let original = value.to_f64();
            let text = field_number_text(&child, id, original, speed, max_decimals);
            draft.original = original;
            draft.initial_text = text.clone();
            draft.text = text;
        }

        // Match DragValue's editor bounds and typography while keeping its
        // private, replayable edit state out of the commit path.
        let text_style = child.style().drag_value_text_style.clone();
        let padding = child.spacing().button_padding;
        let interact_size = child.spacing().interact_size;
        let horizontal_align = child.layout().horizontal_align();
        let vertical_align = child.layout().vertical_align();
        let mut response = child.add(
            egui::TextEdit::singleline(&mut draft.text)
                .clip_text(false)
                .horizontal_align(horizontal_align)
                .vertical_align(vertical_align)
                .margin(padding)
                .min_size(interact_size)
                .id(id)
                .desired_width(interact_size.x - 2.0 * padding.x)
                .font(text_style),
        );
        let numeric_value = value.to_f64();
        response.widget_info(|| egui::WidgetInfo::drag_value(ui.is_enabled(), numeric_value));
        if changed {
            response.mark_changed();
        }
        if response.lost_focus() {
            if commit_field_draft(value, &draft, &range, unit) {
                changed = true;
                response.mark_changed();
            }
        } else {
            session = Some(draft);
        }
        response
    } else {
        let drag = egui::DragValue::new(value)
            .range(range.clone())
            .clamp_existing_to_range(clamp_existing_to_range)
            .speed(speed)
            .max_decimals(max_decimals)
            .custom_parser(|text| parse_field_number(text, unit))
            .update_while_editing(false);
        let mut response = child.add(drag);
        changed = response.changed() && !escape;
        if had_session && !focused && !escape {
            let draft = session.take().expect("finishing field has a draft");
            let lost_focus = response.lost_focus() || child.memory(|memory| memory.had_focus_last_frame(id));
            if lost_focus && commit_field_draft(value, &draft, &range, unit) {
                changed = true;
                response.mark_changed();
            }
        }
        if response.clicked() && !escape {
            let original = value.to_f64();
            let text = field_number_text(&child, id, original, speed, max_decimals);
            select_field_text(&child, id, &text);
            session = Some(FieldDraft { original, initial_text: text.clone(), text });
        }
        response
    };

    child.data_mut(|data| {
        if let Some(session) = session {
            data.insert_temp(draft_id, session);
        } else {
            data.remove::<FieldDraft>(draft_id);
        }
    });
    response.widget_info(|| egui::WidgetInfo::drag_value(ui.is_enabled(), value.to_f64()));
    FieldOutcome { response, editing, changed }
}

/// A compact property field. The entire surface accepts dragging and keyboard entry.
pub fn scrub(ui: &mut Ui, label: &str, value: &mut f64, range: std::ops::RangeInclusive<f64>, unit: &str) -> bool {
    let p = pal(ui);
    let size = vec2(ui.available_width(), theme::CONTROL_H);
    let span = range.end() - range.start();
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let background = ui.painter().add(egui::Shape::Noop);
    let outcome = field_drag(
        ui,
        rect,
        label,
        unit,
        value,
        range.clone(),
        (span / 180.).clamp(0.1, 1.),
        2,
        false,
    );
    let FieldOutcome { response, editing, changed } = outcome;
    if changed {
        *value = (*value).clamp(*range.start(), *range.end());
    }
    let painter = ui.painter();
    let active = response.dragged() || response.has_focus();
    let hovered = response.hovered();
    let fill = if hovered && !editing { p.hover } else { p.control };
    painter.set(background, egui::Shape::rect_filled(rect, 6, fill));
    if !editing {
        field_scale(ui, response.id, &response, rect, *value, &range, 6.);
        let number = format_number(*value);
        let bounds = rolling_field(ui, response.id, rect, *value, unit, format!("{number}{unit}"));
        let start = rect.left_center() + vec2(FIELD_PAD, 0.);
        let mut job = egui::text::LayoutJob::simple_singleline(label.to_owned(),
            theme::TypeRole::Body.font(), p.secondary);
        job.wrap = egui::text::TextWrapping::truncate_at_width((bounds.left() - start.x - theme::DETAIL_GAP).max(0.));
        let name = painter.layout_job(job);
        painter.galley(start - vec2(0., name.size().y / 2.), name, p.secondary);
    }
    field_border(ui, rect, active);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::DragValue, ui.is_enabled(), label));
    scrub_hint(ui, &response, &range, unit);
    changed
}

/// Preserve the original precision until the user changes the percentage.
pub(in crate::app) fn edit_percent(value: &mut f64, edit: impl FnOnce(&mut f64) -> bool) -> bool {
    let mut percent = *value * 100.;
    if !edit(&mut percent) { return false; }
    *value = percent / 100.;
    true
}

pub(in crate::app) fn scrub_percent(ui: &mut Ui, label: &str, value: &mut f64, min: f64, max: f64) -> bool {
    edit_percent(value, |pct| scrub(ui, label, pct, min * 100.0..=max * 100.0, "%"))
}

pub(in crate::app) fn control_pair<R>(ui: &mut Ui, fields: impl FnOnce(&mut [Ui]) -> R) -> R {
    ui.scope(|ui| {
        panel_spacing(ui);
        ui.spacing_mut().item_spacing.x = theme::ROW_GAP;
        ui.columns(2, fields)
    }).inner
}

pub(super) fn color_opacity(ui: &mut Ui, alpha: &mut u8, rect: egui::Rect) -> Response {
    let mut percent = (f32::from(*alpha) * 100.0 / 255.0).round() as u8;
    let outcome = field_drag(
        ui,
        rect,
        "",
        "%",
        &mut percent,
        0.0..=100.0,
        1.0,
        0,
        true,
    );
    if !outcome.editing {
        rolling_field(ui, outcome.response.id, rect, percent.into(), "%", format!("{percent}%"));
    }
    if outcome.changed {
        *alpha = (f32::from(percent) * 255.0 / 100.0).round() as u8;
    }
    scrub_hint(ui, &outcome.response, &(0. ..=100.), "%");
    outcome.response
}
