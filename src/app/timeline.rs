//! Timeline: ruler, clip track (slices), zoom track, mask track and camera
//! layout track.
//! Everything is drawn in playback time; edits are stored in source time.

use egui::{Color32, CornerRadius, Rect, Sense, Stroke, Ui, pos2, vec2};
use std::collections::BTreeMap;

use super::editor::{Editor, Selection, Tab};
use super::icons::Icon;
use super::motion::{self, Flip};
use super::rail;
use super::theme::{self, pal};
use crate::project::model::{LayoutKind, Mask, MaskKind, Zoom, ZoomMode};

const LABEL_H: f32 = theme::CAPTION_LINE_H;
pub(super) const RULER_GAP: f32 = 4.;
const PIN_H: f32 = 12.;
const RULER_TOP_INSET: f32 = PIN_H + 1.;
const DOT_Y: f32 = RULER_TOP_INSET + LABEL_H + 3.;
const RULER_H: f32 = DOT_Y + 4.;
const TRACK_H: f32 = 40.0;
/// Align icons with the panel's content edge and leave the same 16 pt margin
/// between their artwork and the tracks.
const GUTTER: f32 = rail::ICON_SIZE + theme::GROUP_GAP;
const GAP: f32 = theme::DETAIL_GAP;
const EDGE: f32 = 11.;
const GRIP_WIDTH: f32 = 8.;
const PITCH: f32 = TRACK_H + GAP;
const RADIUS: u8 = 3;
/// Row of "data may be visible" warnings above the masks (only when any).
const WARN_H: f32 = 20.0;
const SPEECH_H: f32 = TRACK_H;
const HANDLE_HALF_W: f32 = 7.0;

pub(super) const MASK_ICON: Icon = Icon::EyeSlash;
pub(super) const CAMERA_ICON: Icon = rail::icon(Some(Tab::Camera));

const TRACKS: [(Icon, &str); 4] = [
    (rail::icon(Some(Tab::Background)), "Clip"),
    (rail::icon(Some(Tab::Animation)), "Zoom"),
    (MASK_ICON, "Mask"),
    (CAMERA_ICON, "Camera"),
];

fn track_icon(ui: &Ui, x: f32, y: f32, icon: Icon, name: &str) {
    let center = pos2(x + rail::ICON_SIZE / 2., y);
    let bounds = Rect::from_min_size(pos2(x, y - GUTTER / 2.), vec2(GUTTER, GUTTER));
    let response = ui.interact(bounds, ui.id().with(("timeline-track-icon", name)), Sense::hover());
    icon.paint(ui, center, rail::ICON_SIZE, pal(ui).secondary);
    super::widgets::toolbar_tooltip(ui, &response, name);
}

pub(super) fn fit_scale(width: f32, duration_ms: f64) -> f32 {
    (width - GUTTER).max(1.) * 1000. / duration_ms.max(1.) as f32
}

fn track_fill(ui: &Ui) -> Color32 {
    if ui.visuals().dark_mode { pal(ui).field } else { Color32::from_rgb(230, 230, 233) }
}

fn ruler_time(seconds: u64) -> String {
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

fn pin(painter: &egui::Painter, tip: egui::Pos2, radius: f32, color: Color32) {
    let center = tip - vec2(0., radius * 1.4);
    painter.circle_filled(center, radius, color);
    painter.add(egui::Shape::convex_polygon(vec![
        center + vec2(-radius * 0.71, radius * 0.7),
        center + vec2(radius * 0.71, radius * 0.7),
        tip,
    ], color, Stroke::NONE));
}

fn paint_playhead(painter: &egui::Painter, tracks: Rect, x: f32, radius: f32, stroke: Stroke) {
    let tip = pos2(x, tracks.top() + PIN_H);
    painter.vline(x, tip.y..=tracks.bottom() - 1.0, stroke);
    pin(painter, tip, radius, stroke.color);
}

fn cut_marker(ui: &Ui, tip: egui::Pos2, gap_ms: f64) {
    let radius = if gap_ms > 0. { 13. } else { 9. };
    pin(ui.painter(), tip, radius, theme::accent());
    let center = tip - vec2(0., radius * 1.4);
    if gap_ms > 0. {
        let label = if gap_ms < 100. { "<0.1s".into() }
            else if gap_ms < 10000. && gap_ms.round() % 1000. != 0. { format!("{:.1}s", gap_ms / 1000.) }
            else if gap_ms < 60000. { format!("{:.0}s", gap_ms / 1000.) }
            else { format!("{:.0}m", gap_ms / 60000.) };
        ui.painter().text(center - vec2(0., 5.), egui::Align2::CENTER_CENTER, label, theme::TypeRole::Micro.font(), theme::ON_YELLOW);
        Icon::Scissors.paint(ui, center + vec2(0., 5.), 11., theme::ON_YELLOW);
    } else {
        Icon::Scissors.paint(ui, center, 12., theme::ON_YELLOW);
    }
}

/// Ranges where content under a mask moved, in playback ms (cut parts
/// don't show).
fn warnings(ed: &Editor) -> Vec<(crate::exposure::Exposure, f64, f64)> {
    let map = &ed.preview.scene.map;
    ed.mask_watch
        .found
        .iter()
        .map(|e| (*e, map.to_playback_nearest(e.start), map.to_playback_nearest(e.end)))
        .filter(|(_, a, b)| b - a >= 1.0)
        .collect()
}

pub(super) fn panel_height(inset: f32, rows: Rows) -> f32 {
    let tools = theme::CONTROL_H + 2. * inset + RULER_GAP;
    let scrollbar = 6.;
    tools + rows.height() + theme::DETAIL_GAP + scrollbar
}

#[derive(Clone, Copy)]
pub(super) struct Rows {
    tracks: [f32; 4],
    warnings: f32,
    speech: f32,
    voice: f32,
}

impl Rows {
    pub fn new(ui: Option<&Ui>, ed: &Editor) -> Self {
        let tl = &ed.project.timeline;
        let amount = |name: &str, visible| match ui {
            Some(ui) => motion::toggle(ui, ("timeline-row", &ed.package.root, name), visible),
            None => if visible { 1. } else { 0. },
        };
        Self {
            tracks: [
                1.,
                amount("zoom", !tl.zooms.is_empty()),
                amount("mask", !tl.masks.is_empty()),
                amount("layout", ed.rec.meta.camera.is_some() && !tl.layouts.is_empty()),
            ],
            warnings: if warnings(ed).is_empty() { 0. } else { WARN_H + GAP },
            speech: amount("speech", !tl.speech.is_empty()),
            voice: amount("voice", !tl.voiceovers.is_empty()),
        }
    }

    fn top(self, index: usize) -> f32 {
        RULER_H + 2. + (self.speech + self.tracks[..index].iter().sum::<f32>()) * PITCH
            + if index >= 2 { self.warnings } else { 0. }
    }

    fn height(self) -> f32 { self.top(4) + self.voice * PITCH + 2. }

    fn track(self, kind: Selection) -> (f32, f32) {
        let index = match kind {
            Selection::Slice(_) | Selection::None => 0,
            Selection::Zoom(_) => 1,
            Selection::Mask(_) => 2,
            Selection::Layout(_) => 3,
            Selection::VoiceOver(_) => return (self.top(4), self.voice),
        };
        (self.top(index), self.tracks[index])
    }
}

/// Height reserved for warnings, speech cuts and narration.
pub fn extra_height(ed: &Editor) -> f32 {
    let rows = Rows::new(None, ed);
    rows.warnings + (rows.speech + rows.voice) * PITCH
}

#[derive(Clone, Copy)]
enum Drag {
    SliceEdge { id: u64, left: bool, scale: f32, grab_x: f32, edge: f64, width: f32 },
    Effect { kind: Selection, part: Part, grab_pb: f64, orig: (f64, f64) },
    VoiceOver { id: u64, grab_pb: f64, orig_pb: f64 },
    Playhead,
}

#[derive(Clone, Copy, PartialEq)]
enum Part {
    Body,
    Left,
    Right,
}

fn hit_part(r: Rect, x: f32) -> Part {
    let left = (x - r.left()).abs();
    let right = (x - r.right()).abs();
    if left.min(right) >= EDGE.min((r.width() * 0.3).max(3.)) { Part::Body }
    else if left <= right { Part::Left }
    else { Part::Right }
}

impl Drag {
    fn grip(self) -> Option<(Selection, bool)> {
        let (selection, part) = match self {
            Self::SliceEdge { id, left, .. } => return Some((Selection::Slice(id), left)),
            Self::Effect { kind, part, .. } => (kind, part),
            _ => return None,
        };
        (part != Part::Body).then_some((selection, part == Part::Left))
    }
}

/// Measure edge movement on the ruler before converting back to source time.
/// The cursor and the edge can be on opposite sides of a cut or speed change.
fn dragged_range(
    map: &crate::engine::timemap::TimeMap, part: Part, orig: (f64, f64),
    grab: f64, pointer: f64, minimum: f64, duration: f64,
) -> (f64, f64) {
    if grab == pointer { return orig; }
    let source = |pb: f64| map.to_source(pb.clamp(0., map.duration()));
    let edge = |time| source(map.to_playback_nearest(time) + (pointer - grab));
    let len = orig.1 - orig.0;
    // Allow a short existing segment to grow without jumping to the minimum.
    let minimum = minimum.min(len);
    match part {
        Part::Body => {
            let start = (orig.0 + (source(pointer) - source(grab))).clamp(0., (duration - len).max(0.));
            (start, start + len)
        }
        Part::Left => (clamp_or(edge(orig.0), 0., orig.1 - minimum, orig.0), orig.1),
        Part::Right => (orig.0, clamp_or(edge(orig.1), orig.0 + minimum, duration, orig.1)),
    }
}

fn speech_chip_rect(row: Rect, left: f32, width: f32) -> Rect {
    Rect::from_min_size(pos2(left, row.top() + 1.0), vec2(width, row.height() - 2.0))
}

fn colors(kind: Selection, dark: bool) -> Option<(u32, u32, u32)> {
    Some(match (kind, dark) {
        (Selection::Slice(_), true) => (0x594526, 0xf1bb56, 0xfde4ac),
        (Selection::Slice(_), false) => (0xfff0cb, 0xa76b10, 0x65440e),
        (Selection::Zoom(_), true) => (0x453560, 0xb793ff, 0xe7daff),
        (Selection::Zoom(_), false) => (0xe6ddf9, 0x7b53c2, 0x493477),
        (Selection::Mask(_), true) => (0x573047, 0xff92c8, 0xffdeed),
        (Selection::Mask(_), false) => (0xfce0ed, 0xaf356f, 0x702346),
        (Selection::Layout(_), true) => (0x244b41, 0x76d9b5, 0xd2ffec),
        (Selection::Layout(_), false) => (0xd6f4e8, 0x238261, 0x19513d),
        (Selection::VoiceOver(_), true) => (0x263e60, 0x85baff, 0xd2e7ff),
        (Selection::VoiceOver(_), false) => (0xdbeafe, 0x3476bc, 0x204875),
        (Selection::None, _) => return None,
    })
}

/// A block as last painted, kept so a removed item can fold away in place.
#[derive(Clone)]
struct Painted {
    kind: Selection,
    rect: Rect,
    track_top: f32,
    label: String,
    disabled: bool,
}

fn block_key(root: &std::path::Path, kind: Selection) -> egui::Id {
    let (track, id) = match kind {
        Selection::Slice(id) => ("slice", id),
        Selection::Zoom(id) => ("zoom", id),
        Selection::Mask(id) => ("mask", id),
        Selection::Layout(id) => ("layout", id),
        Selection::VoiceOver(id) => ("voice", id),
        Selection::None => ("none", 0),
    };
    egui::Id::new(("timeline-block", root, track, id))
}

/// Fold a block toward its track's center line.
fn fold(r: Rect, amount: f32) -> Rect {
    Rect::from_center_size(r.center(), vec2(r.width(), r.height() * amount))
}

/// Move only the painted edges. The edit and the playhead stay on the cut.
fn split_gap(ui: &Ui, ed: &mut Editor) -> Option<(u64, u64, f32)> {
    let key = ui.id().with(("split", &ed.package.root));
    let now = ui.input(|i| i.time);
    let duration = ui.style().animation_time as f64 * 1.75;
    let pair = ed.split_pair.take();
    let state = ui.data_mut(|d| {
        if let Some((left, right)) = pair { d.insert_temp(key, (left, right, now)); }
        d.get_temp::<(u64, u64, f64)>(key)
    });
    let (left, right, start) = state?;
    if now - start >= duration || duration <= 0. || ui.input(|i| i.pointer.primary_down()) {
        ui.data_mut(|d| d.remove::<(u64, u64, f64)>(key));
        return None;
    }
    ui.ctx().request_repaint();
    let t = ((now - start) / duration) as f32;
    Some((left, right, 40. * t * (1. - t).powi(2)))
}

/// Blocks painted this frame. New blocks unfold and removed ones fold away.
struct Blocks {
    root: std::path::PathBuf,
    /// The previous frame's blocks in this project, or none on the first frame.
    known: Option<BTreeMap<Selection, Painted>>,
    current: BTreeMap<Selection, Painted>,
    origin: egui::Pos2,
    list: egui::Id,
    split: Option<(u64, u64, f32)>,
    rows: Option<Rows>,
}

impl Blocks {
    fn begin(ui: &Ui, root: std::path::PathBuf, origin: egui::Pos2) -> Self {
        let list = ui.id().with("timeline-blocks");
        let (previous_root, previous) = ui.ctx().data_mut(|d| d.remove_temp::<(std::path::PathBuf, BTreeMap<Selection, Painted>)>(list))
            .unwrap_or_default();
        Self { known: (previous_root == root).then_some(previous), root, list, origin, current: BTreeMap::new(), split: None, rows: None }
    }

    fn paint(&mut self, ui: &Ui, r: Rect, kind: Selection, selected: bool, disabled: bool, label: &str) {
        let id = block_key(&self.root, kind);
        let mut r = r;
        if let (Some((left, right, gap)), Selection::Slice(slice)) = (self.split, kind) {
            let inset = gap.min((r.width() * 0.3).max(0.));
            if slice == left { r.max.x -= inset; }
            if slice == right { r.min.x += inset; }
        }
        if self.known.as_mut().is_some_and(|known| known.remove(&kind).is_none())
            && !matches!(kind, Selection::Slice(_))
        {
            super::motion::insert(ui, id);
        }
        let (track_top, reveal) = self.rows.map_or((0., 1.), |rows| rows.track(kind));
        let amount = motion::toggle(ui, id, true);
        let amount = if reveal < 1. { 1. } else { amount };
        self.current.insert(kind, Painted {
            kind, rect: r.translate(-self.origin.to_vec2()), label: label.to_owned(), disabled, track_top,
        });
        let Some(colors) = colors(kind, ui.visuals().dark_mode) else { return };
        let r = fold(r, amount);
        if !r.is_positive() || (reveal == 1. && !ui.is_rect_visible(r)) { return; }
        paint_block(ui, r, colors, selected, disabled, label, amount);
    }

    fn handles(&self, ui: &Ui, hovered: Option<Selection>) -> Option<(Rect, f32)> {
        let key = self.list.with(("hovered-segment", &self.root));
        let hovered = hovered.filter(|s| !matches!(s, Selection::VoiceOver(_) | Selection::None));
        let kind = ui.data_mut(|d| {
            if let Some(s) = hovered { d.insert_temp(key, s); }
            d.get_temp::<Selection>(key)
        });
        let amount = motion::value(ui, key, if hovered.is_some() { 1. } else { 0. });
        let rect = self.current.get(&kind?)?.rect.translate(self.origin.to_vec2());
        (amount > 0.).then_some((rect, amount))
    }

    /// Fold away the blocks that left the timeline since the previous frame.
    fn finish(mut self, ui: &Ui, grip: Option<(Selection, bool)>) -> Option<(Rect, bool)> {
        let active = grip.and_then(|(kind, left)| self.current.get(&kind)
            .map(|b| (b.rect.translate(self.origin.to_vec2()), left)));
        if let Some(known) = self.known {
            for old in known.into_values() {
                let amount = super::motion::toggle(ui, block_key(&self.root, old.kind), false);
                if amount <= 0.0 { continue; }
                let (top, reveal) = self.rows.map_or((0., 1.), |rows| rows.track(old.kind));
                let r = old.rect.translate(self.origin.to_vec2() + vec2(0., top - old.track_top));
                if r.is_positive() && (reveal < 1. || ui.is_rect_visible(r))
                    && let Some(colors) = colors(old.kind, ui.visuals().dark_mode)
                {
                    if reveal < 1. {
                        let face = Flip::begin(ui);
                        paint_block(ui, r, colors, false, old.disabled, &old.label, 1.);
                        let row = Rect::from_min_size(pos2(ui.clip_rect().left(), self.origin.y + top), vec2(ui.clip_rect().width(), TRACK_H));
                        face.finish(ui, row, reveal);
                    } else {
                        paint_block(ui, fold(r, amount), colors, false, old.disabled, &old.label, amount);
                    }
                }
                self.current.insert(old.kind, old);
            }
        }
        ui.ctx().data_mut(|d| d.insert_temp(self.list, (self.root, self.current)));
        active
    }
}

fn paint_block(ui: &Ui, r: Rect, (fill, stripe, ink): (u32, u32, u32), selected: bool, disabled: bool, label: &str, amount: f32) {
    let p = pal(ui);
    let rgb = |v: u32| Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8);
    let mut painter = ui.painter().clone();
    painter.multiply_opacity(amount);
    let background = if disabled { p.control } else { rgb(fill) };
    painter.rect_filled(r, RADIUS, background);
    if selected {
        painter.rect_stroke(r, RADIUS, Stroke::new(2., p.accent_line), egui::StrokeKind::Inside);
    }
    // Horizontal scrolling changes the label origin. Its vertical center stays
    // on the full lane until the entire row is projected into the viewport.
    let mut visible = r;
    visible.min.x = visible.left().max(ui.clip_rect().left());
    visible.max.x = visible.right().min(ui.clip_rect().right());
    if visible.width() >= 18. {
        let bar = Rect::from_center_size(visible.left_center() + vec2(10., 0.), vec2(3., (r.height()-4.).clamp(1.,16.)));
        painter.rect_filled(bar, 1.5, if disabled { p.tertiary } else { rgb(stripe) });
    }
    if visible.width() >= 44. && r.height() >= theme::CAPTION_LINE_H {
        let clip = visible.shrink2(vec2(5., 0.));
        let text = painter.with_clip_rect(clip).text(visible.left_center() + vec2(24., 0.),
            egui::Align2::LEFT_CENTER, label, egui::FontId::proportional(12.), if disabled { p.secondary } else { rgb(ink) });
        if text.right() > clip.right() {
            let mut fade = clip.shrink2(vec2(0., 2.));
            fade.min.x = fade.right() - ((fade.right() - text.left()) * 0.6).min(16.);
            super::widgets::gradient_polygon(&painter,
                [fade.left_top(), fade.right_top(), fade.right_bottom(), fade.left_bottom()],
                Color32::TRANSPARENT, background);
        }
    }
}

/// `v.clamp(lo, hi)`, or `keep` when the range is empty (an item already
/// shorter than the minimum length can't be resized further; `clamp` would
/// panic).
fn clamp_or(v: f64, lo: f64, hi: f64, keep: f64) -> f64 {
    if lo <= hi { v.clamp(lo, hi) } else { keep }
}

/// Narration plays at normal speed in the edited timeline, so drag in playback
/// space and only convert the final start back to the source clock.
fn move_voiceover(
    map: &crate::engine::timemap::TimeMap,
    voice: &mut crate::project::model::VoiceOver,
    grab_pb: f64,
    orig_pb: f64,
    pointer_pb: f64,
) {
    let pointer_pb = pointer_pb.clamp(0.0, map.duration());
    let grab_pb = grab_pb.clamp(0.0, map.duration());
    let start_pb = (orig_pb + pointer_pb - grab_pb).clamp(0.0, (map.duration() - voice.playback_ms()).max(0.0));
    voice.start = map.to_source(start_pb);
}

/// Greedy lane assignment so overlapping ranges don't cover each other.
fn lanes(ranges: &[(f64, f64)]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..ranges.len()).collect();
    order.sort_by(|&a, &b| ranges[a].0.total_cmp(&ranges[b].0));
    let mut ends: Vec<f64> = vec![];
    let mut out = vec![0; ranges.len()];
    for i in order {
        let (s, e) = ranges[i];
        let lane = ends.iter().position(|&end| end <= s).unwrap_or_else(|| {
            ends.push(f64::MIN);
            ends.len() - 1
        });
        ends[lane] = e;
        out[i] = lane;
    }
    out
}

/// The timeline before anything is recorded: the transport and tracks,
/// disabled and empty.
pub fn empty(ui: &mut Ui) {
    let p = pal(ui);
    super::transport::empty(ui);
    super::widgets::gap(ui, theme::ROW_GAP);
    let width = ui.available_width() - 4.0;
    let (rect, _) = ui.allocate_exact_size(vec2(width, RULER_H + PITCH + 4.0), Sense::hover());
    let painter = ui.painter_at(rect);
    let r = Rect::from_min_size(pos2(rect.left()+GUTTER, rect.top() + RULER_H + 2.), vec2(width-GUTTER, TRACK_H));
    painter.rect_filled(r, RADIUS, track_fill(ui));
    track_icon(ui, rect.left(), r.center().y, TRACKS[0].0, TRACKS[0].1);
    painter.text(r.center(), egui::Align2::CENTER_CENTER, "Your recording opens here when you stop", theme::TypeRole::Body.font(), p.secondary);
}

pub fn ui(ui: &mut Ui, ed: &mut Editor) {
    let rows = Rows::new(Some(ui), ed);
    draw(ui, ed, rows);
}

pub(super) fn draw(ui: &mut Ui, ed: &mut Editor, rows: Rows) {
    let p = pal(ui);
    let has_cam = ed.rec.meta.camera.is_some();
    let warns = warnings(ed);
    let height = rows.height();
    let dur = ed.duration().max(1.0);
    let mut area = ui.available_rect_before_wrap();
    let left = area.left();
    let top = area.top();
    let drag_id = ui.id().with(("timeline-drag", &ed.package.root));
    let mut drag: Option<Drag> = ui.data(|d| d.get_temp(drag_id));
    // Trimming changes duration. Hold the ruler steady until the pointer is released.
    let scale = match drag {
        Some(Drag::SliceEdge { scale, .. }) => scale,
        _ if ed.px_per_sec > 0. => ed.px_per_sec,
        _ => fit_scale(area.width(), dur),
    };
    area.min.x += GUTTER;
    let mut width = (dur as f32 / 1000.0 * scale).max(area.width());
    if let Some(Drag::SliceEdge { width: initial, .. }) = drag {
        width = width.max(initial);
    }
    let icon_at = |y, amount, icon: Icon, name| {
        if amount <= 0. { return; }
        if amount >= 1. {
            track_icon(ui, left, top + y + TRACK_H / 2., icon, name);
            return;
        }
        let face = Flip::begin(ui);
        icon.paint(ui, pos2(left + rail::ICON_SIZE / 2., top + y + TRACK_H / 2.), rail::ICON_SIZE, p.secondary);
        face.finish(ui, Rect::from_min_size(pos2(left, top + y), vec2(GUTTER, TRACK_H)), amount);
    };
    for (i, (icon, name)) in TRACKS.into_iter().enumerate() {
        icon_at(rows.top(i), rows.tracks[i], icon, name);
    }
    icon_at(RULER_H + 2., rows.speech, rail::icon(Some(Tab::Transcript)), "Speech");
    icon_at(rows.top(4), rows.voice, rail::icon(Some(Tab::Audio)), "Voice-over");
    let panel_clip = ui.clip_rect();
    let mut tracks_ui = ui.new_child(egui::UiBuilder::new().max_rect(area));
    tracks_ui.set_clip_rect(area.intersect(panel_clip));
    let scroll = egui::ScrollArea::horizontal().id_salt("timeline-scroll").auto_shrink(false);
    let surface = pal(&tracks_ui).inspector;
    super::widgets::scroll_with_fades_on(&mut tracks_ui, scroll, true, surface, |ui, view| {
        let (rect, bg) = ui.allocate_exact_size(vec2(width, height), Sense::click_and_drag());
        let mut blocks = Blocks::begin(ui, ed.package.root.clone(), rect.min);
        blocks.rows = Some(rows);
        blocks.split = split_gap(ui, ed);
        let px_per_ms = scale / 1000.0;
        let x_of = |pb: f64| rect.left() + pb as f32 * px_per_ms;
        let pb_of = |x: f32| ((x - rect.left()) / px_per_ms) as f64;
        let painter = ui.painter_at(rect);
        let pointer = ui.input(|i| i.pointer.interact_pos());
        // Update before measuring and painting so the grip follows this frame's pointer.
        let ongoing = drag.is_some();
        if let (Some(d), Some(pos)) = (drag, pointer)
            && (bg.dragged() || bg.drag_stopped())
        {
            apply_drag(ed, d, pos.x, pb_of(pos.x), px_per_ms);
        }
        let mut map = ed.preview.scene.map.clone();
        // Leave space for the trimmed head until release, across all tracks.
        // Extending into a gap instead pushes the later material to the right.
        if let Some(Drag::SliceEdge { id, left: true, edge, .. }) = drag {
            let mut shift = 0.;
            for link in &mut map.links {
                if ed.project.timeline.slices.get(link.slice).is_some_and(|s| s.id == id) {
                    shift = ((link.src_start - edge) / link.speed).max(0.);
                }
                link.pb_start += shift;
                link.pb_end += shift;
            }
        }

        // Ruler.
        let ruler = Rect::from_min_size(rect.min, vec2(width, RULER_H));
        let mut cuts = Vec::new();
        let mut restore = None;
        let mut last_cut = f32::NEG_INFINITY;
        for pair in map.links.windows(2) {
            let x = x_of(pair[1].pb_start);
            if x >= rect.left() + 13. && x <= rect.right() - 13. && x - last_cut >= 28. {
                // Off-screen cuts must not suppress a nearby visible marker.
                if x + 13. >= painter.clip_rect().left() && x - 13. <= painter.clip_rect().right() {
                    let tip = pos2(x, ruler.bottom() + 1.);
                    let gap = pair[1].src_start - pair[0].src_end;
                    cuts.push((tip, gap));
                    let side = if gap > 0. { 26. } else { 18. };
                    let target = Rect::from_center_size(tip - vec2(0., side * 0.6), vec2(side, side * 1.2));
                    let index = pair[1].slice;
                    if pair[0].slice.checked_add(1) == Some(index) {
                        let response = ui.interact(target, ui.id().with(("restore-cut", index)), Sense::click())
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .on_hover_text(if gap > 0. { "Restore cut" } else { "Join clips with matching settings" });
                        if response.clicked() {
                            restore = Some(index);
                        }
                    }
                    last_cut = x;
                }
            }
        }
        let step = [1., 2., 5., 10., 15., 30., 60., 120., 300., 600., 1800., 3600.]
            .into_iter().find(|s| *s * scale >= 80.).unwrap_or_else(|| (80. / scale).ceil());
        let first = (view.left() / (step * scale)).floor().max(0.) as usize;
        let last = (view.right().min(width) / (step * scale)).ceil() as usize;
        let mut label_end = f32::NEG_INFINITY;
        for i in first..=last {
            let seconds = i as u64 * step as u64;
            let t = seconds as f64 * 1000.;
            if t > dur + 0.01 { break; }
            let x = x_of(t);
            let label = painter.layout_no_wrap(ruler_time(seconds), theme::TypeRole::SmallLabel.font(), p.secondary);
            let lx = (x-label.size().x/2.).min(ruler.right()-label.size().x).max(ruler.left());
            let bounds = Rect::from_min_size(pos2(lx, ruler.top() + RULER_TOP_INSET), label.size());
            if lx >= label_end && !cuts.iter().any(|(tip, _)| bounds.expand(16.).x_range().contains(tip.x)) {
                painter.circle_filled(pos2(x, ruler.top() + DOT_Y), 2., p.tertiary);
                label_end = lx + label.size().x + GAP;
                painter.galley(pos2(lx, ruler.top()+RULER_TOP_INSET), label, p.secondary);
            }
        }

        let track = |i: usize| {
            Rect::from_min_size(pos2(rect.left(), rect.top() + rows.top(i)), vec2(width, TRACK_H))
        };
        let clip_row = track(0);
        let zoom_row = track(1);
        let mask_row = track(2);
        let layout_row = track(3);
        let track_bg = track_fill(ui);
        painter.rect_filled(clip_row, RADIUS, track_bg);

        let hit_pos = if bg.drag_started() { ui.input(|i| i.pointer.press_origin()).or(pointer) } else { pointer };
        // Adjacent grips overlap at a cut. Prefer the block closest to the press.
        let mut nearest = f32::INFINITY;
        let mut hits = |r: Rect, pos: egui::Pos2, pad_y| {
            let distance = r.distance_to_pos(pos);
            if distance >= nearest || !r.expand2(vec2(6., pad_y)).contains(pos) {
                return false;
            }
            nearest = distance;
            true
        };
        let mut hover_cursor = None;
        let mut hit = None;
        let mut speech_action = None;
        if rows.speech > 0.0 {
            use super::speech::Action;
            let face = Flip::begin(ui);
            let row = Rect::from_min_size(pos2(rect.left(), ruler.bottom()+2.), vec2(width, SPEECH_H));
            painter.rect_filled(row, RADIUS, track_bg);
            let tl = &ed.project.timeline;
            let mut marks: Vec<_> = tl.speech.iter().enumerate().map(|(i,m)|
                (i, m, x_of(m.playback(tl, &map)))
            ).collect();
            marks.sort_by(|a,b|a.2.total_cmp(&b.2));
            for (k, &(i, mark, x)) in marks.iter().enumerate() {
                let next = marks.get(k+1).map_or(rect.right(), |m| m.2);
                let w = (next - x - 5.).clamp(21., 116.);
                let left = (x-1.).clamp(rect.left(), (rect.right()-w).max(rect.left()));
                let r = speech_chip_rect(row, left, w);
                let target = if rows.speech == 1. { r.intersect(row) } else { Rect::NOTHING };
                let resp = ui.interact(target,ui.id().with(("speech-cut",i)),Sense::click())
                    .on_hover_text(format!("{} · {:.2} s\nClick to restore · Right-click to listen",mark.words,mark.saved_ms(tl)/1000.));
                let active = ed.speech.focus == Some(i) || resp.hovered();
                let color = theme::accent();
                if rows.speech == 1. {
                    painter.line_segment([pos2(x,row.bottom()), pos2(x,clip_row.bottom())], Stroke::new(2.,p.accent_line));
                }
                let chips = painter.with_clip_rect(row);
                chips.rect_filled(r,RADIUS,if active {color} else {color.gamma_multiply(0.25)});
                let ink = if active {theme::ON_YELLOW} else {p.text};
                chips.text(pos2(r.left()+10.,r.center().y),egui::Align2::CENTER_CENTER,format!("{}",i+1),theme::TypeRole::Caption.font(),ink);
                if w >= 45. {
                    let label = mark.words.split_whitespace().next().unwrap_or("");
                    let suffix = if mark.words.contains(' ') { "…" } else { "" };
                    chips.with_clip_rect(r.shrink(3.)).text(pos2(r.left()+22.,r.center().y), egui::Align2::LEFT_CENTER,
                        format!("{label}{suffix}  −{:.1}s",mark.saved_ms(tl)/1000.),theme::TypeRole::Caption.font(),ink);
                }
                if resp.hovered() { hover_cursor = Some(egui::CursorIcon::PointingHand); }
                if resp.clicked() { speech_action = Some(Action::Restore(i)); }
                if resp.secondary_clicked() { speech_action = Some(Action::Listen(i)); }
            }
            face.finish(ui, row, rows.speech);
        }

        // Clip track: one block per kept slice.
        for l in &map.links {
            let slice = ed.project.timeline.slices.get(l.slice).copied();
            let id = slice.map_or(0, |s| s.id);
            let r = Rect::from_min_max(pos2(x_of(l.pb_start) + 1.0, clip_row.top()), pos2(x_of(l.pb_end) - 1.0, clip_row.bottom()));
            let selected = ed.selection == Selection::Slice(id);
            let mut label = format!("Screen  ·  {:.1} s", (l.pb_end-l.pb_start)/1000.);
            if (l.speed - 1.0).abs() > 1e-3 {
                label = format!("{}×  ·  {label}", l.speed);
            }
            if slice.is_some_and(|s| s.hide_cursor) {
                label.push_str(" · cursor hidden");
            }
            blocks.paint(ui, r, Selection::Slice(id), selected, false, &label);
            if let Some(pos) = hit_pos
                && let Some(slice) = slice
                && hits(r, pos, 2.)
            {
                let part = hit_part(r, pos.x);
                let near_l = part == Part::Left;
                hit = Some((Selection::Slice(id), (part != Part::Body).then_some(Drag::SliceEdge {
                    id, left: near_l, scale, grab_x: pos.x, edge: if near_l { slice.start } else { slice.end }, width,
                })));
            }
        }

        if rows.voice > 0. {
            let face = Flip::begin(ui);
            let row = track(4);
            painter.rect_filled(row, RADIUS, track_bg);
            let voiceovers = ed.project.timeline.voiceovers.clone();
            let ranges: Vec<_> = voiceovers.iter().map(|vo| {
                let start = map.to_playback_nearest(vo.start);
                (start, (start + vo.playback_ms()).min(map.duration()))
            }).collect();
            let slots = lanes(&ranges);
            let lane_h = row.height() / (slots.iter().max().copied().unwrap_or(0) + 1) as f32;
            for (index, (vo, ((a, b), lane))) in voiceovers.iter().zip(ranges.into_iter().zip(slots)).enumerate() {
                if b <= a { continue; }
                let top = row.top() + lane as f32 * lane_h;
                let r = Rect::from_min_max(pos2(x_of(a) + 1., top), pos2(x_of(b) - 1., top + lane_h));
                let selected = ed.selection == Selection::VoiceOver(vo.id);
                let label = format!("Take {}  ·  {:.1} s", index + 1, (b - a) / 1000.);
                blocks.paint(ui, r, Selection::VoiceOver(vo.id), selected, false, &label);
                if let Some(pos) = hit_pos
                    && rows.voice == 1.
                    && r.expand2(vec2(2., 0.5)).contains(pos)
                {
                    hit = Some((Selection::VoiceOver(vo.id), Some(Drag::VoiceOver {
                        id: vo.id,
                        grab_pb: pb_of(pos.x),
                        orig_pb: map.to_playback_nearest(vo.start),
                    })));
                }
            }
            face.finish(ui, row, rows.voice);
        }

        // Zoom track.
        let face = Flip::begin(ui);
        painter.rect_filled(zoom_row, RADIUS, track_bg);
        let zooms = ed.project.timeline.zooms.clone();
        let zoom_lanes = lanes(&zooms.iter().map(|z| match drag {
            Some(Drag::Effect { kind: Selection::Zoom(id), orig, .. }) if id == z.id => orig,
            _ => (z.start, z.end),
        }).collect::<Vec<_>>());
        let lane_h = zoom_row.height() / zoom_lanes.iter().copied().max().map_or(1, |n| n + 1) as f32;
        for (z, lane) in zooms.iter().zip(zoom_lanes) {
            let (a, b) = (map.to_playback_nearest(z.start), map.to_playback_nearest(z.end));
            if b <= a {
                continue;
            }
            let top = zoom_row.top() + lane as f32 * lane_h;
            let r = Rect::from_min_max(pos2(x_of(a) + 1.0, top), pos2(x_of(b) - 1.0, top + lane_h));
            let selected = ed.selection == Selection::Zoom(z.id);
            let mode = match z.mode {
                ZoomMode::Auto => "Auto",
                ZoomMode::Manual { .. } => "Manual",
                ZoomMode::FollowMouse => "Cursor",
            };
            let scale = format!("{:.2}", z.scale);
            let scale = scale.trim_end_matches('0').trim_end_matches('.');
            let label = if r.width() < 150. { format!("{scale}× {mode}") } else { format!("{mode} zoom  ·  {scale}×") };
            blocks.paint(ui, r, Selection::Zoom(z.id), selected, z.disabled, &label);
            if let Some(pos) = hit_pos
                && rows.tracks[1] == 1.
                && hits(r, pos, 2.)
            {
                let part = hit_part(r, pos.x);
                let kind = Selection::Zoom(z.id);
                hit = Some((kind, Some(Drag::Effect { kind, part, grab_pb: pb_of(pos.x), orig: (z.start, z.end) })));
            }
        }
        face.finish(ui, zoom_row, rows.tracks[1]);
        if rows.tracks[1] == 1. && bg.double_clicked()
            && let Some(pos) = pointer
            && zoom_row.contains(pos)
            && !zooms.iter().any(|z| {
                let (a, b) = (map.to_playback_nearest(z.start), map.to_playback_nearest(z.end));
                pos.x >= x_of(a) && pos.x <= x_of(b)
            })
        {
            let (start, end) = ed.effect_range(pb_of(pos.x), 2500.);
            let scale = ed.project.style.default_zoom;
            let mut new_id = 0;
            ed.edit(|p| {
                let id = p.timeline.new_id();
                new_id = id;
                p.timeline.zooms.push(Zoom { id, start, end, scale, ..Default::default() });
            });
            hit = Some((Selection::Zoom(new_id), None));
        }

        // Mask track: overlapping masks stack in lanes.
        let face = Flip::begin(ui);
        painter.rect_filled(mask_row, RADIUS, track_bg);
        let masks = ed.project.timeline.masks.clone();
        let mask_lanes = lanes(&masks.iter().map(|m| match drag {
            Some(Drag::Effect { kind: Selection::Mask(id), orig, .. }) if id == m.id => orig,
            _ => (m.start, m.end),
        }).collect::<Vec<_>>());
        let lane_count = mask_lanes.iter().copied().max().map_or(1, |n| n + 1) as f32;
        for (m, lane) in masks.iter().zip(&mask_lanes) {
            let (a, b) = (map.to_playback_nearest(m.start), map.to_playback_nearest(m.end));
            if b <= a {
                continue;
            }
            let lane_h = mask_row.height() / lane_count;
            let top = mask_row.top() + *lane as f32 * lane_h;
            let r = Rect::from_min_max(pos2(x_of(a) + 1.0, top + 0.5), pos2(x_of(b) - 1.0, top + lane_h - 0.5));
            let selected = ed.selection == Selection::Mask(m.id);
            let label = match m.kind {
                MaskKind::Blur => "Blur",
                MaskKind::Pixelate => "Pixelate",
                MaskKind::Highlight => "Highlight",
            };
            blocks.paint(ui, r, Selection::Mask(m.id), selected, false, label);
            if let Some(pos) = hit_pos
                && rows.tracks[2] == 1.
                && hits(r, pos, 0.5)
            {
                let part = hit_part(r, pos.x);
                let kind = Selection::Mask(m.id);
                hit = Some((kind, Some(Drag::Effect { kind, part, grab_pb: pb_of(pos.x), orig: (m.start, m.end) })));
            }
        }
        face.finish(ui, mask_row, rows.tracks[2]);
        // "Data may be visible": content under a blur/pixelate mask moved.
        let warn_row = Rect::from_min_size(pos2(rect.left(), mask_row.top() - rows.warnings), vec2(width, WARN_H));
        let mut warning_clicked = None;
        for (i, (e, a, b)) in warns.iter().enumerate() {
            let r = Rect::from_min_max(pos2(x_of(*a) + 1.0, warn_row.top()), pos2((x_of(*b) - 1.0).max(x_of(*a) + 20.0), warn_row.bottom()));
            let resp = ui.interact(r, ui.id().with(("exposure", i)), Sense::click()).on_hover_text(
                "The content under this mask moved here, so what it was hiding may show. Click to cut this part.",
            );
            let amber = Color32::from_rgb(0xff, 0x9f, 0x0a);
            painter.rect_filled(r, CornerRadius::same(5), amber.gamma_multiply(if resp.hovered() { 0.95 } else { 0.75 }));
            let c = pos2(r.left() + 11.0, r.center().y);
            super::icons::Icon::TriangleExclamation.paint(ui, c, 16.0, Color32::WHITE);
            if r.width() >= 128.0 {
                painter.text(pos2(r.left() + 22.0, r.center().y), egui::Align2::LEFT_CENTER, "Data may be visible", theme::TypeRole::SmallLabel.font(), Color32::WHITE);
            }
            if resp.clicked() {
                warning_clicked = Some(*e);
            }
            if resp.hovered() {
                hover_cursor = Some(egui::CursorIcon::PointingHand);
            }
        }
        if let Some(e) = warning_clicked {
            ed.cut_exposure(e);
        }

        // Double-click empty mask track to add a mask there.
        if rows.tracks[2] == 1. && bg.double_clicked()
            && let Some(pos) = pointer
            && mask_row.contains(pos)
            && !masks.iter().any(|m| {
                let (a, b) = (map.to_playback_nearest(m.start), map.to_playback_nearest(m.end));
                pos.x >= x_of(a) && pos.x <= x_of(b)
            })
        {
            let (start, end) = ed.effect_range(pb_of(pos.x), 3000.);
            let mut new_id = 0;
            ed.edit(|p| {
                let id = p.timeline.new_id();
                new_id = id;
                p.timeline.masks.push(Mask { id, start, end, ..Default::default() });
            });
            hit = Some((Selection::Mask(new_id), None));
        }

        // Layout track.
        if has_cam && rows.tracks[3] > 0. {
            let face = Flip::begin(ui);
            painter.rect_filled(layout_row, RADIUS, track_bg);
            let layouts = ed.project.timeline.layouts.clone();
            let layout_lanes = lanes(&layouts.iter().map(|l| match drag {
                Some(Drag::Effect { kind: Selection::Layout(id), orig, .. }) if id == l.id => orig,
                _ => (l.start, l.end),
            }).collect::<Vec<_>>());
            let lane_h = layout_row.height() / layout_lanes.iter().copied().max().map_or(1, |n| n + 1) as f32;
            for (l, lane) in layouts.iter().zip(layout_lanes) {
                let (a, b) = (map.to_playback_nearest(l.start), map.to_playback_nearest(l.end));
                if b <= a {
                    continue;
                }
                let top = layout_row.top() + lane as f32 * lane_h;
                let r = Rect::from_min_max(pos2(x_of(a) + 1.0, top + 0.5), pos2(x_of(b) - 1.0, top + lane_h - 0.5));
                let selected = ed.selection == Selection::Layout(l.id);
                let label = match l.kind {
                    LayoutKind::Both => "Screen + camera",
                    LayoutKind::ScreenOnly => "Screen only",
                    LayoutKind::CameraOnly => "Camera only",
                };
                blocks.paint(ui, r, Selection::Layout(l.id), selected, false, label);
                if let Some(pos) = hit_pos
                    && rows.tracks[3] == 1.
                    && hits(r, pos, 0.5)
                {
                    let part = hit_part(r, pos.x);
                    let kind = Selection::Layout(l.id);
                    hit = Some((kind, Some(Drag::Effect { kind, part, grab_pb: pb_of(pos.x), orig: (l.start, l.end) })));
                }
            }
            face.finish(ui, layout_row, rows.tracks[3]);
        }
        // Seek immediately on press, before egui's drag threshold is reached.
        // Effect bodies and trim handles own their drags.
        let scrub = hit.is_none() || matches!(hit, Some((Selection::Slice(_), None)));
        if scrub && bg.is_pointer_button_down_on() && bg.hovered()
            && ui.input(|i| i.pointer.primary_pressed()) && let Some(pos) = pointer
        {
            ed.seek(pb_of(pos.x));
        }
        if let Some((selection, target)) = hit {
            if bg.hovered() {
                hover_cursor.get_or_insert(egui::CursorIcon::PointingHand);
                if !matches!(selection, Selection::Slice(_) if ed.project.timeline.slices.len() <= 1) {
                    bg.clone().on_hover_text("Click to edit · Right-click to delete");
                }
            }
            if bg.clicked() || bg.secondary_clicked() || bg.drag_started() {
                ed.selection = selection;
                ui.ctx().request_repaint();
            }
            if matches!(selection, Selection::Slice(_)) && target.is_none() {
                if bg.clicked() && let Some(pos) = pointer {
                    ed.seek(pb_of(pos.x));
                }
                if bg.drag_started() {
                    drag = Some(Drag::Playhead);
                }
            } else if bg.drag_started() && drag.is_none() {
                drag = target;
            }
        } else if (bg.clicked() || bg.drag_started()) && drag.is_none() && let Some(pos) = pointer {
            ed.seek(pb_of(pos.x));
            if bg.drag_started() {
                drag = Some(Drag::Playhead);
            } else if !ruler.contains(pos) {
                ed.selection = Selection::None;
            }
        }
        let context_id = egui::Id::new("timeline-context-menu");
        if (bg.secondary_clicked() && hit.is_some())
            || egui::Popup::is_id_open(ui.ctx(), context_id)
        {
            super::widgets::context_menu_with_id(ui, &bg, context_id).show(|ui| {
                super::widgets::menu_contents(ui, super::widgets::CONTEXT_MENU_W);
                if ed.selection == Selection::None || super::inspector::menu_delete_action(ui, ed) {
                    ui.close();
                }
            });
        }

        let target = drag.or_else(|| hit.and_then(|(_, target)| target).filter(|_| bg.hovered()));
        let hovered = target.and_then(Drag::grip).map(|(kind, _)| kind)
            .or_else(|| hit.map(|(kind, _)| kind).filter(|_| bg.hovered() && drag.is_none()));
        let handles = blocks.handles(ui, hovered);
        let active_grip = blocks.finish(ui, target.and_then(Drag::grip));
        if !ongoing && bg.drag_started() && let (Some(d), Some(pos)) = (drag, pointer) {
            apply_drag(ed, d, pos.x, pb_of(pos.x), px_per_ms);
            if !matches!(d, Drag::Playhead) {
                ui.ctx().request_discard("paint the initial drag at the pointer");
            }
        }
        fn apply_drag(ed: &mut Editor, d: Drag, x: f32, pb: f64, px_per_ms: f32) {
            let map = &ed.preview.scene.map;
            let dur_src = ed.rec.meta.duration_ms;
            match d {
                Drag::Playhead => ed.seek(pb),
                Drag::SliceEdge { id, left, grab_x, edge, .. } => {
                    let mut draft = ed.project.clone();
                    let slices = &mut draft.timeline.slices;
                    if let Some(i) = slices.iter().position(|s| s.id == id) {
                        let lo = if i > 0 { slices[i - 1].end } else { 0.0 };
                        let hi = if i + 1 < slices.len() { slices[i + 1].start } else { dur_src };
                        let s = &mut slices[i];
                        let target = edge + (x - grab_x) as f64 / px_per_ms as f64 * s.speed;
                        // A split or speech cut can leave a shorter clip. Let it
                        // grow without forcing a jump to the usual trim minimum.
                        if left {
                            s.start = clamp_or(target, lo, (s.end - 200.0).max(edge), s.start);
                        } else {
                            s.end = clamp_or(target, (s.start + 200.0).min(edge), hi, s.end);
                        }
                    }
                    ed.commit(draft);
                }
                Drag::Effect { kind, part, grab_pb, orig } => {
                    let mut draft = ed.project.clone();
                    let tl = &mut draft.timeline;
                    let range = |min| dragged_range(map, part, orig, grab_pb, pb, min, dur_src);
                    match kind {
                        Selection::Zoom(id) => if let Some(z) = tl.zooms.iter_mut().find(|z| z.id == id) {
                            (z.start, z.end) = range(Zoom::MIN_LEN_MS);
                        },
                        Selection::Mask(id) => if let Some(m) = tl.masks.iter_mut().find(|m| m.id == id) {
                            (m.start, m.end) = range(Mask::MIN_LEN_MS);
                        },
                        Selection::Layout(id) => if let Some(l) = tl.layouts.iter_mut().find(|l| l.id == id) {
                            (l.start, l.end) = range(300.);
                        },
                        _ => return,
                    }
                    ed.commit(draft);
                }
                Drag::VoiceOver { id, grab_pb, orig_pb } => {
                    let mut draft = ed.project.clone();
                    if let Some(v) = draft.timeline.voiceovers.iter_mut().find(|v| v.id == id) {
                        move_voiceover(map, v, grab_pb, orig_pb, pb);
                    }
                    ed.commit(draft);
                }
            }
        }
        if drag.is_some() && !matches!(drag, Some(Drag::Playhead))
            && (bg.drag_stopped() || ui.input(|i| i.pointer.delta() != egui::Vec2::ZERO))
        {
            ui.ctx().request_repaint();
        }
        if bg.drag_stopped() || !ui.input(|i| i.pointer.primary_down()) {
            drag = None;
        }
        ui.data_mut(|d| match drag {
            Some(v) => {
                d.insert_temp(drag_id, v);
            }
            None => {
                d.remove::<Drag>(drag_id);
            }
        });
        if active_grip.is_some() {
            hover_cursor = Some(egui::CursorIcon::ResizeHorizontal);
        }
        if let Some(c) = hover_cursor {
            ui.ctx().set_cursor_icon(c);
        }

        // Playhead.
        let x = x_of(ed.playhead);
        // Let the handle use the panel inset at either end of the timeline.
        let viewport = painter.clip_rect();
        let mut head = painter.clone();
        head.set_clip_rect(viewport.expand2(vec2(HANDLE_HALF_W + 1., 0.)).intersect(panel_clip));
        if bg.hovered() && drag.is_none() && active_grip.is_none()
            && let Some(pos) = ui.input(|i| i.pointer.hover_pos())
            && viewport.contains(pos) && pos.x <= x_of(map.duration()) && (pos.x - x).abs() > 1.
        {
            let hairline = Stroke::new(1. / ui.ctx().pixels_per_point(), p.secondary);
            paint_playhead(&head, rect, pos.x, 4., hairline);
        }
        if viewport.x_range().contains(x) {
            let hovered = bg.hovered() && pointer.is_some_and(|pos| ruler.contains(pos) && (pos.x - x).abs() <= HANDLE_HALF_W);
            if hovered && active_grip.is_none() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
            }
            let active = hovered || matches!(drag, Some(Drag::Playhead));
            paint_playhead(&head, rect, x, if active { 5. } else { 4. }, Stroke::new(1., p.accent_line));
        }
        // Use the playhead's inset so the first and last grips are fully visible.
        let paint_handle = |r: Rect, left, amount: f32, active| {
            let center = if left { r.left_center() } else { r.right_center() };
            if viewport.x_range().contains(center.x) {
                let height = (r.height() - 6.).clamp(3., 26.) * amount;
                let grip = Rect::from_center_size(center, vec2(GRIP_WIDTH * amount, height));
                let color = if active { p.accent_line } else { p.text.gamma_multiply(0.86 * amount) };
                head.rect_filled(grip, 3, color);
                if grip.height() > 6. {
                    let line = if active { theme::ON_YELLOW } else { p.inspector };
                    head.vline(center.x, grip.top() + 3. ..=grip.bottom() - 3., Stroke::new(1., line));
                }
            }
        };
        if let Some((r, amount)) = handles {
            for left in [true, false] {
                if active_grip.is_none_or(|(_, side)| side != left && r.width() > GRIP_WIDTH * 2.) {
                    paint_handle(r, left, amount, false);
                }
            }
        }
        if let Some((r, left)) = active_grip {
            paint_handle(r, left, 1., true);
        }
        // Keep the duration and scissors legible when the playhead crosses a cut.
        for (tip, gap) in cuts {
            cut_marker(ui, tip, gap);
        }
        if let Some(index) = restore {
            ed.edit(|project| {
                crate::engine::cleanup::review::restore_join(&mut project.timeline.slices, index);
            });
        } else if let Some(action)=speech_action { super::speech::perform(ed,action); }
        if ed.is_playing() || ed.speech.scroll_timeline {
            ed.speech.scroll_timeline=false;
            ui.scroll_to_rect(Rect::from_center_size(pos2(x, rect.center().y), vec2(200.0, 10.0)), None);
        }
    });
    ui.advance_cursor_after_rect(tracks_ui.min_rect());
}

#[cfg(test)]
mod tests {
    use super::*;

    fn painted_icon_rect(output: &egui::FullOutput, ctx: &egui::Context, icon: Icon) -> Rect {
        let texture = ctx.data(|data| data.get_temp::<egui::TextureHandle>(
            egui::Id::new(("chunk-icon", icon.slug())),
        )).unwrap_or_else(|| panic!("{} icon was not loaded", icon.slug())).id();
        output.shapes.iter().find_map(|shape| match &shape.shape {
            egui::Shape::Mesh(mesh) if mesh.texture_id == texture => {
                Some(Rect::from_points(&mesh.vertices.iter().map(|vertex| vertex.pos).collect::<Vec<_>>()))
            }
            _ => None,
        }).unwrap_or_else(|| panic!("{} icon was not painted", icon.slug()))
    }

    #[test]
    fn track_icons_are_compact_and_show_names_only_on_hover() {
        use egui::{Event, RawInput};

        let ctx = egui::Context::default();
        theme::apply(&ctx);
        let center = pos2(rail::ICON_SIZE / 2., 80.);
        let mut time = 0.;
        let mut render = |events| {
            time += 0.1;
            crate::app::test_frame(&ctx, RawInput {
                screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(240., 160.))),
                time: Some(time),
                events,
                ..Default::default()
            }, |ui| track_icon(ui, 0., center.y, TRACKS[0].0, TRACKS[0].1))
        };

        let output = render(vec![]);
        assert_eq!(GUTTER, 32.);
        let artwork = painted_icon_rect(&output, &ctx, TRACKS[0].0);
        assert_eq!(artwork, Rect::from_center_size(center, vec2(rail::ICON_SIZE, rail::ICON_SIZE)));
        assert_eq!(artwork.left(), 0., "icon should align with the panel content edge");
        assert_eq!(GUTTER - artwork.right(), theme::GROUP_GAP,
            "icon-to-track space should match the panel's left margin");
        assert!(!output.shapes.iter().any(|shape| matches!(&shape.shape,
            egui::Shape::Text(text) if text.galley.text() == "Clip"
        )), "track name should not be painted beside the icon");

        render(vec![Event::PointerMoved(center)]);
        let output = render(vec![Event::PointerMoved(center)]);
        assert_eq!(output.shapes.iter().filter(|shape| matches!(&shape.shape,
            egui::Shape::Text(text) if text.galley.text() == "Clip"
        )).count(), 1, "hover should show the track name as a tooltip");
    }

    #[test]
    fn fit_reserves_compact_icon_gutter_for_short_and_long_recordings() {
        for seconds in [0.25, 3., 600., 7200.] {
            let scale = fit_scale(916., seconds * 1000.);
            assert!((scale * seconds as f32 + GUTTER - 916.).abs() < 0.01);
        }
    }

    #[test]
    fn ruler_dots_stay_on_ticks_at_both_edges() {
        let dir = std::env::temp_dir().join(format!("glide-ruler-edges-{}", std::process::id()));
        let path = dir.join("Edges.glide");
        crate::synth::write_package(&path, 2., 640, 400).unwrap();
        let mut ed = Editor::open(&path, crate::render::Gpu::headless().unwrap()).unwrap();
        ed.px_per_sec = (720. - GUTTER) / 2.;
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        let output = crate::app::test_frame(&ctx, egui::RawInput {
            screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(720., 360.))),
            ..Default::default()
        }, |panel| ui(panel, &mut ed));
        for x in [GUTTER, 720.] {
            assert!(output.shapes.iter().any(|shape| matches!(&shape.shape,
                egui::Shape::Circle(circle) if circle.radius == 2.0
                    && (circle.center.x - x).abs() < 0.01
                    && (circle.center.y - DOT_Y).abs() < 0.01
            )), "missing ruler dot at tick {x}");
        }
        drop(ed);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn timeline_hover_clip_scrub_and_cut_restore() {
        use egui::{Event, PointerButton, RawInput};
        let dir = std::env::temp_dir().join(format!("glide-scrub-{}", std::process::id()));
        let path = dir.join("Scrub.glide");
        crate::synth::write_package(&path, 2., 640, 400).unwrap();
        let mut ed = Editor::open(&path, crate::render::Gpu::headless().unwrap()).unwrap();
        ed.px_per_sec = 200.;
        ed.seek(1000.);
        ed.split();
        ed.edit(|p| p.timeline.slices[0].end = 750.);
        let cut = ed.project.timeline.clone();
        ed.seek(0.);
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        let frame = |ed: &mut Editor, events| crate::app::test_frame(&ctx, RawInput {
            screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(720., 360.))),
            events, ..Default::default()
        }, |panel| ui(panel, ed));
        let button = |pos, pressed| Event::PointerButton {
            pos, pressed, button: PointerButton::Primary, modifiers: egui::Modifiers::NONE,
        };
        frame(&mut ed, vec![]);
        let clip = pos2(GUTTER + 80., RULER_H + 22.);
        let near = pos2(GUTTER + 8., PIN_H);
        let out = frame(&mut ed, vec![Event::PointerMoved(near)]);
        assert!(out.shapes.iter().any(|s| matches!(&s.shape, egui::Shape::LineSegment { points, .. }
            if points[0] == near && points[1].y > RULER_H)));
        frame(&mut ed, vec![Event::PointerMoved(clip), button(clip, true)]);
        assert!((ed.playhead - 400.).abs() < 0.01);
        frame(&mut ed, vec![button(clip, false)]);
        assert!((ed.playhead - 400.).abs() < 0.01);
        let to = clip + vec2(40., 0.);
        frame(&mut ed, vec![button(clip, true)]);
        frame(&mut ed, vec![Event::PointerMoved(to)]);
        frame(&mut ed, vec![button(to, false)]);
        assert!((ed.playhead - 600.).abs() < 0.01);
        let edge = pos2(GUTTER + 149., clip.y);
        let out = frame(&mut ed, vec![Event::PointerMoved(edge)]);
        assert_eq!(out.platform_output.cursor_icon, egui::CursorIcon::ResizeHorizontal);
        assert!(out.shapes.iter().any(|s| matches!(&s.shape, egui::Shape::Rect(r)
            if r.rect.center() == edge && r.rect.width() == 8. && r.rect.height() == 26.)));
        let pin = pos2(GUTTER + 150., RULER_H - 17.);
        frame(&mut ed, vec![Event::PointerMoved(pin), button(pin, true)]);
        frame(&mut ed, vec![button(pin, false)]);
        assert_eq!(ed.project.timeline.slices.len(), 1);
        assert_eq!(ed.duration(), 2000.);
        ed.undo();
        assert_eq!(ed.project.timeline, cut);
        ed.edit(|p| {
            p.timeline.slices[1].speed = 2.;
            p.timeline.speech.push(crate::project::model::SpeechMark {
                voice_id: None, start: 750., end: 1000., words: "um".into(),
            });
        });
        let speech = ed.project.timeline.clone();
        frame(&mut ed, vec![]);
        let chip = pos2(GUTTER + 165., RULER_H + 20.);
        frame(&mut ed, vec![Event::PointerMoved(chip), button(chip, true)]);
        frame(&mut ed, vec![button(chip, false)]);
        assert_eq!(ed.project.timeline, speech, "a hidden chip intercepted a clip click");
        for _ in 0..15 { frame(&mut ed, vec![]); }
        frame(&mut ed, vec![Event::PointerMoved(chip), button(chip, true)]);
        frame(&mut ed, vec![button(chip, false)]);
        assert!(ed.project.timeline.speech.is_empty());
        assert_eq!(ed.project.timeline.slices[0].end, 1000.);
        assert_eq!(ed.project.timeline.slices[1].speed, 2.);
        ed.undo();
        assert_eq!(ed.project.timeline, speech);
        drop(ed);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn closing_block_follows_scrolled_content() {
        let ctx = egui::Context::default();
        ctx.all_styles_mut(|style| style.animation_time = 0.16);
        let render = |time, scroll: f32, present| {
            crate::app::test_frame(&ctx, egui::RawInput { time: Some(time), ..Default::default() }, |ui| {
                let mut blocks = Blocks::begin(ui, "Test.glide".into(), pos2(-scroll, 0.));
                if present {
                    blocks.paint(ui, Rect::from_min_size(pos2(150., 30.), vec2(100., 40.)),
                        Selection::Zoom(1), false, false, "Zoom");
                }
                blocks.finish(ui, None);
            })
        };
        render(0., 0., true);
        render(0.01, 0., false);
        let out = render(0.08, 60., false);
        assert!(out.shapes.iter().any(|s| matches!(&s.shape, egui::Shape::Rect(r)
            if r.rect.left() == 90. && r.rect.width() == 100. && r.rect.height() < 40.)));
    }

    #[test]
    fn split_separates_the_painted_edges_without_moving_the_edit() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Split.glide");
        crate::synth::write_package(&path, 2., 640, 400).unwrap();
        let mut ed = Editor::open(&path, crate::render::Gpu::headless().unwrap()).unwrap();
        ed.px_per_sec = 200.;
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        let render = |ed: &mut Editor, time, pointer: Option<egui::Pos2>| {
            crate::app::test_frame(&ctx, egui::RawInput {
                screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(720., 360.))),
                time: Some(time),
                events: pointer.into_iter().map(egui::Event::PointerMoved).collect(),
                ..Default::default()
            }, |panel| ui(panel, ed))
        };
        let gap = |out: &egui::FullOutput| {
            let clips: Vec<_> = out.shapes.iter().filter_map(|s| match &s.shape {
                egui::Shape::Rect(r) if r.rect.height() == TRACK_H && (185. ..200.).contains(&r.rect.width()) => Some(r.rect),
                _ => None,
            }).collect();
            assert_eq!(clips.len(), 2);
            clips[1].left() - clips[0].right()
        };
        render(&mut ed, 0., None);
        ed.seek(1000.);
        ed.split();
        let edit = ed.project.timeline.clone();
        assert_eq!(gap(&render(&mut ed, 0.01, None)), 2.);
        assert!(gap(&render(&mut ed, 0.1, None)) > 10.);
        assert_eq!(gap(&render(&mut ed, 0.4, None)), 2.);
        assert_eq!(ed.project.timeline, edit);
        assert_eq!(ed.playhead, 1000.);

        let pos = pos2(GUTTER + 90., RULER_H + 22.);
        let mut handles = |time| render(&mut ed, time, Some(pos)).shapes.iter().filter_map(|s| match &s.shape {
            egui::Shape::Rect(r) if r.rect.center().y == pos.y
                && (r.rect.center().x == GUTTER + 1. || r.rect.center().x == GUTTER + 199.) => Some(r.rect.height()),
            _ => None,
        }).collect::<Vec<_>>();
        assert!(handles(0.41).is_empty());
        let mid = handles(0.47);
        assert_eq!(mid.len(), 2);
        assert!(mid.iter().all(|h| *h > 0. && *h < 26.));
        assert_eq!(handles(0.7), [26., 26.]);
    }

    #[test]
    fn trim_follows_the_pointer_and_stops_when_it_stops() {
        use egui::{Event, PointerButton, RawInput};
        let dir = std::env::temp_dir().join(format!("glide-trim-{}", std::process::id()));
        let path = dir.join("Trim.glide");
        crate::synth::write_package(&path, 2., 640, 400).unwrap();
        let mut ed = Editor::open(&path, crate::render::Gpu::headless().unwrap()).unwrap();
        ed.px_per_sec = 100.;
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        let frame = |ed: &mut Editor, events| crate::app::test_frame(&ctx, RawInput {
            screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(720., 360.))),
            events, ..Default::default()
        }, |panel| ui(panel, ed));
        let at = |dx| pos2(GUTTER + 1. + dx, RULER_H + 22.);
        let button = |dx, pressed| Event::PointerButton {
            pos: at(dx), button: PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE,
        };
        frame(&mut ed, vec![]);
        let hover = frame(&mut ed, vec![Event::PointerMoved(at(0.))]);
        assert!(hover.shapes.iter().any(|s| matches!(&s.shape, egui::Shape::Rect(r)
            if r.rect.center() == at(0.) && r.rect.width() == 8. && s.clip_rect.contains_rect(r.rect)
        )), "the full grip must straddle the first clip's left edge");
        frame(&mut ed, vec![Event::PointerMoved(at(0.)), button(0., true)]);
        for dx in [12., 15., 33., 30.] {
            let out = frame(&mut ed, vec![Event::PointerMoved(at(dx))]);
            assert_eq!(out.platform_output.cursor_icon, egui::CursorIcon::ResizeHorizontal);
            assert!(out.shapes.iter().any(|shape| matches!(&shape.shape, egui::Shape::Rect(r)
                if r.rect.width() == 8. && r.rect.height() == 26.
                    && r.rect.center().distance(at(dx)) < 0.01
            )), "trim handle lagged behind the pointer at {dx}");
        }
        let held = ed.project.timeline.slices[0].start;
        frame(&mut ed, vec![]);
        assert_eq!(held, ed.project.timeline.slices[0].start, "stationary pointer changed trim");
        assert!((held - 300.).abs() < 0.01);
        frame(&mut ed, vec![Event::PointerMoved(at(20.)), button(20., false)]);
        assert!((ed.project.timeline.slices[0].start - 200.).abs() < 0.01);
        drop(ed);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn blocks_unfold_when_added_and_fold_away_when_removed() {
        use egui::RawInput;
        let dir = std::env::temp_dir().join(format!("glide-block-fold-{}", std::process::id()));
        let path = dir.join("Fold.glide");
        crate::synth::write_package(&path, 2., 640, 400).unwrap();
        let mut ed = Editor::open(&path, crate::render::Gpu::headless().unwrap()).unwrap();
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        ctx.all_styles_mut(|style| style.animation_time = 0.16);
        let render = |ed: &mut Editor, time: f64| {
            let mut extra = (0., 0., 0.);
            let output = crate::app::test_frame(&ctx, RawInput {
                screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(720., 360.))),
                time: Some(time),
                ..Default::default()
            }, |panel| {
                ui(panel, ed);
                let rows = Rows::new(Some(panel), ed);
                extra = (rows.warnings, rows.speech * PITCH, rows.voice * PITCH);
            });
            (output, extra)
        };
        // Only the clip and mask tracks have content in this fixture.
        let masks = |output: &egui::FullOutput| -> Vec<Rect> {
            output.shapes.iter().filter_map(|s| match &s.shape {
                egui::Shape::Rect(r) if r.fill.a() > 0 && r.rect.height() < TRACK_H && r.rect.width() > 20.
                    && r.rect.top() >= RULER_H + PITCH
                    && r.rect.bottom() <= RULER_H + 2. * PITCH => Some(r.rect),
                egui::Shape::Mesh(mesh) if s.clip_rect.top() >= RULER_H + PITCH
                    && s.clip_rect.bottom() <= RULER_H + 2. * PITCH
                    && mesh.calc_bounds().width() > 20. => Some(mesh.calc_bounds()),
                _ => None,
            }).collect()
        };
        ed.project.timeline.zooms.clear();
        ed.project.timeline.masks.clear();
        ed.project.timeline.voiceovers.clear();
        ed.project.timeline.speech.clear();
        assert_eq!(render(&mut ed, 0.).1, (0., 0., 0.), "an empty timeline starts settled");

        let (output, _) = render(&mut ed, 0.);
        assert!(masks(&output).is_empty());
        ed.add_mask();
        let start = masks(&render(&mut ed, 0.01).0);
        assert!(start.iter().all(|r| r.height() < 2.), "a new block starts edge-on: {start:?}");
        let (opening, _) = render(&mut ed, 0.09);
        let full = masks(&render(&mut ed, 0.3).0)[0];
        assert_eq!(full.height(), TRACK_H - 1.);
        assert!(masks(&opening)[0].height() < full.height(), "a new block unfolds instead of arriving full size");
        // The voice-over row grows with its first take.
        ed.project.timeline.voiceovers.push(crate::project::model::VoiceOver { duration: 1500., ..Default::default() });
        render(&mut ed, 0.31);
        let (_, growing) = render(&mut ed, 0.38);
        let (_, grown) = render(&mut ed, 0.6);
        assert!(growing.2 > 0. && growing.2 < TRACK_H + GAP, "voice row {}", growing.2);
        assert_eq!(grown.2, TRACK_H + GAP);

        // A project opened with items shows them settled on the first frame.
        let mut opened = Editor::open(&path, crate::render::Gpu::headless().unwrap()).unwrap();
        opened.project.timeline.zooms.clear();
        opened.project.timeline.masks = ed.project.timeline.masks.clone();
        opened.project.timeline.voiceovers.clear();
        assert_eq!(masks(&render(&mut opened, 0.605).0)[0].height(), TRACK_H - 1.);

        ed.selection = Selection::Mask(ed.project.timeline.masks[0].id);
        ed.delete_selection();
        ed.project.timeline.voiceovers.clear();
        render(&mut ed, 0.61);
        let (closing, _) = render(&mut ed, 0.68);
        let (gone, shrunk) = render(&mut ed, 0.9);
        assert!(!masks(&closing).is_empty(), "a removed block folds away before it disappears");
        assert!(masks(&closing)[0].height() < full.height());
        assert!(masks(&gone).is_empty());
        assert_eq!(shrunk.2, 0., "the last voice-over takes its row with it");
        drop(ed);
        drop(opened);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn overlapping_blocks_select_without_seeking_and_delete_from_the_timeline() {
        use egui::{Event, PointerButton, RawInput};
        let dir = std::env::temp_dir().join(format!("glide-track-click-{}", std::process::id()));
        let path = dir.join("Tracks.glide");
        crate::synth::write_package(&path, 2., 640, 400).unwrap();
        let mut ed = Editor::open(&path, crate::render::Gpu::headless().unwrap()).unwrap();
        ed.rec.meta.camera = Some(ed.rec.meta.screen.clone());
        ed.px_per_sec = 100.;
        ed.seek(ed.duration());
        ed.add_mask();
        let first_mask = ed.selection;
        ed.seek(0.);
        ed.add_mask();
        let second_mask = ed.selection;
        ed.add_camera_layout();
        let first_layout = ed.selection;
        ed.add_camera_layout();
        let second_layout = ed.selection;
        ed.project.timeline.zooms.clear();
        ed.add_zoom();
        let first_zoom = ed.selection;
        ed.add_zoom();
        let second_zoom = ed.selection;
        let voice_id = ed.project.timeline.new_id();
        ed.project.timeline.voiceovers.push(crate::project::model::VoiceOver {
            id: voice_id, file: "test.wav".into(), start: 0.0, duration: 1500.0, ..Default::default()
        });
        let voiceover = Selection::VoiceOver(voice_id);
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        let frame = |ed: &mut Editor, events| crate::app::test_frame(&ctx, RawInput {
            screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(720., 360.))),
            events,
            ..Default::default()
        }, |panel| ui(panel, ed));
        let click = |ed: &mut Editor, pos, button| {
            let event = |pressed| Event::PointerButton { pos, button, pressed, modifiers: egui::Modifiers::NONE };
            frame(ed, vec![Event::PointerMoved(pos), event(true)]);
            frame(ed, vec![event(false)]);
        };
        for ms in [0., 1000., 1120.] {
            ed.seek(ms);
            let output = frame(&mut ed, vec![]);
            for label in ["0:00", "0:01"] {
                assert!(output.shapes.iter().any(|s| matches!(&s.shape,
                    egui::Shape::Text(t) if t.galley.text() == label
                        && t.pos.y >= RULER_TOP_INSET
                        && t.pos.y + t.galley.size().y <= RULER_TOP_INSET + LABEL_H
                )), "ruler label {label} missing, outside its inset, or overlapping the handle at {ms} ms");
            }
        }
        ed.seek(0.);
        let hover = pos2(GUTTER + 100., RULER_TOP_INSET + LABEL_H / 2.);
        let output = frame(&mut ed, vec![Event::PointerMoved(hover)]);
        assert_eq!(ed.playhead, 0.);
        assert!(output.shapes.iter().any(|s| matches!(&s.shape,
            egui::Shape::Text(t) if t.galley.text() == "0:01" && Rect::from_min_size(t.pos, t.galley.size()).contains(hover))));
        for x in [GUTTER, hover.x] {
            assert!(output.shapes.iter().any(|s| matches!(&s.shape,
                egui::Shape::LineSegment { points, stroke } if stroke.width == 1.
                    && (points[0].x - x).abs() < 0.01 && points[0].y == PIN_H && points[1].y - points[0].y > TRACK_H
            )), "missing timeline guide at {x}");
        }
        assert!(output.shapes.iter().any(|s| matches!(&s.shape,
            egui::Shape::Circle(c) if c.radius == 2. && c.center == pos2(GUTTER + 100., DOT_Y))));
        for (row, lane, expected, label) in [
            (1, 0, first_zoom, "Delete zoom"), (1, 1, second_zoom, "Delete zoom"),
            (2, 0, first_mask, "Delete mask"), (2, 1, second_mask, "Delete mask"),
            (3, 0, first_layout, "Delete camera layout"), (3, 1, second_layout, "Delete camera layout"),
            (4, 0, voiceover, "Delete voice-over"),
        ] {
            let y = RULER_H + 2. + row as f32 * (TRACK_H + GAP) + (lane as f32 + 0.5) * TRACK_H / 2.;
            let pos = pos2(GUTTER + 90., y);
            ed.selection = Selection::None;
            click(&mut ed, pos, PointerButton::Primary);
            assert_eq!(ed.selection, expected);
            assert_eq!(ed.playhead, 0.);
            ed.selection = Selection::None;
            click(&mut ed, pos, PointerButton::Secondary);
            assert_eq!(ed.selection, expected);
            let out = frame(&mut ed, vec![]);
            let delete = out.shapes.iter().find_map(|s| match &s.shape {
                egui::Shape::Text(t) if t.galley.text() == label => Some(t.pos + t.galley.size() / 2.),
                _ => None,
            }).expect("contextual delete");
            let before = ed.project.timeline.clone();
            click(&mut ed, delete, PointerButton::Primary);
            assert_eq!(ed.selection, Selection::None);
            assert_ne!(ed.project.timeline, before);
            ed.undo();
            assert_eq!(ed.project.timeline, before);
            frame(&mut ed, vec![]);
        }
        let center = pos2(GUTTER + 90., RULER_H + 2. + 4.0 * (TRACK_H + GAP) + TRACK_H / 2.);
        let press = |pressed, pos| Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
        ed.selection = Selection::None;
        frame(&mut ed, vec![Event::PointerMoved(center)]);
        frame(&mut ed, vec![Event::PointerMoved(center), press(true, center)]);
        frame(&mut ed, vec![Event::PointerMoved(pos2(center.x + 20., center.y))]);
        frame(&mut ed, vec![Event::PointerMoved(pos2(center.x + 50., center.y))]);
        frame(&mut ed, vec![Event::PointerMoved(pos2(center.x + 50., center.y)), press(false, pos2(center.x + 50., center.y))]);
        assert_eq!(ed.selection, voiceover);
        assert_eq!(ed.project.timeline.voiceovers[0].start, 500.0);
        assert_eq!(ed.project.timeline.voiceovers[0].duration, 1500.0);
        ed.selection = Selection::None;
        ed.project.timeline.voiceovers.clear();
        let baseline = extra_height(&ed);
        ed.project.timeline.voiceovers.push(crate::project::model::VoiceOver { duration: 2000., ..Default::default() });
        assert_eq!(extra_height(&ed), baseline + TRACK_H + GAP);
        ed.mask_watch.found.push(crate::exposure::Exposure { mask: 1, start: 100., end: 700. });
        assert_eq!(extra_height(&ed), baseline + TRACK_H + GAP + WARN_H + GAP);
        ed.selection = Selection::Slice(ed.project.timeline.slices[0].id);
        // The new take's row finishes unfolding before its label can be measured.
        for _ in 0..12 { frame(&mut ed, vec![]); }
        let output = frame(&mut ed, vec![]);
        let text_center_y = |prefix: &str| output.shapes.iter().find_map(|shape| match &shape.shape {
            egui::Shape::Text(t) if t.galley.text().starts_with(prefix) => Some(t.pos.y + t.galley.size().y / 2.),
            _ => None,
        }).unwrap();
        for name in TRACKS.iter().map(|(_, name)| *name).chain(["Speech", "Voice-over"]) {
            assert!(!output.shapes.iter().any(|shape| matches!(&shape.shape,
                egui::Shape::Text(text) if text.galley.text() == name
            )), "track name {name} should only appear in its hover tooltip");
        }
        let voice_icon = painted_icon_rect(&output, &ctx, rail::icon(Some(Tab::Audio)));
        assert!((voice_icon.center().y - text_center_y("Take 1  ·")).abs() < 1.,
            "voice-over icon should stay aligned with its track");
        ed.mask_watch.found.clear();
        ed.seek(1000.);
        ed.split();
        ed.edit(|p| {
            p.timeline.slices[0].end = 500.;
            p.timeline.slices[1].start = 1500.;
        });
        let output = frame(&mut ed, vec![]);
        assert!(output.shapes.iter().any(|s| matches!(&s.shape, egui::Shape::Text(t)
            if t.galley.text() == "1s" && (t.pos.x + t.galley.size().x / 2. - GUTTER - 50.).abs() < 1.)));
        drop(ed);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn only_truncated_block_labels_fade() {
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        for (width, truncated) in [(50., true), (220., false)] {
            let output = crate::app::test_frame(&ctx, Default::default(), |ui| {
                let rect = Rect::from_min_size(pos2(10., 10.), vec2(width, TRACK_H));
                paint_block(ui, rect, colors(Selection::Layout(1), true).unwrap(), true, false, "Camera only", 1.);
            });
            let faded = output.shapes.iter().any(|s| matches!(&s.shape,
                egui::Shape::Mesh(m) if m.vertices.len() == 4
                    && m.vertices[0].color == Color32::TRANSPARENT
                    && m.vertices[1].color.a() == 255
                    && m.vertices[1].pos.x == 10. + width - 5.
            ));
            assert_eq!(faded, truncated);
        }
    }

    #[test]
    fn speech_chips_match_the_standard_track_row() {
        let row = Rect::from_min_size(pos2(20., 40.), vec2(200., SPEECH_H));
        let chip = speech_chip_rect(row, 24., 80.);
        assert_eq!(SPEECH_H, TRACK_H);
        assert_eq!(chip.height(), TRACK_H - 2.);
        assert_eq!(chip.top(), row.top() + 1.);
        assert_eq!(chip.bottom(), row.bottom() - 1.);
    }

    #[test]
    fn ruler_inset_leaves_clearance() {
        let ruler = Rect::from_min_size(pos2(0., 10.), vec2(200., RULER_H));
        let label_bottom = ruler.top() + RULER_TOP_INSET + LABEL_H;
        let first_track_top = ruler.bottom() + 2.;
        assert!(PIN_H < RULER_TOP_INSET);
        assert!(label_bottom < ruler.top() + DOT_Y - 2.);
        assert_eq!(first_track_top - (ruler.top() + DOT_Y + 2.), theme::DETAIL_GAP);
        assert!(RULER_GAP + first_track_top - ruler.top() <= 42.);
        assert!(ruler.bottom() + 1. - 2.4 * 13. >= ruler.top());
        assert_eq!(ruler_time(70), "1:10");
    }

    #[test]
    fn visible_cut_markers_do_not_depend_on_offscreen_neighbors() {
        use crate::project::model::Slice;
        use egui::scroll_area::State as ScrollState;

        let dir = std::env::temp_dir().join(format!("glide-ruler-scroll-{}", std::process::id()));
        let path = dir.join("Scroll.glide");
        crate::synth::write_package(&path, 4., 160, 90).unwrap();
        let mut ed = Editor::open(&path, crate::render::Gpu::headless().unwrap()).unwrap();
        ed.edit(|p| {
            p.timeline.slices = [
                Slice { id: 1, start: 0., end: 500., ..Default::default() },
                Slice { id: 2, start: 1000., end: 1270., ..Default::default() },
                Slice { id: 3, start: 2000., end: 4000., ..Default::default() },
            ].into();
        });
        assert_eq!(ed.duration(), 2770.);
        ed.px_per_sec = 100.;
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        let offscreen_x = GUTTER - 14.;
        let visible_x = GUTTER + 13.;
        let output = crate::app::test_frame(&ctx, egui::RawInput {
            screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(GUTTER + 160., 360.))),
            ..Default::default()
        }, |panel| {
            // Put the first cut just outside the viewport and the second fully
            // visible 27 points later, whatever width the icon gutter uses.
            let id = panel.id()
                .with(egui::IdSalt::new("child"))
                .with(egui::IdSalt::new("timeline-scroll"));
            let mut scroll = ScrollState::load(panel.ctx(), id).unwrap_or_default();
            scroll.offset.x = 64.;
            scroll.store(panel.ctx(), id);
            ui(panel, &mut ed);
        });
        let marker_at = |x: f32| output.shapes.iter().any(|shape| matches!(&shape.shape,
            egui::Shape::Circle(circle) if circle.radius == 13. && (circle.center.x - x).abs() < 0.01
        ));
        let markers: Vec<_> = output.shapes.iter().filter_map(|shape| match &shape.shape {
            egui::Shape::Circle(circle) if circle.radius == 13. => Some(circle.center),
            _ => None,
        }).collect();
        assert!(!marker_at(offscreen_x), "the off-screen marker should not be painted: {markers:?}");
        assert!(marker_at(visible_x), "an off-screen cut hid the nearby visible cut marker: {markers:?}");
        drop(ed);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn clamp_or_never_panics() {
        assert_eq!(super::clamp_or(5.0, 0.0, 3.0, 9.0), 3.0);
        assert_eq!(super::clamp_or(5.0, 4.0, 3.0, 9.0), 9.0);
    }

    #[test]
    fn resize_measures_the_grab_offset_in_playback_time() {
        use crate::project::model::Slice;
        let map = crate::engine::timemap::TimeMap::new(&[
            Slice { end: 1000., ..Default::default() },
            Slice { start: 2000., end: 5000., speed: 2., ..Default::default() },
        ], 5000.);
        let resize = |pb| dragged_range(&map, Part::Right, (0., 2040.), 990., pb, 300., 5000.);
        assert_eq!(resize(990.), (0., 2040.));
        assert_eq!(resize(1005.), (0., 2070.));
        assert_eq!(resize(950.), (0., 980.));
        assert_eq!(resize(0.), (0., 300.));
        let short = Rect::from_min_size(egui::Pos2::ZERO, vec2(6., 20.));
        assert!(hit_part(short, 5.) == Part::Right);
        assert!(hit_part(short, 1.) == Part::Left);
    }

    #[test]
    fn voiceover_drag_uses_playback_time_across_cuts_and_speed_changes() {
        use crate::engine::timemap::TimeMap;
        use crate::project::model::{Slice, VoiceOver};

        let slices = [
            Slice { start: 0.0, end: 1000.0, ..Default::default() },
            Slice { start: 2000.0, end: 5000.0, ..Default::default() },
        ];
        let map = TimeMap::new(&slices, 5000.0);
        assert_eq!(map.duration(), 4000.0);
        let mut voice = VoiceOver { start: 500.0, duration: 500.0, ..Default::default() };
        super::move_voiceover(&map, &mut voice, 600.0, 500.0, 1600.0);
        assert_eq!(voice.start, 2500.0);
        assert_eq!(map.to_playback_nearest(voice.start), 1500.0);
        super::move_voiceover(&map, &mut voice, 600.0, 500.0, 9000.0);
        assert_eq!(map.to_playback_nearest(voice.start), 3500.0);
        assert!(map.to_playback_nearest(voice.start) + voice.playback_ms() <= map.duration());
        super::move_voiceover(&map, &mut voice, 9000.0, 500.0, 9000.0);
        assert_eq!(voice.start, 500.0, "an out-of-range grab must not jump");

        let slices = [
            Slice { start: 0.0, end: 1000.0, speed: 2.0, ..Default::default() },
            Slice { start: 1000.0, end: 5000.0, ..Default::default() },
        ];
        let map = TimeMap::new(&slices, 5000.0);
        let mut voice = VoiceOver { start: 500.0, duration: 400.0, ..Default::default() };
        super::move_voiceover(&map, &mut voice, 300.0, 250.0, 800.0);
        assert_eq!(voice.start, 1250.0);
        assert_eq!(map.to_playback_nearest(voice.start), 750.0);
    }

    #[test]
    fn overlapping_ranges_get_separate_lanes() {
        assert_eq!(super::lanes(&[(0.0, 5.0), (1.0, 2.0), (5.0, 6.0), (1.5, 7.0)]), vec![0, 1, 0, 2]);
    }
}
