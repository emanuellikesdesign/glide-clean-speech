//! Shared interface motion. Durations come from egui's style so the system's
//! reduced-motion preference can disable every transition in one place.

use egui::{Context, Id, Rect, Sense, Ui, vec2};
use egui_animation::{animate_bool_eased, easing};

pub const DURATION: f32 = 0.16;

#[derive(Clone, Copy)]
struct Counter {
    from: f64,
    target: f64,
    started: f64,
}

impl Counter {
    // Limit the number of turns so a large jump settles as quickly as a small edit.
    fn sample(self, progress: f64) -> (f64, f64, f32) {
        let scale = [1., 10., 100.].into_iter()
            .find(|scale| [self.from, self.target].iter().all(|v| {
                let n: f64 = v * scale;
                (n - n.round()).abs() < 1e-6
            }))
            .unwrap_or(100.);
        let delta = (self.target - self.from) * scale;
        let steps = delta.abs().round().clamp(1., 3.);
        let phase = progress * steps;
        let at = |i: f64| ((self.from * scale) + delta * i / steps).round() / scale;
        let a = at(phase.floor());
        let b = at(phase.floor() + 1.);
        (a, b, easing::cubic_in_out(phase.fract() as f32))
    }
}

/// Typing already shows the new number. Don't replay the old one on commit.
pub fn reset_number(ui: &Ui, id: Id, unit: &str) {
    ui.data_mut(|d| d.remove::<Counter>(id.with(("counter", unit))));
}

fn rolling_digit(
    painter: &egui::Painter, pos: egui::Pos2, ch: char, font: &egui::FontId,
    color: egui::Color32, opacity: f32,
) {
    if opacity <= 0. { return; }
    let glyph = painter.layout_no_wrap(ch.to_string(), font.clone(), color);
    // Spread ink mainly in the direction of travel. At either end of the
    // turn the moving glyph resolves to one sharp sample.
    let blur = 4. * opacity * (1. - opacity);
    let draw = |dx: f32, dy: f32, weight: f32| {
        let tint = color.gamma_multiply(opacity * weight);
        if tint.a() > 0 {
            painter.galley_with_override_text_color(
                pos + vec2(dx, dy) * blur, glyph.clone(), tint,
            );
        }
    };
    draw(0., 0., 1. - 0.80 * blur);
    for sign in [-1., 1.] {
        draw(0., sign, 0.16 * blur);
        draw(0., 2. * sign, 0.08 * blur);
        draw(sign, -0.5, 0.08 * blur);
        draw(sign, 0.5, 0.08 * blur);
    }
}

/// Return the space occupied by both numbers so labels stay clear of moving digits.
pub fn rolling_number(
    ui: &Ui, id: Id, rect: Rect, align: egui::Align2, value: f64, unit: &str,
    font: &egui::FontId,
) -> Option<Rect> {
    let key = id.with(("counter", unit));
    let now = ui.input(|i| i.time);
    let duration = f64::from(ui.style().animation_time);
    let target = (value * 100.).round() / 100.;
    let settled = Counter { from: target, target, started: now };
    let previous = ui.data(|d| d.get_temp::<Counter>(key));
    let mut counter = previous.unwrap_or(settled);
    if !target.is_finite() {
        ui.data_mut(|d| d.remove::<Counter>(key));
        return None;
    }
    if previous.is_none() || duration <= 0. {
        ui.data_mut(|d| d.insert_temp(key, settled));
        return None;
    }
    let mut t = ((now - counter.started) / duration).max(0.);
    if counter.target != target {
        // During a scrub, update the destination without restarting on every frame.
        if t >= 1. || counter.from == counter.target {
            counter = Counter { from: counter.target, ..settled };
            t = 0.;
        } else {
            counter.target = target;
        }
        ui.data_mut(|d| d.insert_temp(key, counter));
    } else if counter.from == target {
        return None;
    } else if t >= 1. {
        ui.data_mut(|d| d.insert_temp(key, settled));
        return None;
    }
    if counter.from == target { return None; }
    ui.ctx().request_repaint();
    let (a, b, turn) = counter.sample(t);
    let format = |n: f64| format!("{n:.2}").trim_end_matches('0').trim_end_matches('.').to_owned();
    let old = format(a);
    let new = format(b);
    let decimal = |s: &str| s.find('.').unwrap_or(s.len()) as isize;
    let shift = decimal(&old) - decimal(&new);
    let color = super::theme::pal(ui).text;
    let painter = ui.painter().with_clip_rect(rect);
    let before = painter.layout_no_wrap(format!("{old}{unit}"), font.clone(), color);
    let run = painter.layout_no_wrap(format!("{new}{unit}"), font.clone(), color);
    let old_bounds = align.align_size_within_rect(before.size(), rect);
    let bounds = align.align_size_within_rect(run.size(), rect);
    let painter = painter.with_clip_rect(bounds.union(old_bounds));
    let height = bounds.height() * if b > a { 1. } else { -1. };
    let old_glyphs = &before.rows[0].row.glyphs;
    for (i, glyph) in old_glyphs.iter().enumerate().take(old.len()) {
        let j = (i as isize - shift) as usize;
        if glyph.chr.is_ascii_digit() && !new.as_bytes().get(j).is_some_and(u8::is_ascii_digit) {
            rolling_digit(&painter, old_bounds.min + vec2(glyph.pos.x, -turn * height),
                glyph.chr, font, color, 1. - turn);
        }
    }
    for (i, glyph) in run.rows[0].row.glyphs.iter().enumerate() {
        let index = if i < new.len() { (i as isize + shift) as usize } else { old.len() + (i - new.len()) };
        let end = bounds.left() + glyph.pos.x;
        let start = old_glyphs.get(index)
            .filter(|g| g.chr == glyph.chr || (g.chr.is_ascii_digit() && glyph.chr.is_ascii_digit()))
            .map_or(end, |g| old_bounds.left() + g.pos.x);
        let x = egui::lerp(start..=end, turn);
        let pos = egui::pos2(x, bounds.top());
        let prev = old.as_bytes().get(index).copied().map(char::from);
        if i < new.len() && glyph.chr.is_ascii_digit() && prev != Some(glyph.chr) {
            if let Some(ch) = prev.filter(char::is_ascii_digit) {
                rolling_digit(&painter, pos - vec2(0., turn * height), ch, font, color, 1. - turn);
            }
            rolling_digit(&painter, pos + vec2(0., (1. - turn) * height), glyph.chr, font, color, turn);
        } else {
            painter.text(pos, egui::Align2::LEFT_TOP, glyph.chr, font.clone(), color);
        }
    }
    Some(bounds.union(old_bounds))
}

fn set_reduced_motion(ctx: &Context, reduced: bool) {
    let duration = if reduced { 0.0 } else { DURATION };
    for theme in [egui::Theme::Light, egui::Theme::Dark] {
        if (ctx.style_of(theme).animation_time - duration).abs() > f32::EPSILON {
            ctx.style_mut_of(theme, |style| style.animation_time = duration);
        }
    }
}

/// Keep native and crate-driven transitions on the current system preference.
pub fn sync(ctx: &Context) {
    set_reduced_motion(ctx, super::macos::prefers_reduced_motion());
}

/// Ease a binary control without changing its interaction bounds.
pub fn toggle(ui: &Ui, id: impl egui::AsId, target: bool) -> f32 {
    animate_bool_eased(ui.ctx(), id, target, easing::cubic_in_out, ui.style().animation_time)
}

#[derive(Clone, Copy)]
struct ValueMotion {
    from: f32,
    to: f32,
    started: f64,
    value: f32,
}

/// Ease a scalar from its currently rendered value, including on reversal.
pub fn value(ui: &Ui, id: impl egui::AsId, target: f32) -> f32 {
    let id = Id::new(id).with("value-motion");
    let ctx = ui.ctx();
    let duration = ui.style().animation_time;
    let now = ui.input(|input| input.time);
    if duration <= 0.0 {
        set_value_id(ui, id, target);
        return target;
    }
    let mut state = ctx.data(|data| data.get_temp::<ValueMotion>(id)).unwrap_or(ValueMotion {
        from: target,
        to: target,
        started: now,
        value: target,
    });
    if state.to != target {
        state.from = state.value;
        state.to = target;
        state.started = now;
    }
    let progress = ((now - state.started) as f32 / duration).clamp(0.0, 1.0);
    state.value = state.from + (state.to - state.from) * easing::cubic_out(progress);
    state.value = state.value.clamp(state.from.min(state.to), state.from.max(state.to));
    if progress >= 1.0 {
        state.from = target;
        state.value = target;
    } else {
        ctx.request_repaint();
    }
    ctx.data_mut(|data| data.insert_temp(id, state));
    state.value
}

fn set_value_id(ui: &Ui, id: Id, target: f32) {
    let now = ui.input(|input| input.time);
    ui.ctx().data_mut(|data| data.insert_temp(id, ValueMotion {
        from: target,
        to: target,
        started: now,
        value: target,
    }));
}

/// Keep the animation's starting point aligned with direct manipulation.
pub fn set_value(ui: &Ui, id: impl egui::AsId, target: f32) {
    set_value_id(ui, Id::new(id).with("value-motion"), target);
}

fn store_focus(ctx: &Context, id: Id, rect: Rect) {
    let focused = ctx.memory(|memory| memory.focused());
    let inside = focused.filter(|focused| {
        ctx.read_response(*focused).is_some_and(|response| rect.contains_rect(response.rect))
    });
    let key = id.with("focus");
    ctx.data_mut(|data| {
        if let Some(focused) = inside {
            data.insert_temp(key, focused);
        } else {
            data.remove::<Id>(key);
        }
    });
}

fn surrender_focus(ctx: &Context, id: Id) {
    let key = id.with("focus");
    if let Some(focused) = ctx.data(|data| data.get_temp::<Id>(key)) {
        ctx.memory_mut(|memory| memory.surrender_focus(focused));
    }
    ctx.data_mut(|data| data.remove::<Id>(key));
}

/// Fade in a new tab without moving its hit targets or running the previous tab.
pub fn tab_content(ui: &mut Ui, tab: Id) {
    let key = ui.id().with("active-tab");
    let previous = ui.data_mut(|data| {
        let previous = data.get_temp::<Id>(key);
        data.insert_temp(key, tab);
        previous
    });
    if previous.is_some_and(|prev| prev != tab) {
        set_value(ui, key, 0.);
    }
    let progress = value(ui, key, 1.);
    ui.multiply_opacity(0.2 + 0.8 * progress);
}

/// Start a control that appears for the first time from closed, so it unfolds
/// instead of arriving fully drawn.
pub fn insert(ui: &Ui, id: impl egui::AsId) {
    toggle(ui, id, false);
}

/// Keep a copy of the last settings for the closing frames. The disabled
/// controls paint that copy without writing back to the project. `lead` is a
/// gap above the controls that grows and shrinks with them. Returns the
/// amount still visible, so callers can drop a removed item once it reaches zero.
pub fn settings<T: Clone + Send + Sync + 'static>(
    ui: &mut Ui, id: Id, current: Option<&mut T>, lead: f32, draw: impl FnOnce(&mut Ui, &mut T),
) -> f32 {
    let key = id.with("closing-settings");
    let removed = current.is_none();
    let amount = collapse_inner(ui, id, !removed, lead, true, |ui| {
        if let Some(current) = current {
            if ui.is_enabled() {
                draw(ui, current);
            } else {
                draw(ui, &mut current.clone());
            }
            ui.data_mut(|d| d.insert_temp(key, current.clone()));
        } else if let Some(mut last) = ui.data(|d| d.get_temp::<T>(key)) {
            draw(ui, &mut last);
        }
    });
    if removed && amount <= 0.0 {
        ui.data_mut(|d| d.remove::<T>(key));
    }
    amount
}

/// Reveal optional controls and reserve their height while they open.
/// Hidden closures are not run, so they cannot retain focus or mutate state.
pub fn collapse(ui: &mut Ui, id: Id, visible: bool, content: impl FnOnce(&mut Ui)) {
    collapse_inner(ui, id, visible, 0., false, content);
}

fn collapse_inner(ui: &mut Ui, id: Id, visible: bool, lead: f32, paint_closing: bool, content: impl FnOnce(&mut Ui)) -> f32 {
    let ctx = ui.ctx().clone();
    let seen_id = id.with("seen");
    let seen = ctx.data(|data| data.get_temp::<bool>(seen_id).unwrap_or(false));
    let duration = ui.style().animation_time;
    // Always advance the boolean manager, including at zero duration, so an old
    // transition cannot resume when reduced motion is turned off again.
    let now = ui.input(|i| i.time);
    let frame = ctx.cumulative_frame_nr();
    let last = ctx.data_mut(|data| {
        let last = data.get_temp_mut_or_insert_with(id.with("last-render"), || (frame, now));
        std::mem::replace(last, (frame, now))
    });
    // An inactive inspector misses animation ticks. Settle it when returning
    // after a full transition, without skipping edits after an idle frame.
    let amount = if frame > last.0 + 1 && now - last.1 >= duration as f64 {
        animate_bool_eased(&ctx, id, visible, easing::cubic_in_out, 0.)
    } else {
        toggle(ui, id, visible)
    };
    if !visible {
        surrender_focus(&ctx, id);
    }
    if lead > 0. {
        ui.add_space(lead * amount);
    }
    if amount <= 0.0 {
        // Match the two parent IDs used by the visible path without allocating space.
        ui.skip_ahead_auto_ids(2);
        ctx.data_mut(|data| data.insert_temp(seen_id, true));
        return amount;
    }

    let spacing = ui.spacing().item_spacing.y;
    let stored_height = ctx.data(|data| data.get_temp::<f32>(id).unwrap_or(0.0));
    if !visible && !paint_closing {
        let height = stored_height * amount;
        ui.spacing_mut().item_spacing.y = spacing * amount;
        ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
        ui.spacing_mut().item_spacing.y = spacing;
        // The blank allocation uses one ID; keep the visible path's total at two.
        ui.skip_ahead_auto_ids(1);
        ctx.data_mut(|data| data.insert_temp(seen_id, true));
        return amount;
    }

    let top = ui.next_widget_position();
    let width = ui.available_width();
    let available_height = ui.available_height();
    let transitioning = seen && duration > 0.0 && amount < 1.0;
    let mut child = ui.new_child(egui::UiBuilder::new()
        .id_salt(id)
        .max_rect(Rect::from_min_size(top, vec2(width, available_height)))
        .layout(*ui.layout()));
    // The layout bounds scroll with the content. Once open, inherit the
    // viewport clip so controls below the initial fold can scroll into view.
    if transitioning {
        let reveal = Rect::from_min_size(top, vec2(width, stored_height * amount));
        child.set_clip_rect(child.clip_rect().intersect(reveal));
    }
    if !visible || amount < 1.0 {
        // Moving targets should not accept input until fully revealed.
        let opacity = child.opacity();
        child.disable();
        child.set_opacity(opacity * amount);
    }
    content(&mut child);

    let content_height = child.min_size().y;
    // Clip and cursor allocation share one height basis. The new
    // measurement takes effect on the next frame, including in nested collapses.
    let measured_height = if transitioning { stored_height } else { content_height };
    // Keep trailing spacing outside the measured rect so nested groups count it once.
    let height = measured_height * amount;
    let content_rect = Rect::from_min_size(top, vec2(width, content_height));
    ui.spacing_mut().item_spacing.y = spacing * amount;
    ui.allocate_exact_size(vec2(width, height), Sense::hover());
    ui.spacing_mut().item_spacing.y = spacing;
    ctx.data_mut(|data| {
        if visible { data.insert_temp(id, content_height); }
        data.insert_temp(seen_id, true);
    });
    if visible && amount >= 1.0 {
        store_focus(&ctx, id, content_rect);
    }
    amount
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Pos2, RawInput, vec2};
    use std::cell::Cell;

    fn input(time: f64) -> RawInput {
        RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(240., 200.))),
            time: Some(time),
            ..Default::default()
        }
    }

    fn frame(ctx: &Context, time: f64, visible: bool) -> egui::FullOutput {
        crate::app::test_frame(ctx, input(time), |ui| {
            collapse(ui, Id::new("optional"), visible, |ui| {
                ui.label("Optional controls");
            });
        })
    }

    #[test]
    fn toggle_eases_and_reduced_motion_snaps() {
        let ctx = Context::default();
        crate::app::theme::apply(&ctx);
        let render = |time: f64, target: bool| {
            let mut amount = 0.0;
            crate::app::test_frame(&ctx, input(time), |ui| amount = toggle(ui, Id::new("switch"), target));
            amount
        };
        assert_eq!(render(0.0, false), 0.0);
        assert_eq!(render(0.0, true), 0.0);
        let midpoint = render(0.08, true);
        assert!((midpoint - 0.5).abs() < 0.001, "midpoint was {midpoint}");
        assert_eq!(render(0.2, true), 1.0);
        set_reduced_motion(&ctx, true);
        assert_eq!(render(0.3, false), 0.0);
        set_reduced_motion(&ctx, false);
        assert_eq!(render(0.4, false), 0.0);
    }

    #[test]
    fn slider_values_retarget_without_jumping() {
        let ctx = Context::default();
        crate::app::theme::apply(&ctx);
        let id = Id::new("slider");
        let render = |time: f64, target: f32, direct: bool| {
            let mut value = 0.0;
            crate::app::test_frame(&ctx, input(time), |ui| {
                if direct {
                    set_value(ui, id, target);
                    value = target;
                } else {
                    value = super::value(ui, id, target);
                }
            });
            value
        };
        assert_eq!(render(0.0, 0.2, false), 0.2);
        assert_eq!(render(0.01, 0.8, false), 0.2);
        let moving = render(0.02, 0.8, false);
        assert!(moving > 0.2 && moving < 0.8, "value was {moving}");
        assert_eq!(render(0.03, 0.8, true), 0.8);
        assert_eq!(render(0.04, 0.8, false), 0.8);

        let before_reversal = render(0.05, 0.1, false);
        let reversal_start = render(0.06, 0.9, false);
        assert_eq!(reversal_start, before_reversal);
        let reversed = render(0.07, 0.9, false);
        assert!(reversed >= before_reversal.min(0.9) && reversed <= before_reversal.max(0.9));
        assert!((0.0..=1.0).contains(&reversed));
        set_reduced_motion(&ctx, true);
        assert_eq!(render(0.08, 0.4, false), 0.4);
        set_reduced_motion(&ctx, false);
        assert_eq!(render(0.09, 0.4, false), 0.4);
    }

    #[test]
    fn collapse_preserves_ids_and_skips_hidden_content() {
        let ctx = Context::default();
        crate::app::theme::apply(&ctx);
        let runs = Cell::new(0);
        let render = |time: f64, visible: bool, reduced: bool| {
            set_reduced_motion(&ctx, reduced);
            let mut following = Id::NULL;
            crate::app::test_frame(&ctx, input(time), |ui| {
                collapse(ui, Id::new("optional"), visible, |ui| {
                    runs.set(runs.get() + 1);
                    ui.label("Optional controls");
                });
                following = ui.auto_id_with("after");
                ui.label("After");
            });
            following
        };
        let ids = [
            render(0.0, true, false),
            render(0.01, true, false),
            render(0.02, false, false),
            render(0.03, false, true),
            render(0.04, true, true),
        ];
        assert!(ids.windows(2).all(|pair| pair[0] == pair[1]), "following IDs changed: {ids:?}");
        assert_eq!(runs.get(), 3, "hidden content ran");
    }

    #[test]
    fn collapse_salts_content_by_id() {
        let ctx = Context::default();
        crate::app::theme::apply(&ctx);
        let render = |id: Id| {
            let mut content_id = Id::NULL;
            crate::app::test_frame(&ctx, input(0.0), |ui| {
                collapse(ui, id, true, |ui| {
                    content_id = ui.id();
                    ui.label("Content");
                });
            });
            content_id
        };
        assert_ne!(render(Id::new("zoom-a")), render(Id::new("zoom-b")));
    }

    #[test]
    fn counter_steps_by_display_precision_and_caps_large_jumps() {
        let sample = |from, target, t| Counter { from, target, started: 0. }.sample(t);
        assert_eq!(sample(98., 100., 0.25), (98., 99., 0.5));
        assert_eq!(sample(98., 100., 0.75), (99., 100., 0.5));
        assert_eq!(sample(1.12, 1.10, 0.75), (1.11, 1.10, 0.5));
        assert_eq!(sample(0., 1500., 0.5), (500., 1000., 0.5));
    }

    #[test]
    fn switching_tabs_fades_only_on_change_and_respects_reduce_motion() {
        let ctx = Context::default();
        crate::app::theme::apply(&ctx);
        set_reduced_motion(&ctx, false);
        let render = |time, tab| {
            let mut opacity = 0.;
            crate::app::test_frame(&ctx, input(time), |ui| {
                tab_content(ui, Id::new(tab));
                opacity = ui.opacity();
            });
            opacity
        };
        assert_eq!(render(0., "cursor"), 1.);
        let start = render(0.01, "audio");
        let mid = render(0.08, "audio");
        assert!(0. < start && start < mid && mid < 1.);
        assert_eq!(render(0.25, "audio"), 1.);
        set_reduced_motion(&ctx, true);
        assert_eq!(render(0.26, "cursor"), 1.);
    }

    #[test]
    fn rolling_digits_blur_and_fade_without_softening_the_unit() {
        let ctx = Context::default();
        crate::app::theme::apply(&ctx);
        set_reduced_motion(&ctx, false);
        let render = |time, value| {
            let out = crate::app::test_frame(&ctx, input(time), |ui| {
                rolling_number(ui, Id::new("opacity"), ui.max_rect(), egui::Align2::CENTER_CENTER,
                    value, "%", &egui::FontId::proportional(13.));
            });
            let mut samples = std::collections::HashMap::<String, Vec<(Pos2, u8)>>::new();
            for shape in out.shapes {
                if let egui::Shape::Text(t) = shape.shape {
                    let color = t.override_text_color.unwrap_or(t.fallback_color);
                    samples.entry(t.galley.text().to_owned()).or_default().push((t.pos, color.a()));
                }
            }
            samples
        };
        render(0., 34.);
        let start = render(0.01, 35.);
        let mid = render(0.09, 35.);
        for fixed in ["%", "3"] {
            assert_eq!(mid[fixed].len(), 1);
            let (pos, alpha) = mid[fixed][0];
            assert_eq!(pos.y, start[fixed][0].0.y);
            assert_eq!(alpha, start[fixed][0].1);
        }
        for digit in ["4", "5"] {
            let samples = &mid[digit];
            assert!(samples.iter().any(|(p, _)| p.y != samples[0].0.y), "missing blur on {digit}");
            let alpha: u32 = samples.iter().map(|(_, a)| u32::from(*a)).sum();
            assert!(alpha > 0 && alpha < u32::from(start["4"][0].1), "missing fade on {digit}");
        }
        assert!(!start.contains_key("5"));
        assert!(render(0.2, 35.).is_empty());
    }

    #[test]
    fn digits_roll_in_both_directions_and_respect_reduced_motion() {
        let ctx = Context::default();
        crate::app::theme::apply(&ctx);
        set_reduced_motion(&ctx, false);
        let render = |time, value| {
            let output = crate::app::test_frame(&ctx, input(time), |ui| {
                rolling_number(ui, Id::new("size"), ui.max_rect(), egui::Align2::CENTER_CENTER,
                    value, "%", &egui::FontId::proportional(13.));
            });
            output.shapes.into_iter().filter_map(|shape| match shape.shape {
                egui::Shape::Text(t) => Some((t.galley.text().to_owned(), t.pos.y)),
                _ => None,
            }).collect::<std::collections::HashMap<_, _>>()
        };
        assert!(render(0., 34.).is_empty());
        render(0.01, 35.);
        let up = render(0.09, 35.);
        assert_eq!(up["3"], up["%"]);
        assert!(up["4"] < up["3"] && up["5"] > up["3"]);
        assert!(render(0.20, 35.).is_empty());
        render(0.21, 34.);
        let down = render(0.29, 34.);
        assert!(down["5"] > down["3"] && down["4"] < down["3"]);
        set_reduced_motion(&ctx, true);
        assert!(render(0.30, 99.).is_empty());
        set_reduced_motion(&ctx, false);
        assert!(render(0.31, 99.).is_empty());
    }

    #[test]
    fn scrolled_camera_shadow_keeps_the_bottom_row_visible() {
        let ctx = Context::default();
        crate::app::theme::apply(&ctx);
        let mut camera = crate::project::model::CameraStyle { shadow: true, ..Default::default() };
        for frame in 0..3 {
            let output = crate::app::test_frame(&ctx, input(frame as f64), |ui| {
                egui::ScrollArea::vertical().vertical_scroll_offset(260.0).show(ui, |ui| {
                    collapse(ui, Id::new("camera"), true, |ui| {
                        ui.add_space(180.0);
                        crate::app::panel::camera_shadow(ui, &mut camera);
                    });
                });
            });
            if frame == 2 {
                let (row, clip) = output.shapes.iter().find_map(|shape| match &shape.shape {
                    egui::Shape::Text(t) if t.galley.text() == "Blur" =>
                        Some((Rect::from_min_size(t.pos, t.galley.size()), shape.clip_rect)),
                    _ => None,
                }).expect("camera shadow Blur label");
                assert!(clip.contains_rect(row), "shadow row {row:?} clipped by {clip:?}");
            }
        }
    }

    #[test]
    fn nested_controls_keep_the_same_spacing_as_a_single_row() {
        let ctx = Context::default();
        crate::app::theme::apply(&ctx);
        crate::app::test_frame(&ctx, input(0.0), |ui| {
            let start = ui.cursor().top();
            ui.label("Level");
            let next = ui.cursor().top();
            collapse(ui, Id::new("audio"), true, |ui| {
                collapse(ui, Id::new("ducking"), true, |ui| {
                    ui.label("Level");
                });
            });
            assert_eq!(ui.cursor().top() - next, next - start);
        });
    }

    #[test]
    fn collapse_animates_trailing_spacing_with_height() {
        let ctx = Context::default();
        crate::app::theme::apply(&ctx);
        let id = Id::new("optional");
        let render = |time: f64, visible: bool| {
            let mut base = 0.0;
            let mut after = 0.0;
            let mut amount = 0.0;
            crate::app::test_frame(&ctx, input(time), |ui| {
                ui.label("Before");
                base = ui.cursor().top();
                collapse(ui, id, visible, |ui| {
                    ui.label("Optional controls");
                });
                after = ui.cursor().top();
                amount = toggle(ui, id, visible);
            });
            (amount, after - base)
        };
        let mut samples = vec![render(0.0, true)];
        let full_height = samples[0].1;
        samples.extend([
            render(0.01, true),
            render(0.02, false),
            render(0.10, false),
            render(0.20, false),
        ]);
        for (amount, height) in samples {
            assert!((height - amount * full_height).abs() < 0.75,
                "height {height} did not track amount {amount} against {full_height}");
        }
    }

    #[test]
    fn opening_clip_does_not_overlap_following_controls_when_content_shrinks() {
        let ctx = Context::default();
        crate::app::theme::apply(&ctx);
        let id = Id::new("optional");
        let render = |time: f64, visible: bool, tall: bool| {
            crate::app::test_frame(&ctx, input(time), |ui| {
                collapse(ui, id, visible, |ui| {
                    ui.label("Content");
                    if tall {
                        ui.add_space(80.0);
                    }
                });
                ui.label("After");
            })
        };
        render(0.0, true, true);
        render(0.01, false, true);
        render(0.20, false, true);
        render(0.21, true, false);
        let output = render(0.22, true, false);
        let content = output.shapes.iter().find(|shape| matches!(&shape.shape,
            egui::Shape::Text(text) if text.galley.text() == "Content")).expect("content");
        let after = output.shapes.iter().find_map(|shape| match &shape.shape {
            egui::Shape::Text(text) if text.galley.text() == "After" => Some(text.pos.y),
            _ => None,
        }).expect("following control");
        assert!(content.clip_rect.bottom() <= after + 0.75,
            "clip {:?} overlaps following control at {after}", content.clip_rect);
    }

    #[test]
    fn concealing_surrenders_contained_focus() {
        let ctx = Context::default();
        crate::app::theme::apply(&ctx);
        let render = |time: f64, visible: bool| {
            crate::app::test_frame(&ctx, input(time), |ui| {
                collapse(ui, Id::new("optional"), visible, |ui| {
                    let button = ui.button("Inside");
                    if time == 0.0 {
                        button.request_focus();
                    }
                });
            });
        };
        render(0.0, true);
        render(0.01, true);
        assert!(ctx.memory(|memory| memory.focused()).is_some());
        render(0.02, false);
        assert_eq!(ctx.memory(|memory| memory.focused()), None);
    }

    #[test]
    fn first_visible_render_and_reduced_motion_are_immediate() {
        let ctx = Context::default();
        crate::app::theme::apply(&ctx);
        let first = frame(&ctx, 0.0, true);
        assert!(first.shapes.iter().any(|shape| matches!(&shape.shape,
            egui::Shape::Text(text) if text.galley.text() == "Optional controls")));

        let reduced = Context::default();
        crate::app::theme::apply(&reduced);
        set_reduced_motion(&reduced, true);
        assert_eq!(reduced.style_of(egui::Theme::Light).animation_time, 0.0);
        assert_eq!(reduced.style_of(egui::Theme::Dark).animation_time, 0.0);
        assert!(frame(&reduced, 0.0, false).shapes.is_empty());
        assert!(frame(&reduced, 0.1, true).shapes.iter().any(|shape| matches!(&shape.shape,
            egui::Shape::Text(text) if text.galley.text() == "Optional controls")));
    }
}
