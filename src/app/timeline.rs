//! Timeline: ruler, clip track (slices), zoom track, mask track and camera
//! layout track. The clip track shows the recording's waveform.
//! Everything is drawn in playback time; edits are stored in source time.

use egui::{Color32, CornerRadius, Rect, Sense, Stroke, Ui, pos2, vec2};
use std::collections::BTreeMap;

use super::editor::{Editor, Selection, Tab};
use super::icons::Icon;
use super::motion::{self, Flip};
use super::rail;
use super::theme::{self, pal};
use crate::capture::mixer::RATE;
use crate::engine::timemap::Link;
use crate::media::Peaks;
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
/// Clip blocks narrower than this show no waveform: a few bars say nothing.
const WAVE_MIN_W: f32 = 32.0;
/// A clip block that shows a waveform keeps its label to this band at the
/// top; the waveform has the rest.
const LABEL_BAND: f32 = 20.0;
/// Room between a clip block's edges and its waveform.
const WAVE_INSET: f32 = 3.0;
/// Where a block's label starts, clear of the trim handles on its edges.
const LABEL_INSET: f32 = 10.0;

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
            speech: amount("speech", !tl.speech.is_empty() || tl.speech_tracks.iter().any(|t| !t.phrases.is_empty())),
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

// Reserve a target even for simultaneous cuts, including at the right edge.
// The ticks on the clip track stay at the original playback times.
fn speech_cells(row: Rect, positions: &[f32]) -> Vec<Rect> {
    let min = (row.width() / positions.len().max(1) as f32).min(5.);
    let mut left = row.left();
    let mut starts = Vec::with_capacity(positions.len() + 1);
    for (i, x) in positions.iter().enumerate() {
        let limit = row.right() - (positions.len() - i) as f32 * min;
        let start = x.max(left).min(limit);
        starts.push(start);
        left = start + min;
    }
    starts.push(row.right());
    starts.windows(2).map(|pair| speech_chip_rect(row, pair[0], (pair[1] - pair[0]).min(116.))).collect()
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

    #[allow(clippy::too_many_arguments)]
    fn paint(&mut self, ui: &Ui, r: Rect, kind: Selection, selected: bool, disabled: bool, label: &str, wave: Option<Wave>) {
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
        paint_block(ui, r, colors, selected, disabled, label, amount, wave);
    }

    /// The trim handles to paint, each with how far it has grown. A block
    /// eases its own pair in and out, so moving from one block to another
    /// folds one pair away while the next grows instead of jumping.
    fn handles(&self, ui: &Ui, hovered: Option<Selection>) -> Vec<(Selection, Rect, f32)> {
        let hovered = hovered.filter(|s| !matches!(s, Selection::VoiceOver(_) | Selection::None));
        self.current.iter().filter_map(|(kind, painted)| {
            let target = hovered == Some(*kind);
            let amount = motion::unfold(ui, block_key(&self.root, *kind).with("handles"), target);
            (amount > 0.).then(|| (*kind, painted.rect.translate(self.origin.to_vec2()), amount))
        }).collect()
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
                        paint_block(ui, r, colors, false, old.disabled, &old.label, 1., None);
                        let row = Rect::from_min_size(pos2(ui.clip_rect().left(), self.origin.y + top), vec2(ui.clip_rect().width(), TRACK_H));
                        face.finish(ui, row, reveal);
                    } else {
                        paint_block(ui, fold(r, amount), colors, false, old.disabled, &old.label, amount, None);
                    }
                }
                self.current.insert(old.kind, old);
            }
        }
        ui.ctx().data_mut(|d| d.insert_temp(self.list, (self.root, self.current)));
        active
    }
}

/// A clip block's waveform: the recording's peaks under the block, read
/// through the slice's own timing and speed.
#[derive(Clone, Copy)]
struct Wave<'a> {
    peaks: &'a Peaks,
    link: Link,
    /// Timeline x of playback time zero and points per playback millisecond.
    origin: f32,
    px_per_ms: f32,
}

impl Wave<'_> {
    /// The quietest and loudest sample heard in the point-wide column at `x`.
    fn column(&self, x: f32) -> [f32; 2] {
        wave_column(self.peaks, self.link, self.origin, self.px_per_ms, x)
    }
}

/// What the recording sounds like at timeline column `x`: the range of
/// samples played during that point, which the slice's speed makes longer
/// or shorter than a point's worth of playback.
fn wave_column(peaks: &Peaks, link: Link, origin: f32, px_per_ms: f32, x: f32) -> [f32; 2] {
    let source_ms = |x: f32| link.src_start + ((x - origin) as f64 / px_per_ms as f64 - link.pb_start) * link.speed;
    let per_ms = RATE / 1000.0;
    let from = (source_ms(x) * per_ms).max(0.0) as usize;
    let to = ((source_ms(x + 1.0) * per_ms).ceil() as usize).max(from + 1);
    peaks.range(from, to)
}

/// One bar per point, from the loudest to the quietest sample heard there.
/// The recording's loudest sample fills the block's height (a quiet
/// recording is amplified at most 8x), so the shape is always readable.
fn paint_wave(painter: &egui::Painter, r: Rect, wave: Wave, color: Color32, pixel: f32) {
    let band = Rect::from_min_max(pos2(r.left(), r.top() + LABEL_BAND), pos2(r.right(), r.bottom() - WAVE_INSET));
    let gain = 1. / wave.peaks.peak().clamp(0.125, 1.0);
    let (middle, half) = (band.center().y, band.height() / 2. * gain);
    let clip = painter.clip_rect();
    let mut mesh = egui::Mesh::default();
    let end = r.right().min(clip.right()) - 1.;
    let mut x = (r.left().max(clip.left()) + 1.).ceil();
    while x + 1.0 <= end {
        let [low, high] = wave.column(x);
        if high.abs().max(low.abs()) >= crate::export::audio::SILENT_PEAK {
            let top = middle - high * half;
            let bottom = (middle - low * half).max(top + pixel);
            mesh.add_colored_rect(Rect::from_min_max(pos2(x, top), pos2(x + 1.0, bottom)), color);
        }
        x += 1.0;
    }
    if !mesh.is_empty() {
        painter.add(egui::Shape::mesh(mesh));
    }
}

#[allow(clippy::too_many_arguments)]
fn paint_block(ui: &Ui, r: Rect, (fill, stripe, ink): (u32, u32, u32), selected: bool, disabled: bool, label: &str, amount: f32, wave: Option<Wave>) {
    let p = pal(ui);
    let rgb = |v: u32| Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8);
    let mut painter = ui.painter().clone();
    painter.multiply_opacity(amount);
    let background = if disabled { p.control } else { rgb(fill) };
    painter.rect_filled(r, RADIUS, background);
    if let Some(wave) = wave {
        // Keep the waveform quieter than the label.
        let tint = theme::blend(background, rgb(stripe).gamma_multiply(0.55));
        paint_wave(&painter, r, wave, tint, 1. / ui.ctx().pixels_per_point());
    }
    if selected {
        painter.rect_stroke(r, RADIUS, Stroke::new(2., p.accent_line), egui::StrokeKind::Inside);
    }
    // Horizontal scrolling changes the label origin. Its vertical center stays
    // on the full lane until the entire row is projected into the viewport.
    let mut visible = r;
    visible.min.x = visible.left().max(ui.clip_rect().left());
    visible.max.x = visible.right().min(ui.clip_rect().right());
    // Over a waveform the label sits in the band at the top.
    let label_y = if wave.is_some() { r.top() + LABEL_BAND / 2. } else { r.center().y };
    if visible.width() >= 44. && r.height() >= theme::CAPTION_LINE_H {
        let clip = visible.shrink2(vec2(5., 0.));
        let ink = if disabled { p.secondary } else { rgb(ink) };
        let galley = painter.layout_no_wrap(label.to_owned(), egui::FontId::proportional(12.), ink);
        let at = pos2(visible.left() + LABEL_INSET, label_y - galley.size().y / 2.);
        let text = Rect::from_min_size(at, galley.size());
        painter.with_clip_rect(clip).galley(at, galley, ink);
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
        let waveform: Option<std::sync::Arc<Peaks>> = ed.waveform.lock().unwrap_or_else(|e| e.into_inner()).clone();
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
        let tl = &ed.project.timeline;
        let marks = super::speech::fillers(tl, &ed.speech, &map);
        let positions: Vec<_> = marks.iter().map(|m| x_of(m.at)).collect();
        let mut speech_hint = None;
        let mut cuts = Vec::new();
        let mut restore = None;
        let mut last_cut = f32::NEG_INFINITY;
        for pair in map.links.windows(2) {
            let x = x_of(pair[1].pb_start);
            // Speech cuts have their own restore action in the row below.
            let near = marks.partition_point(|m| m.at < pair[1].pb_start - 0.001);
            if marks[near..].iter().take_while(|m| m.at <= pair[1].pb_start + 0.001)
                .any(|m| matches!(m.command, super::speech::Action::Restore(_)) && m.mark.voice_id.is_none())
            { continue; }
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
            for (i, (entry, cell)) in marks.into_iter().zip(speech_cells(row, &positions)).enumerate() {
                let mark = entry.mark;
                let x = positions[i];
                let removed = matches!(entry.command, Action::Restore(_));
                let r = cell.shrink2(vec2((cell.width() * 0.1).min(1.), 0.));
                let target = if rows.speech == 1. { cell } else { Rect::NOTHING };
                let resp = ui.interact(target,ui.id().with(("speech-cut", mark.voice_id, mark.start.to_bits(), mark.end.to_bits(), i)),Sense::click())
                    .on_hover_text(if removed { "Click to restore · Right-click to listen" } else { "Click to remove · Right-click to listen" });
                let active = entry.selected || resp.hovered() || resp.has_focus();
                let seconds = mark.saved_ms(tl) / 1000.;
                let detail = || format!("{} {}  ·  {seconds:.2} s  ·  {}", if removed { "Cut" } else { "Suggestion" }, i+1, mark.words);
                resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), detail()));
                if active && (resp.hovered() || speech_hint.is_none()) && r.intersects(painter.clip_rect()) {
                    speech_hint = Some((r.center().x, detail()));
                }
                let color = theme::accent();
                if removed && rows.speech == 1. {
                    painter.line_segment([pos2(x,row.bottom()), pos2(x,clip_row.bottom())], Stroke::new(2.,p.accent_line));
                }
                let chips = painter.with_clip_rect(r);
                chips.rect_filled(r,RADIUS,if active {color} else if removed {color.gamma_multiply(0.25)} else {p.control});
                if !removed && !active {
                    chips.rect_stroke(r, RADIUS, Stroke::new(1., p.secondary), egui::StrokeKind::Inside);
                }
                let ink = if active {theme::ON_YELLOW} else {p.text};
                let font = theme::TypeRole::Caption.font();
                // Keep the word visible when only its duration needs to go.
                let mut label = chips.layout_no_wrap((i+1).to_string(), font.clone(), ink);
                if r.width() >= 16. {
                    let word = chips.layout_no_wrap(mark.words.clone(), font.clone(), ink);
                    if word.size().x + 6. <= r.width() { label = word; }
                }
                if r.width() >= 45. {
                    let sign = if removed { "−" } else { "" };
                    let full = chips.layout_no_wrap(format!("{}  {}  {sign}{seconds:.1}s", i+1, mark.words), font, ink);
                    if full.size().x + 8. <= r.width() { label = full; }
                }
                if label.size().x + 6. <= r.width() {
                    chips.galley(r.center() - label.size() / 2., label, ink);
                } else {
                    chips.rect_filled(Rect::from_center_size(r.center(), vec2(2., 10.)), 1, if active || !removed { ink } else { p.accent_line });
                }
                if resp.hovered() { hover_cursor = Some(egui::CursorIcon::PointingHand); }
                if resp.clicked() { speech_action = Some(entry.command); }
                if resp.secondary_clicked() { speech_action = Some(entry.preview); }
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
            let wave = waveform
                .as_ref()
                .filter(|_| r.width() >= WAVE_MIN_W)
                .map(|peaks| Wave { peaks: &peaks, link: *l, origin: rect.left(), px_per_ms });
            blocks.paint(ui, r, Selection::Slice(id), selected, false, &label, wave);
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
                blocks.paint(ui, r, Selection::VoiceOver(vo.id), selected, false, &label, None);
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
            blocks.paint(ui, r, Selection::Zoom(z.id), selected, z.disabled, &label, None);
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
            blocks.paint(ui, r, Selection::Mask(m.id), selected, false, label, None);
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
                blocks.paint(ui, r, Selection::Layout(l.id), selected, false, label, None);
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
        let grip = target.and_then(Drag::grip);
        let handles = blocks.handles(ui, hovered);
        let active_grip = blocks.finish(ui, grip);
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
        // A handle takes its block's outline colour when the block is
        // selected, and while it is dragged; the rest stay neutral.
        let paint_handle = |r: Rect, left, amount: f32, accent: bool| {
            let center = if left { r.left_center() } else { r.right_center() };
            if viewport.x_range().contains(center.x) {
                let height = (r.height() - 6.).clamp(3., 26.) * amount;
                let grip = Rect::from_center_size(center, vec2(GRIP_WIDTH * amount, height));
                let (fill, line) = if accent {
                    (p.accent_line, theme::ON_YELLOW)
                } else {
                    (p.text.gamma_multiply(0.86 * amount), p.inspector)
                };
                head.rect_filled(grip, 3, fill);
                if grip.height() > 6. {
                    head.vline(center.x, grip.top() + 3. ..=grip.bottom() - 3., Stroke::new(1., line));
                }
            }
        };
        for (kind, r, amount) in &handles {
            for left in [true, false] {
                let held = grip.is_some_and(|(held, side)| held == *kind && side == left);
                if held || (r.width() <= GRIP_WIDTH * 2. && grip.is_some_and(|(k, _)| k == *kind)) { continue; }
                paint_handle(*r, left, *amount, ed.selection == *kind);
            }
        }
        // Keep the grabbed edge full size and on top throughout a drag.
        if let Some((r, left)) = active_grip {
            paint_handle(r, left, 1., true);
        }
        // Keep the duration and scissors legible when the playhead crosses a cut.
        for (tip, gap) in cuts {
            cut_marker(ui, tip, gap);
        }
        if let Some((x, text)) = speech_hint {
            let visible = ruler.intersect(viewport);
            if visible.width() > 32. {
                let mut job = theme::singleline_job(theme::TypeRole::Caption, &text, p.text);
                job.wrap = egui::text::TextWrapping::truncate_at_width(visible.width().min(260.) - 20.);
                let label = head.layout_job(job);
                let size = label.size() + vec2(16., 8.);
                let left = (x - size.x / 2.).clamp(visible.left(), (visible.right() - size.x).max(visible.left()));
                let bounds = Rect::from_min_size(pos2(left, ruler.bottom() - size.y - 2.), size);
                head.rect_filled(bounds, 6, p.popover);
                head.galley(bounds.min + vec2(8., 4.), label, p.text);
            }
        }
        if let Some(index) = restore {
            let mut joined = false;
            ed.edit(|draft| {
                joined = crate::engine::cleanup::review::restore_join(&mut draft.timeline.slices, index);
            });
            if !joined {
                ed.status = Some("Match the clips’ speed, volume and cursor settings before joining them.".into());
            }
        } else if let Some(action)=speech_action { super::speech::perform(ed,action); }
        if ed.is_playing() || ed.speech.scroll_timeline {
            ed.speech.scroll_timeline=false;
            ui.scroll_to_rect(Rect::from_center_size(pos2(x, rect.center().y), vec2(200.0, 10.0)), None);
        }
    });
    ui.advance_cursor_after_rect(tracks_ui.min_rect());
}

#[cfg(test)]
mod tests;
