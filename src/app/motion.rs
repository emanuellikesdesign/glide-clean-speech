//! Shared interface motion. Durations come from egui's style so the system's
//! reduced-motion preference can disable every transition in one place.

use egui::{Context, Id, Rect, Sense, Ui, pos2, vec2};
use egui_animation::{animate_bool_eased, easing};

/// The panel slides at full layout width. Its clip follows the visible edge.
pub(super) fn sliding_panel(ui: &mut Ui, width: f32) {
    let fraction = ui.clip_rect().width() / width;
    if fraction < 0.999 {
        ui.disable();
        ui.set_opacity(fraction.clamp(0., 1.));
    }
}

pub const DURATION: f32 = 0.16;

// Rolling-counter settings, matching the reference component defaults.
const BOUNCE: f64 = 45.;
const STAGGER: f64 = 0.045;
const BLUR: f64 = 50.;
const COLUMNS: usize = 9;

/// Unit marks take this many base durations to grow on hover, and fewer to fold away.
const UNFOLD: f32 = 2.;
const FOLD: f32 = 1.5;

#[derive(Clone, Copy)]
struct Column {
    pos: f64,
    vel: f64,
    target: i64,
    pending: Option<(f64, i64)>,
}

#[derive(Clone)]
struct Counter {
    columns: [Column; COLUMNS],
    units: i64,
    negative: bool,
    last_time: f64,
}

impl Counter {
    fn settled(units: i64, negative: bool, now: f64) -> Self {
        Self {
            columns: std::array::from_fn(|i| {
                let target = column_target(units, i);
                Column { pos: target as f64, vel: 0., target, pending: None }
            }),
            units,
            negative,
            last_time: now,
        }
    }
}

fn column_target(units: i64, column: usize) -> i64 {
    units / 10_i64.pow(column as u32)
}

fn format_units(units: i64, negative: bool) -> String {
    let integer = units / 100;
    let fraction = units % 100;
    let sign = if negative && units != 0 { "-" } else { "" };
    if fraction == 0 {
        format!("{sign}{integer}")
    } else if fraction % 10 == 0 {
        format!("{sign}{integer}.{}", fraction / 10)
    } else {
        format!("{sign}{integer}.{fraction:02}")
    }
}

fn raw_column(raw: &[char], index: usize, dot: Option<usize>) -> Option<usize> {
    if !raw.get(index)?.is_ascii_digit() {
        return None;
    }
    let integer_end = dot.unwrap_or(raw.len());
    if index < integer_end {
        Some(2 + integer_end - 1 - index)
    } else {
        let fraction = index - dot? - 1;
        (fraction < 2).then_some(1 - fraction)
    }
}

fn spring() -> (f64, f64) {
    let tune = BOUNCE / 100.;
    (0.08 + tune * 0.16, 0.62 + tune * 0.2)
}

fn step_column(col: &mut Column, dt: f64, stiffness: f64, decay: f64) -> bool {
    let target = col.target as f64;
    let gap = target - col.pos;
    if gap.abs() > 24. {
        col.pos += ((gap - gap.signum() * 24.) / 10.).round() * 10.;
    }
    col.vel += (target - col.pos) * stiffness * dt;
    col.vel *= decay.powf(dt);
    col.pos += col.vel * dt;
    if (target - col.pos).abs() < 0.004 && col.vel.abs() < 0.004 {
        col.pos = target;
        col.vel = 0.;
        false
    } else {
        true
    }
}

/// Typing already shows the new number. Don't replay the old one on commit.
pub fn reset_number(ui: &Ui, id: Id, unit: &str) {
    ui.data_mut(|d| d.remove::<Counter>(id.with(("counter", unit))));
}

fn rolling_digit(
    painter: &egui::Painter, pos: egui::Pos2, ch: char, font: &egui::FontId,
    color: egui::Color32, smear: f32, clip: Rect,
) {
    let painter = painter.with_clip_rect(clip);
    if smear <= 0.15 {
        painter.text(pos, egui::Align2::LEFT_TOP, ch, font.clone(), color);
        return;
    }
    let strength = (smear / 3.).clamp(0., 1.);
    let glyph = painter.layout_no_wrap(ch.to_string(), font.clone(), color);
    let draw = |dx: f32, dy: f32, weight: f32| {
        let tint = color.gamma_multiply(weight);
        if tint.a() > 0 {
            painter.galley_with_override_text_color(pos + vec2(dx, dy), glyph.clone(), tint);
        }
    };
    draw(0., 0., 1. - 0.72 * strength);
    for sign in [-1., 1.] {
        draw(sign * smear * 0.12, sign * smear * 0.55, 0.09 * strength);
        draw(sign * smear * 0.18, sign * smear * 1.1, 0.03 * strength);
    }
}

/// Return the space occupied by the target number so labels stay clear of moving digits.
pub fn rolling_number(
    ui: &Ui, id: Id, rect: Rect, align: egui::Align2, value: f64, unit: &str,
    font: &egui::FontId,
) -> Option<Rect> {
    let key = id.with(("counter", unit));
    let now = ui.input(|i| i.time);
    let duration = f64::from(ui.style().animation_time);
    if !value.is_finite() {
        ui.data_mut(|d| d.remove::<Counter>(key));
        return None;
    }
    let units = (value.abs() * 100.).round().min(i64::MAX as f64) as i64;
    let negative = value < 0. && units != 0;
    if duration <= 0. {
        ui.data_mut(|d| d.remove::<Counter>(key));
        return None;
    }

    let raw = format_units(units, negative);
    let raw_chars: Vec<char> = raw.chars().collect();
    let dot = raw_chars.iter().position(|&ch| ch == '.');
    let mut visible = [false; COLUMNS];
    let mut columns = [None; COLUMNS];
    for index in 0..raw_chars.len() {
        if let Some(column) = raw_column(&raw_chars, index, dot)
            && column < COLUMNS
        {
            visible[column] = true;
            columns[index] = Some(column);
        }
    }
    let mut delay = [0.; COLUMNS];
    let mut order = 0usize;
    for column in 0..COLUMNS {
        if visible[column] {
            delay[column] = order as f64 * STAGGER;
            order += 1;
        }
    }

    let Some(mut counter) = ui.data(|d| d.get_temp::<Counter>(key)) else {
        ui.data_mut(|d| d.insert_temp(key, Counter::settled(units, negative, now)));
        return None;
    };

    for column in 0..COLUMNS {
        let col = &mut counter.columns[column];
        if let Some((due, target)) = col.pending
            && due <= now
        {
            col.target = target;
            col.pending = None;
        }
    }

    if counter.units != units || counter.negative != negative {
        for column in 0..COLUMNS {
            let desired = column_target(units, column);
            let col = &mut counter.columns[column];
            if !visible[column] {
                *col = Column { pos: desired as f64, vel: 0., target: desired, pending: None };
                continue;
            }
            if col.target == desired && col.pending.is_none() {
                continue;
            }
            if let Some((due, _)) = col.pending {
                col.pending = (desired != col.target).then_some((due, desired));
            } else {
                let at_rest = (col.pos - col.target as f64).abs() < 0.004
                    && col.vel.abs() < 0.004;
                if at_rest && delay[column] > 0. {
                    col.pending = Some((now + delay[column], desired));
                } else {
                    col.target = desired;
                }
            }
        }
        counter.units = units;
        counter.negative = negative;
    }

    let dt = ((now - counter.last_time) * 60.).clamp(0., 2.5);
    counter.last_time = now;
    let (stiffness, decay) = spring();
    let mut busy = false;
    for column in 0..COLUMNS {
        if !visible[column] {
            continue;
        }
        let col = &mut counter.columns[column];
        if col.pending.is_some() {
            busy = true;
        }
        if step_column(col, dt, stiffness, decay) {
            busy = true;
        }
    }

    if !busy {
        ui.data_mut(|d| d.insert_temp(key, counter));
        return None;
    }
    ui.data_mut(|d| d.insert_temp(key, counter.clone()));
    ui.ctx().request_repaint();

    let full = format!("{raw}{unit}");
    let painter = ui.painter().with_clip_rect(rect);
    let color = super::theme::numeric(ui);
    let run = painter.layout_no_wrap(full, font.clone(), color);
    let bounds = align.align_size_within_rect(run.size(), rect);
    let glyphs = &run.rows[0].row.glyphs;
    let height = bounds.height();
    let max_digit_width = ('0'..='9')
        .map(|ch| painter.layout_no_wrap(ch.to_string(), font.clone(), color).size().x)
        .fold(0., f32::max);
    for (index, glyph) in glyphs.iter().enumerate() {
        let next_x = glyphs.get(index + 1).map_or(bounds.width(), |next| next.pos.x);
        let cell_x = bounds.left() + glyph.pos.x;
        let cell_width = (next_x - glyph.pos.x).max(1.);
        let column = if index < raw_chars.len() {
            columns[index]
        } else {
            None
        };
        let Some(column) = column else {
            painter.text(pos2(cell_x, bounds.top()), egui::Align2::LEFT_TOP,
                glyph.chr, font.clone(), color);
            continue;
        };
        let col = counter.columns[column];
        let smear = (col.vel.abs() as f32 * 2.4).min(3.) * (BLUR as f32 / 50.);
        let m = col.pos.rem_euclid(10.) as f32;
        let base = m.floor();
        let fraction = m - base;
        let first = (base as i32).rem_euclid(10);
        let second = (first + 1) % 10;
        let clip_width = cell_width.max(max_digit_width) + 2.;
        let clip = Rect::from_center_size(
            pos2(cell_x + cell_width / 2., bounds.center().y),
            vec2(clip_width, height),
        ).intersect(rect);
        let width_of = |ch: char| {
            painter.layout_no_wrap(ch.to_string(), font.clone(), color).size().x
        };
        let draw_digit = |digit: i32, top: f32| {
            let ch = char::from_digit(digit as u32, 10).unwrap();
            let width = width_of(ch);
            let x = if fraction < 0.001 && digit == first && ch == glyph.chr {
                cell_x
            } else {
                cell_x + (cell_width - width) / 2.
            };
            rolling_digit(&painter, pos2(x, bounds.top() + top * height),
                ch, font, color, smear, clip);
        };
        draw_digit(first, -fraction);
        if fraction > 0.001 {
            draw_digit(second, 1. - fraction);
        }
    }
    Some(bounds)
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

/// Unit marks and trim handles are only a few points wide, so they take
/// longer than other transitions. They grow over twice the base duration,
/// slowing as they go, and fold away a little faster. Returns how far they
/// have grown, from 0 to 1.
pub fn unfold(ui: &Ui, id: impl egui::AsId, target: bool) -> f32 {
    let base = ui.style().animation_time;
    let (duration, curve) = if target {
        (base * UNFOLD, easing::cubic_out as fn(f32) -> f32)
    } else {
        (base * FOLD, easing::cubic_in_out as fn(f32) -> f32)
    };
    ease(ui, Id::new(id).with("unfold"), if target { 1. } else { 0. }, duration, curve)
}

/// Ease a scalar from its currently rendered value, including on reversal.
pub fn value(ui: &Ui, id: impl egui::AsId, target: f32) -> f32 {
    ease(ui, Id::new(id).with("value-motion"), target, ui.style().animation_time, easing::cubic_out)
}

fn ease(ui: &Ui, id: Id, target: f32, duration: f32, curve: fn(f32) -> f32) -> f32 {
    let ctx = ui.ctx();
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
    state.value = state.from + (state.to - state.from) * curve(progress);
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

/// Project the painted face about its top edge. Text and icons rotate with
/// their surfaces. Only moving faces need an extra tessellation pass.
pub(super) struct Flip(usize);

impl Flip {
    pub fn begin(ui: &Ui) -> Self {
        Self(ui.ctx().graphics(|g| g.get(ui.layer_id()).map_or(0, |l| l.next_idx().0)))
    }

    pub fn finish(self, ui: &Ui, face: Rect, amount: f32) {
        self.project(ui, face, amount, false);
    }

    pub(super) fn project(self, ui: &Ui, face: Rect, amount: f32, from_bottom: bool) {
        if amount >= 1. || face.height() <= 0. { return; }
        let ctx = ui.ctx();
        let layer = ui.layer_id();
        let viewport = ui.clip_rect();
        let shapes = ctx.graphics_mut(|g| {
            let list = g.entry(layer);
            let mut shapes = Vec::new();
            for i in self.0..list.next_idx().0 {
                list.mutate_shape(egui::layers::ShapeIdx(i), |s| {
                    let shape = std::mem::replace(&mut s.shape, egui::Shape::Noop);
                    if amount <= 0. { return; }
                    // Rotate the full face before applying the viewport. Otherwise
                    // the bottom lane disappears halfway through a flip.
                    let mut clip_rect = s.clip_rect;
                    if clip_rect.bottom() >= viewport.bottom().min(face.top() + amount * face.height()) {
                        clip_rect.max.y = clip_rect.bottom().max(face.bottom());
                    }
                    shapes.push(egui::epaint::ClippedShape { clip_rect, shape });
                });
            }
            shapes
        });
        if amount <= 0. { return; }
        let depth = (1. - amount * amount).sqrt();
        let center = face.intersect(viewport).center().x;
        let project = |p: egui::Pos2| {
            let y = if from_bottom { face.bottom() - p.y } else { p.y - face.top() };
            let t = (y / face.height()).clamp(0., 1.);
            let scale = 1. / (1. + depth * t * 0.075);
            let dy = y * amount * (1. + depth * 0.075) * scale;
            pos2(center + (p.x - center) * scale, if from_bottom { face.bottom() - dy } else { face.top() + dy })
        };
        let primitives = ctx.tessellate(shapes, ctx.pixels_per_point());
        ctx.graphics_mut(|g| {
            let list = g.entry(layer);
            for item in primitives {
                let egui::epaint::Primitive::Mesh(mut mesh) = item.primitive else { continue };
                for v in &mut mesh.vertices {
                    v.pos = project(v.pos);
                    v.color = v.color.gamma_multiply(1. - depth * 0.26);
                }
                let clip = item.clip_rect.intersect(face);
                if !clip.is_positive() { continue; }
                let clip = Rect::from_two_pos(project(clip.min), project(clip.max))
                    .union(Rect::from_two_pos(project(clip.left_bottom()), project(clip.right_top())));
                list.add(viewport.intersect(clip), egui::Shape::mesh(mesh));
            }
        });
    }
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
    animate_settings(ui, id, current, lead, false, draw)
}

pub fn flip_settings<T: Clone + Send + Sync + 'static>(
    ui: &mut Ui, id: Id, current: Option<&mut T>, draw: impl FnOnce(&mut Ui, &mut T),
) {
    animate_settings(ui, id, current, 0., true, draw);
}

fn animate_settings<T: Clone + Send + Sync + 'static>(
    ui: &mut Ui, id: Id, current: Option<&mut T>, lead: f32, flip: bool, draw: impl FnOnce(&mut Ui, &mut T),
) -> f32 {
    let key = id.with("closing-settings");
    let removed = current.is_none();
    let amount = collapse_inner(ui, id, !removed, lead, true, flip, |ui| {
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
    collapse_inner(ui, id, visible, 0., false, false, content);
}

fn collapse_inner(ui: &mut Ui, id: Id, visible: bool, lead: f32, paint_closing: bool, flip: bool, content: impl FnOnce(&mut Ui)) -> f32 {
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
    let face = (flip && transitioning).then(|| Flip::begin(ui));
    if transitioning && !flip {
        let reveal = Rect::from_min_size(top, vec2(width, stored_height * amount));
        child.set_clip_rect(child.clip_rect().intersect(reveal));
    }
    if !visible || amount < 1.0 {
        // Moving targets should not accept input until fully revealed.
        let opacity = child.opacity();
        child.disable();
        child.set_opacity(if flip { opacity } else { opacity * amount });
    }
    content(&mut child);

    let content_height = child.min_size().y;
    // Clip and cursor allocation share one height basis. The new
    // measurement takes effect on the next frame, including in nested collapses.
    let measured_height = if transitioning && !flip { stored_height } else { content_height };
    // Keep trailing spacing outside the measured rect so nested groups count it once.
    let height = measured_height * amount;
    let content_rect = Rect::from_min_size(top, vec2(width, content_height));
    if let Some(face) = face { face.finish(ui, content_rect, amount); }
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
mod tests;
