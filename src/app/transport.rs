//! Preview clock and timeline playback/editing toolbar.
use egui::{Color32, FontId, Id, Pos2, Sense, Stroke, Ui, vec2, pos2};

use super::editor::Editor;
use super::icons::{self, Icon};
use super::theme::{self, pal};
use super::timeline::{CAMERA_ICON, MASK_ICON};
use super::widgets::{self, fmt_time};

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Command {
    PlayPause,
    FromBeginning,
    Loop,
    Split,
    Zoom,
    Mask,
    Camera,
}

// Use the same commands, names and shortcuts in the row and its compact menu.
const ADD: &[(Command, Icon, &str, &str)] = &[
    (Command::Zoom, Icon::ZoomIn, "Add zoom", "Add a zoom effect at the playhead (Z)"),
    (Command::Mask, MASK_ICON, "Add mask", "Blur, pixelate or highlight a region (M)"),
    (Command::Camera, CAMERA_ICON, "Add camera", "Add a camera layout at the playhead"),
];

pub(super) fn playback(ui: &mut Ui, ed: &mut Editor) {
    let elapsed = fmt_time(ed.playhead);
    let total = fmt_time(ed.duration());
    let status = if ed.speech.busy() { Some("Analyzing speech…") } else { ed.status.as_deref() };
    clock(ui, &elapsed, &total, status);
}

pub(super) fn edits(ui: &mut Ui, ed: &mut Editor) {
    let fit = super::timeline::fit_scale(ui.available_width(), ed.duration());
    let mut scale = if ed.px_per_sec == 0. { fit } else { ed.px_per_sec };
    let before = scale;
    let limits = fit / 2.5..=(fit * 8.).max(400.);
    scale = scale.clamp(*limits.start(), *limits.end());
    let command = tools(ui, ed.rec.meta.camera.is_some(), ed.is_playing(), ed.looping, &mut scale, limits);
    if before != scale {
        ed.px_per_sec = if (scale / fit - 1.).abs() < 0.001 { 0. } else { scale };
        ed.speech.scroll_timeline = true;
    }
    dispatch(ed, command);
}

fn dispatch(ed: &mut Editor, command: Option<Command>) {
    match command {
        Some(Command::PlayPause) => ed.toggle_play(),
        Some(Command::FromBeginning) => {
            ed.seek(0.0);
            ed.speech.scroll_timeline = true;
        }
        Some(Command::Loop) => ed.looping = !ed.looping,
        Some(Command::Split) => ed.split(),
        Some(Command::Zoom) => ed.add_zoom(),
        Some(Command::Mask) => ed.add_mask(),
        Some(Command::Camera) => ed.add_camera_layout(),
        None => {}
    }
}

pub(super) fn empty(ui: &mut Ui) {
    ui.add_enabled_ui(false, |ui| {
        clock(ui, "0:00.0", "0:00.0", None);
        widgets::gap(ui, theme::GROUP_GAP);
        tools(ui, false, false, false, &mut 20.0, 20.0..=400.0);
    });
}

pub(super) const CLOCK_H: f32 = 24.0;
const PLAY_W: f32 = 80.0;

#[derive(Clone, Copy, PartialEq)]
enum Preview {
    Hover,
    Pressed,
    Focus,
    Disabled,
}

fn state_override(ui: &Ui) -> Option<Preview> {
    ui.data(|data| data.get_temp(Id::new("transport-preview")))
}

/// Set a deterministic state for native snapshot review.
pub(super) fn set_preview(ui: &mut Ui, state: &str) {
    let preview = match state {
        "hover" => Some(Preview::Hover),
        "pressed" => Some(Preview::Pressed),
        "focus" => Some(Preview::Focus),
        "disabled" => Some(Preview::Disabled),
        _ => None,
    };
    ui.data_mut(|data| {
        if let Some(preview) = preview {
            data.insert_temp(Id::new("transport-preview"), preview);
        } else {
            data.remove::<Preview>(Id::new("transport-preview"));
        }
    });
}

fn digit_width(ui: &Ui, font: &FontId) -> f32 {
    let id = Id::new(("transport-digit-width", font.size.to_bits()));
    if let Some(width) = ui.data(|data| data.get_temp::<f32>(id)) {
        return width;
    }
    let width = ('0'..='9')
        .map(|digit| {
            ui.painter()
                .layout_no_wrap(digit.to_string(), font.clone(), Color32::WHITE)
                .size()
                .x
        })
        .fold(0.0, f32::max);
    ui.data_mut(|data| data.insert_temp(id, width));
    width
}

fn advance(ui: &Ui, c: char, font: &FontId, digit_w: f32) -> f32 {
    if c.is_ascii_digit() {
        digit_w
    } else {
        ui.painter()
            .layout_no_wrap(c.to_string(), font.clone(), Color32::WHITE)
            .size()
            .x
    }
}

fn tabular_width(ui: &Ui, text: &str, font: &FontId, digit_w: f32) -> f32 {
    text.chars().map(|c| advance(ui, c, font, digit_w)).sum()
}

/// Inter uses proportional digits by default. Fixed digit cells keep the clock
/// stable without introducing a second interface typeface.
fn paint_tabular(ui: &Ui, text: &str, right: Pos2, font: &FontId, color: Color32, digit_w: f32) {
    let mut x = right.x - tabular_width(ui, text, font, digit_w);
    for c in text.chars() {
        let advance = advance(ui, c, font, digit_w);
        if c.is_ascii_digit() {
            let glyph_w = ui
                .painter()
                .layout_no_wrap(c.to_string(), font.clone(), color)
                .size()
                .x;
            ui.painter().text(
                pos2(x + (digit_w - glyph_w) / 2.0, right.y),
                egui::Align2::LEFT_CENTER,
                c.to_string(),
                font.clone(),
                color,
            );
        } else {
            ui.painter()
                .text(pos2(x, right.y), egui::Align2::LEFT_CENTER, c.to_string(), font.clone(), color);
        }
        x += advance;
    }
}

fn playback_button(ui: &mut Ui, playing: bool) -> egui::Response {
    let (icon, label) = if playing { (Icon::Pause, "Pause") } else { (Icon::Play, "Play") };
    let preview = state_override(ui);
    let enabled = ui.is_enabled() && preview != Some(Preview::Disabled);
    let (rect, response) = ui.allocate_exact_size(
        vec2(PLAY_W, theme::CONTROL_H),
        if enabled { Sense::click() } else { Sense::hover() },
    );
    let response = widgets::hand(response, enabled);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, enabled, label));
    let pressed = response.is_pointer_button_down_on() || preview == Some(Preview::Pressed);
    let hovered = response.hovered() || preview == Some(Preview::Hover);
    let focused = response.has_focus() || preview == Some(Preview::Focus);
    let p = pal(ui);
    let fill = if !enabled {
        p.control
    } else if pressed {
        theme::blend(p.text, p.pressed)
    } else if hovered {
        theme::blend(p.text, p.hover)
    } else {
        p.text
    };
    ui.painter().rect_filled(rect, 6, fill);
    ui.painter().rect_stroke(rect, 6, Stroke::new(1.0, p.control_border), egui::StrokeKind::Inside);
    if focused && enabled {
        ui.painter().rect_stroke(rect.expand(2.0), 8, Stroke::new(1.5, p.accent_line), egui::StrokeKind::Outside);
    }
    let ink = if enabled { p.inspector } else { p.secondary };
    let text = ui.painter().layout_no_wrap(label.into(), theme::TypeRole::PrimaryButton.font(), ink);
    let start = rect.center() - vec2((text.size().x + 20.0) / 2.0, 0.0);
    icon.paint(ui, start + vec2(8.0, 0.0), 16.0, ink);
    ui.painter().galley(start + vec2(20.0, -text.size().y / 2.0), text, ink);
    response
}

fn loop_button(ui: &mut Ui, looping: bool) -> egui::Response {
    let preview = state_override(ui);
    let enabled = ui.is_enabled() && preview != Some(Preview::Disabled);
    let width = theme::CONTROL_H;
    let (rect, response) = ui.allocate_exact_size(
        vec2(width, theme::CONTROL_H),
        if enabled { Sense::click() } else { Sense::hover() },
    );
    let response = widgets::hand(response, enabled);
    response.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Checkbox, enabled, looping, "Loop playback"));
    widgets::toolbar_tooltip(
        ui,
        &response,
        if enabled { "Loop playback (L)" } else { "Record a clip to enable looping" },
    );
    let pressed = response.is_pointer_button_down_on() || preview == Some(Preview::Pressed);
    let hovered = response.hovered() || preview == Some(Preview::Hover);
    let focused = response.has_focus() || preview == Some(Preview::Focus);
    let p = pal(ui);
    let selection = super::motion::toggle(ui, response.id.with("selection"), looping && enabled);
    let hover = super::motion::toggle(ui, response.id.with("hover"), hovered && enabled && !looping);
    let resting = widgets::lerp_color(Color32::TRANSPARENT, p.hover, hover);
    let fill = if !enabled {
        Color32::TRANSPARENT
    } else if pressed {
        theme::accent()
    } else {
        let selected_fill = if hovered { theme::blend(p.pressed, p.hover) } else { p.pressed };
        widgets::lerp_color(resting, selected_fill, selection)
    };
    if fill.a() > 0 {
        ui.painter().rect_filled(rect, 6, fill);
    }
    if focused && enabled {
        ui.painter()
            .rect_stroke(rect, 6, Stroke::new(1.5, p.accent_line), egui::StrokeKind::Inside);
    }
    let ink = if !enabled {
        p.tertiary
    } else if pressed {
        theme::ON_YELLOW
    } else {
        widgets::lerp_color(p.secondary, p.text, selection.max(hover))
    };
    Icon::ArrowsRepeat.paint(ui, rect.center(), 16.0, ink);
    response
}

pub(super) fn clock(ui: &mut Ui, elapsed: &str, total: &str, status: Option<&str>) {
    ui.scope(|ui| {
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), CLOCK_H), Sense::hover());
        let font = theme::TypeRole::Body.font();
        let digit_w = digit_width(ui, &font);
        let clock_w = tabular_width(ui, &format!("{total} / {total}"), &font, digit_w);
        let right = rect.center().x + clock_w / 2.0;
        let clock_rect = egui::Rect::from_center_size(rect.center(), vec2(clock_w + 24., CLOCK_H));
        let p = pal(ui);
        ui.painter().rect_filled(clock_rect, CLOCK_H / 2., p.popover);
        ui.painter().rect_stroke(clock_rect, CLOCK_H / 2., Stroke::new(1., p.control_border), egui::StrokeKind::Inside);
        let response = ui.interact(clock_rect, ui.id().with("time"), Sense::hover());
        response.widget_info(|| {
            egui::WidgetInfo::labeled(
                egui::WidgetType::Label,
                ui.is_enabled(),
                format!("Elapsed {elapsed}, total {total}"),
            )
        });
        let suffix = format!(" / {total}");
        let suffix_w = tabular_width(ui, &suffix, &font, digit_w);
        paint_tabular(ui, elapsed, pos2(right - suffix_w, rect.center().y), &font, p.text, digit_w);
        paint_tabular(ui, &suffix, pos2(right, rect.center().y), &font, p.secondary, digit_w);
        if let Some(message) = status {
            let mut bounds = rect.shrink2(vec2(theme::GROUP_GAP, 0.0));
            bounds.max.x = clock_rect.left() - theme::GROUP_GAP;
            if bounds.is_positive() {
                ui.scope_builder(egui::UiBuilder::new().max_rect(bounds)
                    .layout(egui::Layout::left_to_right(egui::Align::Center)), |ui| {
                    let text = theme::text(theme::TypeRole::Caption, message, p.secondary);
                    ui.add(egui::Label::new(text).truncate()).on_hover_text(message);
                });
            }
        }
        response.on_hover_text("Elapsed / total duration");
    });
}

const SCALE_WIDTH: f32 = 144.;
const FROM_BEGINNING: &str = "From the beginning";

pub(super) fn tools(ui: &mut Ui, camera: bool, playing: bool, looping: bool, scale: &mut f32, range: std::ops::RangeInclusive<f32>) -> Option<Command> {
    let mut command = None;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = theme::ROW_GAP;
        let bar = ui.available_rect_before_wrap();
        let additions = if camera { ADD } else { &ADD[..2] };
        let width = |ui: &Ui, label: &str| widgets::tool_button_width(ui, label);
        let action = |ui: &mut Ui, icon: Icon, label: &str| {
            widgets::tool_button(ui, icon, label, None)
        };
        // Every tool explains itself with the same bubble the navigation icons use.
        let action = |ui: &mut Ui, icon: Icon, label: &str, tip: &str| {
            let response = action(ui, icon, label);
            widgets::toolbar_tooltip(ui, &response, tip);
            response
        };
        let split = width(ui, "Split") + theme::ROW_GAP;
        let full = additions.iter().map(|(_, _, label, _)| width(ui, label) + theme::ROW_GAP).sum::<f32>();
        let base = 2.0 * theme::CONTROL_H + theme::DETAIL_GAP;
        let leading = PLAY_W + 3.0 * theme::ROW_GAP + 2.0 * theme::CONTROL_H;
        let free = bar.width() - leading - split - base;
        let spare = free - full - theme::GROUP_GAP;
        let slider_width = if spare >= 72. + theme::DETAIL_GAP {
            (spare - theme::DETAIL_GAP).min(SCALE_WIDTH)
        } else if spare < 0. && bar.width() >= 480. {
            (bar.width() - 440.).min(SCALE_WIDTH)
        } else { 0. };
        let zoom_width = base + if slider_width > 0. { slider_width + theme::DETAIL_GAP } else { 0. };
        let room = free - (zoom_width-base);
        let compact = room < full + theme::GROUP_GAP;
        let play = playback_button(ui, playing);
        widgets::toolbar_tooltip(
            ui,
            &play,
            if play.enabled() { "Play (Space)" } else { "Record a clip to enable playback" },
        );
        if play.clicked() {
            command = Some(Command::PlayPause);
        }
        let from_beginning = widgets::symbol_button(ui, FROM_BEGINNING, true, vec2(theme::CONTROL_H, theme::CONTROL_H), true, |ui, center, color| {
            Icon::SkipBackward.paint(ui, center, 16.0, color);
        });
        widgets::toolbar_tooltip(
            ui,
            &from_beginning,
            if from_beginning.enabled() { FROM_BEGINNING } else { "Record a clip to enable seeking" },
        );
        if from_beginning.clicked() {
            command = Some(Command::FromBeginning);
        }
        if loop_button(ui, looping).clicked() {
            command = Some(Command::Loop);
        }
        if action(ui, Icon::Scissors, "Split", "Split at playhead (S)").clicked() {
            command = Some(Command::Split);
        }
        if compact {
            let id = egui::Id::new("add-menu");
            let button = ui.push_id("compact-add", |ui| {
                widgets::flat_button_quiet(ui, "Add", Some(Icon::AngleDown), egui::Popup::is_id_open(ui.ctx(), id))
            }).inner;
            widgets::menu_popup_sized(ui, &button, widgets::MENU_SUB_W).id(id).show(|ui| {
                widgets::menu_contents(ui, widgets::MENU_SUB_W);
                for &(action, icon, label, tip) in additions {
                    if widgets::menu_icon_item(ui, label, icon).on_hover_text(tip).clicked() {
                        command = Some(action);
                        ui.close();
                    }
                }
            });
        } else {
            ui.push_id("expanded-add", |ui| {
                for &(cmd, icon, label, tip) in additions {
                    if action(ui, icon, label, tip).clicked() {
                        command = Some(cmd);
                    }
                }
            });
        }

        ui.spacing_mut().item_spacing.x = theme::DETAIL_GAP;
        ui.add_space((ui.available_width() - zoom_width).max(0.0));
        let size = vec2(theme::CONTROL_H, theme::CONTROL_H);
        let symbol = |ui: &mut Ui, name: &str, increase: bool, enabled: bool| {
            widgets::symbol_button(ui, name, enabled, size, true, |ui, center, color| {
                icons::zoom_icon(ui, center, 16.0, color, increase);
            })
        };
        let zoom_out = symbol(ui, "Zoom out timeline view", false, *scale > *range.start());
        widgets::toolbar_tooltip(ui, &zoom_out, "Zoom out the timeline view");
        if zoom_out.clicked() {
            *scale = (*scale / 1.25).max(*range.start());
        }
        if slider_width > 0. {
            ui.scope(|ui| {
                ui.spacing_mut().slider_width = slider_width;
                if state_override(ui) == Some(Preview::Disabled) {
                    ui.disable();
                }
                ui.visuals_mut().selection.bg_fill = pal(ui).accent_line;
                let response = ui.scope(|ui| {
                    // Keep egui's input handling without drawing a second knob underneath.
                    ui.set_opacity(0.);
                    ui.add(egui::Slider::new(scale, range.clone())
                        .handle_shape(egui::style::HandleShape::Rect { aspect_ratio: theme::SLIDER_KNOB_ASPECT })
                        .logarithmic(true).show_value(false).smart_aim(false))
                }).inner;
                let fit = *range.start() * 2.5;
                let zoom = 100. * *scale / fit;
                let max = 100. * range.end() / fit;
                let hint = format!("Timeline zoom {zoom:.0}% · 40% – {max:.0}%\nDouble-click to fit");
                widgets::toolbar_tooltip(ui, &response, &hint);
                if response.double_clicked() { *scale = *range.start() * 2.5; }
                let limits = f64::from(*range.start())..=f64::from(*range.end());
                widgets::repaint_compact_slider(ui, &response, f64::from(*scale), limits, true, slider_width, false);
            });
        } else {
            ui.skip_ahead_auto_ids(1);
        }
        let zoom_in = symbol(ui, "Zoom in timeline view", true, *scale < *range.end());
        widgets::toolbar_tooltip(ui, &zoom_in, "Zoom in the timeline view");
        if zoom_in.clicked() {
            *scale = (*scale * 1.25).min(*range.end());
        }
    });
    command
}

#[cfg(test)]
mod tests;
