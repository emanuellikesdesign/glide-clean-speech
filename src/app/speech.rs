//! Filler word analysis and cut review.
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::thread::JoinHandle;

use egui::{Align, Sense, Ui, vec2};

use super::editor::{Deferred, Editor, Selection, Tab};
use super::theme::{self, pal};
use super::{panel, widgets};
use crate::engine::cleanup::review;
use crate::fillers::{self, Draft};
use crate::project::model::Timeline;

struct Job {
    load: bool,
    cancel: Arc<AtomicBool>,
    base: Timeline,
    handle: JoinHandle<Result<Draft, String>>,
}

#[derive(Default)]
pub struct State {
    job: Option<Job>,
    pub focus: Option<usize>,
    pub stop_at: Option<f64>,
    pub scroll_timeline: bool,
    scroll_list: bool,
    preview_phrase: Option<(usize, usize)>,
    confirm_reanalysis: bool,
    pub(super) notice: Option<String>,
    pub(super) clean: bool,
    pub(super) copied_until: f64,
    key_missing: Option<bool>,
}

impl State {
    pub(super) fn key_missing(&mut self) -> bool {
        // Check only item metadata, once per project or Settings change.
        *self.key_missing.get_or_insert_with(|| {
            std::env::var_os("MISTRAL_API_KEY").is_none()
                && matches!(crate::mistral_key::STORE.present(), Ok(false))
        })
    }

    pub(super) fn key_changed(&mut self) {
        self.key_missing = None;
        if self
            .notice
            .as_deref()
            .is_some_and(|s| s.contains("Mistral") || s.contains("MISTRAL_API_KEY"))
        {
            self.notice = None;
        }
    }
    pub fn busy(&self) -> bool {
        self.job.is_some()
    }

    pub fn reset_review(&mut self) {
        self.focus = None;
        self.preview_phrase = None;
        self.confirm_reanalysis = false;
        self.stop_at = None;
        self.notice = None;
        self.scroll_list = false;
        self.scroll_timeline = false;
    }
}

impl Drop for State {
    fn drop(&mut self) {
        if let Some(job) = &self.job {
            job.cancel.store(true, Ordering::Relaxed);
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Action {
    Start,
    LoadTranscript,
    Reanalyze,
    Remove(usize, usize),
    RemoveAll,
    Preview(usize, usize),
    Cancel,
    Restore(usize),
    RestoreAll,
    Listen(usize),
}

pub fn perform(ed: &mut Editor, action: Action) {
    if action == Action::Cancel {
        // The worker owns a snapshot and can only populate the response cache.
        if let Some(job) = ed.speech.job.take() {
            job.cancel.store(true, Ordering::Relaxed);
        }
        ed.speech.notice = Some("Canceled. No edits applied.".into());
        return;
    }
    if ed.speech.busy() || ed.voice.is_some() || ed.export.running.is_some() {
        return;
    }
    let duration = ed.rec.meta.duration_ms;
    ed.speech.notice = None;
    match action {
        Action::RemoveAll => {
            let mut draft = ed.project.clone();
            let expected = suggestions(&draft.timeline).len();
            let count = crate::engine::cleanup::transcript::reapply(&mut draft.timeline, duration);
            if count > 0 {
                ed.commit(draft);
            }
            if count < expected {
                ed.speech.notice = Some(format!("{} skipped because they overlap other edits.", expected - count));
            }
        }
        Action::Remove(track, phrase) => {
            let mut draft = ed.project.clone();
            if crate::engine::cleanup::transcript::remove(
                &mut draft.timeline,
                duration,
                track,
                phrase,
            ) {
                ed.commit(draft);
            } else {
                ed.speech.notice =
                    Some("This phrase overlaps another edit. Undo that edit first.".into());
            }
        }
        Action::Start | Action::LoadTranscript | Action::Reanalyze => {
            let load = action == Action::LoadTranscript;
            let re = action == Action::Reanalyze;
            if !load && !re && !ed.project.timeline.speech.is_empty() {
                return;
            }
            if !load && !re && crate::engine::cleanup::transcript::covers_narration(&ed.project.timeline) {
                perform(ed, Action::RemoveAll);
                return;
            }
            ed.pause();
            ed.speech.reset_review();
            ed.fresh = false;
            let pkg = ed.package.clone();
            let snapshot = ed.project.clone();
            let cancel = Arc::new(AtomicBool::new(false));
            ed.speech.job = Some(Job {
                load,
                cancel: cancel.clone(),
                base: snapshot.timeline.clone(),
                handle: std::thread::spawn(move || {
                    objc2::rc::autoreleasepool(|_| {
                        if load {
                            return fillers::load_transcript(&pkg, &snapshot, &|| {
                                cancel.load(Ordering::Relaxed)
                            });
                        }
                        if re {
                            return fillers::reanalyze(&pkg, &snapshot, fillers::DEFAULT_SELECTOR, &|| {
                                cancel.load(Ordering::Relaxed)
                            });
                        }
                        fillers::prepare_until(&pkg, &snapshot, fillers::DEFAULT_SELECTOR, &|| {
                            cancel.load(Ordering::Relaxed)
                        })
                    })
                    .map_err(|err| format!("{err:#}"))
                }),
            });
        }
        Action::Restore(i) => {
            let mut draft = ed.project.clone();
            if review::restore(&mut draft.timeline, duration, i) {
                ed.commit(draft);
            } else {
                ed.speech.notice = Some("This join has moved. Undo the trim to restore it.".into());
            }
        }
        Action::RestoreAll => {
            let mut draft = ed.project.clone();
            match review::restore_all(&mut draft.timeline, duration) {
                Ok(()) => ed.commit(draft),
                Err(e) => ed.speech.notice = Some(e.to_string()),
            }
        }
        Action::Listen(_) | Action::Preview(_, _) => {
            let tl = &ed.project.timeline;
            let (mark, focus, phrase) = match action {
                Action::Listen(i) => (tl.speech.get(i), Some(i), None),
                Action::Preview(t, p) => (tl.speech_tracks.get(t).and_then(|track| track.phrases.get(p)).map(|p| &p.mark), None, Some((t, p))),
                _ => unreachable!(),
            };
            let Some(mark) = mark else { return };
            let at = mark.playback(tl, &ed.preview.scene.map);
            let end = at + if phrase.is_some() { mark.saved_ms(tl) } else { 0. };
            let stop = ed.speech.focus == focus && ed.speech.preview_phrase == phrase && ed.speech.stop_at.is_some();
            ed.pause();
            ed.selection = Selection::None;
            if ed.tab != Tab::Transcript {
                ed.tab = Tab::Fillers;
            }
            ed.speech.focus = focus;
            ed.speech.preview_phrase = phrase;
            ed.speech.scroll_list = true;
            ed.speech.scroll_timeline = focus.is_some();
            if !stop {
                ed.seek(at - 1100.);
                ed.toggle_play();
                ed.speech.stop_at = Some((end + 1100.).min(ed.duration()));
            }
        }
        Action::Cancel => unreachable!(),
    }
}

pub fn poll(ed: &mut Editor) {
    if !ed
        .speech
        .job
        .as_ref()
        .is_some_and(|j| j.handle.is_finished())
    {
        return;
    }
    let job = ed.speech.job.take().unwrap();
    let result = job
        .handle
        .join()
        .unwrap_or_else(|_| Err("Speech analysis stopped unexpectedly.".into()));
    match result {
        Err(message) => ed.speech.notice = Some(message),
        Ok(_)
            if job.base != ed.project.timeline
                || ed.voice.is_some()
                || ed.export.running.is_some() =>
        {
            ed.speech.notice =
                Some("Timeline changed or busy. Try again when editing is finished.".into());
        }
        Ok(draft) => {
            let skipped = draft.skipped.len();
            let n = draft.cuts.len();
            if !draft.project.timeline.speech_tracks.is_empty() {
                // Analysis plans cuts on a scratch timeline. Only apply them on request.
                let timeline = match review_timeline(job.base, draft.project.timeline, job.load, ed.rec.meta.duration_ms) {
                    Ok(timeline) => timeline,
                    Err(err) => {
                        ed.speech.notice = Some(err.to_string());
                        return;
                    }
                };
                ed.edit(|p| p.timeline = timeline);
                ed.selection = Selection::None;
                ed.tab = if job.load { Tab::Transcript } else { Tab::Fillers };
                ed.speech.notice = None;
            }
            if skipped > 0 {
                ed.speech.notice = Some(format!("{skipped} skipped. {}", draft.skipped[0]));
            } else if n == 0 && ed.project.timeline.speech.is_empty() {
                ed.speech.notice = Some("No fillers found. Transcript saved.".into());
            }
        }
    }
}

fn review_timeline(mut base: Timeline, analysed: Timeline, load: bool, duration: f64) -> anyhow::Result<Timeline> {
    if !load && !base.speech.is_empty() {
        review::restore_all(&mut base, duration)?;
    }
    base.speech_tracks = analysed.speech_tracks;
    Ok(base)
}

const ACTION_SIZE: f32 = 20.;
const CUT_GAP: f32 = 12.;
const DURATION_GAP: f32 = 2.;

fn cut_margin() -> egui::Margin {
    egui::Margin { top: 15, bottom: 12, ..Default::default() }
}

fn detail_row(ui: &mut Ui, title: egui::WidgetText, wrap: bool, detail: &str, controls: impl FnOnce(&mut Ui, egui::Response)) -> egui::Rect {
    let width = (ui.available_width() - ACTION_SIZE - CUT_GAP).max(0.0);
    let wrap_mode = if wrap { egui::TextWrapMode::Wrap } else { egui::TextWrapMode::Truncate };
    // Use the same galleys for measurement and painting so their leading stays identical.
    let title = title.into_galley(ui, Some(wrap_mode), width, egui::FontSelection::Default);
    let detail_text = theme::text(theme::TypeRole::Caption, detail, pal(ui).secondary);
    let detail = egui::WidgetText::from(detail_text)
        .into_galley(ui, Some(egui::TextWrapMode::Wrap), width, egui::FontSelection::Default);
    let height = title.size().y + DURATION_GAP + detail.size().y;
    let row = ui.allocate_ui_with_layout(vec2(ui.available_width(), height), egui::Layout::left_to_right(Align::Center), |ui| {
        ui.spacing_mut().item_spacing.x = CUT_GAP;
        let full_rect = egui::Rect::from_min_size(ui.available_rect_before_wrap().min, vec2(width, height));
        let details = ui.allocate_ui_with_layout(vec2(width, height), egui::Layout::top_down(Align::Min), |ui| {
            ui.set_width(width);
            ui.set_min_height(height);
            ui.spacing_mut().item_spacing.y = DURATION_GAP;
            ui.add(
                egui::Label::new(title.clone())
                    .selectable(false)
                    .show_tooltip_when_elided(false)
                    .wrap_mode(wrap_mode),
            );
            ui.add(egui::Label::new(detail.clone()));
        });
        let mut response = details.response;
        response.rect = full_rect;
        response.interact_rect = full_rect;
        controls(ui, response);
    });
    row.response.rect
}

fn cut_separator(ui: &mut Ui) {
    let rect = ui.available_rect_before_wrap();
    ui.painter().hline(rect.x_range(), rect.top() + 0.5, egui::Stroke::new(1., pal(ui).separator));
    ui.add_space(1.);
}

fn saved_seconds(tl: &Timeline) -> f64 {
    tl.speech.iter().fold(0., |ms, mark| ms + mark.saved_ms(tl)) / 1000.
}

fn summary_card(ui: &mut Ui, tl: &Timeline) {
    let count = tl.speech.len();
    let unit = if count == 1 { "cut" } else { "cuts" };
    let saved = format!("{:.1} sec saved", saved_seconds(tl));
    let cuts = format!("{count} {unit} total");
    let p = pal(ui);
    let fill = if ui.visuals().dark_mode { p.window } else { p.control };
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 55.), Sense::hover());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Label, true, format!("{saved}, {cuts}")));
    let painter = ui.painter();
    painter.rect_filled(rect, 12, fill);
    let clock = rect.left_center() + vec2(21., 0.);
    painter.circle_filled(clock, 6., p.text);
    painter.line(vec![clock - vec2(0., 3.7), clock, clock + vec2(2.4, 2.4)], egui::Stroke::new(1.4, fill));
    let scissors = rect.center() + vec2(26., 0.);
    widgets::Icon::Scissors.paint(ui, scissors, 12., p.text);
    for (center, label, end) in [(clock, saved, scissors.x - 10.), (scissors, cuts, rect.right() - 5.)] {
        let start = center + vec2(14., 1.);
        let mut job = theme::singleline_job(theme::TypeRole::Body, label, p.text);
        job.wrap = egui::text::TextWrapping::truncate_at_width((end - start.x).max(1.));
        let text = painter.layout_job(job);
        painter.galley(start - vec2(0., text.size().y / 2.), text, p.text);
    }
}

pub(super) fn summary(tl: &Timeline) -> String {
    let count = tl.speech.len();
    let seconds = saved_seconds(tl);
    let unit = if count == 1 { "cut" } else { "cuts" };
    let result = if tl.speech.iter().any(|m| m.voice_id.is_some()) { "of narration" } else { "saved" };
    format!("{count} {unit} · {seconds:.1} s {result}")
}

fn suggestions(tl: &Timeline) -> Vec<(usize, usize)> {
    let mut pending = Vec::new();
    for (t, track) in tl.speech_tracks.iter().enumerate() {
        for (p, phrase) in track.phrases.iter().enumerate() {
            if !tl.speech.contains(&phrase.mark) {
                pending.push((t, p));
            }
        }
    }
    pending
}

pub fn panel(ui: &mut Ui, ed: &mut Editor) {
    let tl = &ed.project.timeline;
    let active = !tl.speech.is_empty();
    let has_voice = !tl.voiceovers.is_empty();
    let available = has_voice || ed.rec.meta.mic.is_some();
    let busy = ed.speech.busy();
    let saved = !tl.speech_tracks.is_empty() || active;
    let enabled = ed.voice.is_none() && ed.export.running.is_none();
    let mut action = None;
    ui.scope(|ui| {
        if busy {
            widgets::heading_row(ui, "Analysing speech…", |ui| {
                if widgets::flat_button(ui, "Cancel", None, false).clicked() {
                    action = Some(Action::Cancel);
                }
            });
            ui.spinner();
            return;
        }
        if !saved || ed.speech.confirm_reanalysis {
            let (icon, _) = ui.allocate_exact_size(vec2(24., 24.), Sense::hover());
            widgets::Icon::Scissors.paint(ui, icon.center(), 24., pal(ui).text);
            ui.add_space(8.);
            panel::title(ui, "Find and remove fillers");
            widgets::description(ui, "Analyse your video to find filler words. Review each match or remove them all at once.");
            ui.add_space(8.);
            widgets::description(ui, if !available {
                "Record a voice-over or use a recording with microphone audio."
            } else if has_voice {
                "Note: This action sends full voice-overs to Mistral for processing. Only narration is shortened."
            } else {
                "Note: This sends the full microphone track to Mistral. Cuts shorten both video and audio."
            });
            if active {
                widgets::description(ui, "Re-analysing restores existing cuts and replaces this list. You can undo this change.");
            }
            if available && ed.speech.key_missing() {
                widgets::description(ui, "New audio requires a Mistral API key. Cached results work offline.");
                ui.add_enabled_ui(enabled, |ui| {
                    if super::panel::action(ui, "Add API key").clicked() {
                        super::key_settings::request(ui.ctx());
                    }
                });
            }
            ui.add_space(8.);
            ui.add_enabled_ui(enabled && available, |ui| {
                let label = if saved { "Replace results" } else { "Analyse" };
                if panel::action(ui, label).clicked() {
                    action = Some(if saved { Action::Reanalyze } else { Action::Start });
                }
            });
            if saved && super::panel::action(ui, "Cancel").clicked() {
                ed.speech.confirm_reanalysis = false;
            }
        }
        if let Some(note) = &ed.speech.notice {
            widgets::caption(ui, note);
            if note.contains("MISTRAL_API_KEY") || note.contains("HTTP 401") || note.contains("Keychain") {
                super::key_settings::button(ui);
            }
        }
        if saved && !ed.speech.confirm_reanalysis {
            let pending = suggestions(tl);
            let count = pending.len() + tl.speech.len();
            panel::title(ui, "Summary");
            summary_card(ui, tl);
            ui.add_enabled_ui(enabled && available, |ui| {
                if panel::action(ui, "Re-analyse").clicked() {
                    ed.speech.confirm_reanalysis = true;
                }
            });
            panel::divider(ui);
            if count == 0 {
                panel::title(ui, "No filler words found");
                return;
            }
            panel::title(ui, "Filler words found");
            let mixed = active && !pending.is_empty();
            let map = &ed.preview.scene.map;
            let mut rows = Vec::with_capacity(count);
            for (i, mark) in tl.speech.iter().enumerate() {
                rows.push((mark.playback(tl, map), mark, Action::Restore(i), ed.speech.focus == Some(i)));
            }
            for (t, p) in pending {
                let mark = &tl.speech_tracks[t].phrases[p].mark;
                rows.push((mark.playback(tl, map), mark, Action::Remove(t, p), ed.speech.preview_phrase == Some((t, p))));
            }
            rows.sort_by(|a, b| a.0.total_cmp(&b.0));
            ui.add_space(-theme::ROW_GAP);
            let area = egui::ScrollArea::vertical().id_salt("speech-joins")
                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                .max_height((ui.available_height() - theme::GROUP_GAP - theme::CONTROL_H).max(128.))
                .auto_shrink([false, true]);
            let surface = pal(ui).inspector;
            widgets::scroll_with_fades_on(ui, area, false, surface, |ui, _| {
                ui.spacing_mut().item_spacing.y = 0.;
                for (i, (at, mark, command, selected)) in rows.into_iter().enumerate() {
                    let playing = selected && ed.speech.stop_at.is_some();
                    let timing = format!("− {:.2} sec", mark.saved_ms(tl) / 1000.);
                    let words = if mark.words == "(hesitation)" { "Hesitation" } else { &mark.words };
                    let mut frame = egui::Frame::new()
                        .inner_margin(cut_margin())
                        .corner_radius(8.)
                        .begin(ui);
                    frame.content_ui.add_enabled_ui(enabled, |ui| {
                        if let Some(edit) = cut_row(ui, (i, at), words, &timing, selected, playing, command) {
                            action = Some(edit);
                        }
                    });
                    let row = frame.allocate_space(ui);
                    if selected {
                        frame.frame.fill = pal(ui).pressed;
                    } else if enabled && row.contains_pointer() {
                        frame.frame.fill = pal(ui).hover;
                    }
                    frame.paint(ui);
                    cut_separator(ui);
                    if selected && ed.speech.scroll_list {
                        row.scroll_to_me(Some(Align::Center));
                        ed.speech.scroll_list = false;
                    }
                }
            });
            ui.add_space(8.);
            ui.add_enabled_ui(enabled, |ui| {
                let button = panel::action(ui, if active { "Restore all" } else { "Remove all" });
                if button.clicked() {
                    action = Some(if active { Action::RestoreAll } else { Action::RemoveAll });
                }
                if mixed {
                    button.context_menu(|ui| {
                        if ui.button("Remove all").clicked() {
                            action = Some(Action::RemoveAll);
                            ui.close();
                        }
                    });
                }
            });
        }
    });
    if let Some(act) = action {
        ed.deferred = Some(Deferred::Speech(act));
    }
}

fn cut_accessible_name(action: &str, row: usize, words: &str, timing: &str) -> String {
    format!("{action} cut {}: {words} at {timing}", row + 1)
}

fn cut_row(ui: &mut Ui, (row, at): (usize, f64), words: &str, duration: &str, selected: bool, playing: bool, command: Action) -> Option<Action> {
    let (label, icon, listen) = match command {
        Action::Restore(index) => ("Restore", widgets::Icon::ArrowRotateLeft, Action::Listen(index)),
        Action::Remove(t, p) => ("Remove", widgets::Icon::Scissors, Action::Preview(t, p)),
        _ => unreachable!(),
    };
    let mut action = None;
    detail_row(
        ui,
        theme::text(theme::TypeRole::Body, words, if playing { pal(ui).accent_text } else { pal(ui).text }).into(),
        selected,
        duration,
        |ui, details| {
        let timing = &format!("{} · {duration}", widgets::fmt_time(at));
        let preview = details.interact(Sense::click());
        let verb = if playing { "Pause" } else { "Preview" };
        preview.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), cut_accessible_name(verb, row, words, timing)));
        if preview.has_focus() {
            ui.painter().rect_stroke(preview.rect, 5, egui::Stroke::new(1.5, pal(ui).text), egui::StrokeKind::Inside);
        }
        if preview.hovered() && !preview.is_pointer_button_down_on() {
            widgets::left_tooltip(ui, &preview, theme::GROUP_GAP, &format!("{verb} cut: {words} at {}", widgets::fmt_time(at)));
        }
        if preview.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            action = Some(listen);
        }
        let accessible = cut_accessible_name(label, row, words, timing);
        let button = widgets::symbol_button(ui, &accessible, true, vec2(ACTION_SIZE, theme::TOOLBAR_BUTTON), false, |ui, center, color| {
            icon.paint(ui, center, 12., color);
        });
        if button.hovered() {
            widgets::left_tooltip(ui, &button, theme::ROW_GAP, label);
        }
        if button.clicked() {
            action = Some(command);
        }
    });
    action
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Context, Event, PointerButton, Pos2, RawInput, Rect};

    #[test]
    fn cut_separator_aligns_with_the_text_and_takes_one_point() {
        let ctx = Context::default();
        theme::apply(&ctx);
        let mut bottom = 0.;
        let output = crate::app::test_frame(&ctx, RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(280., 40.))),
            ..Default::default()
        }, |ui| {
            ui.spacing_mut().item_spacing.y = 0.;
            cut_separator(ui);
            bottom = ui.cursor().top();
        });
        let line = output.shapes.iter().find_map(|shape| match &shape.shape {
            egui::Shape::LineSegment { points, .. } => Some(points),
            _ => None,
        }).expect("missing cut separator");
        assert_eq!(line, &[Pos2::new(0., 0.5), Pos2::new(280., 0.5)]);
        assert_eq!(bottom, 1.);
        let margin = cut_margin();
        assert_eq!((margin.left, margin.right), (0, 0));
        let text = theme::BODY_LINE_H + DURATION_GAP + theme::CAPTION_LINE_H;
        assert_eq!(text + margin.sum().y + bottom, 64.);
    }

    #[test]
    fn cut_title_and_metadata_share_the_same_edge_without_order_numbers() {
        let ctx = Context::default();
        theme::apply(&ctx);
        let output = crate::app::test_frame(&ctx, RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(280., 80.))),
            ..Default::default()
        }, |ui| {
            cut_row(ui, (0, 1000.), "uh", "− 0.10 sec", false, false, Action::Restore(0));
        });
        let position = |label: &str| output.shapes.iter().find_map(|shape| match &shape.shape {
            egui::Shape::Text(text) if text.galley.text() == label => Some(text.pos),
            _ => None,
        }).unwrap_or_else(|| panic!("missing {label}"));
        let title = position("uh");
        let metadata = position("− 0.10 sec");
        assert_eq!(title.x, metadata.x);
        assert!(!output.shapes.iter().any(|shape| matches!(&shape.shape,
            egui::Shape::Text(text) if text.galley.text() == "Restore" || text.galley.text().starts_with("1 ·")
        )), "rows should not show order numbers or action labels");
    }

    #[test]
    fn restore_cut_uses_the_undo_direction() {
        let ctx = Context::default();
        theme::apply(&ctx);
        crate::app::test_frame(&ctx, RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(280., 80.))),
            ..Default::default()
        }, |ui| {
            cut_row(ui, (0, 1000.), "uh", "− 0.10 sec", false, false, Action::Restore(0));
        });
        let has_icon = |slug| ctx.data(|data| {
            data.get_temp::<egui::TextureHandle>(egui::Id::new(("chunk-icon", slug))).is_some()
        });
        assert!(has_icon("arrow-rotate-left"));
        assert!(!has_icon("arrow-rotate-right"));
    }

    #[test]
    fn long_cut_keeps_preview_and_restore_in_their_columns() {
        let ctx = Context::default();
        theme::apply(&ctx);
        let width = theme::PANEL_W - 2. * f32::from(theme::PANEL_INSET);
        let words = "a long repeated phrase ".repeat(6);
        let timing = "12:30.0 · −2.3 s · wrapped metadata ".repeat(3);
        let metadata = timing.clone();
        let render = |events: Vec<Event>, selected| {
            let mut action = None;
            let mut row = Rect::NOTHING;
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(width, 400.))),
                events,
                ..Default::default()
            };
            let output = crate::app::test_frame(&ctx, input, |ui| {
                action = cut_row(ui, (11, 750000.), &words, &timing, selected, false, Action::Restore(11));
                assert!(ui.min_rect().width() <= width + 0.5);
                row = ui.min_rect();
            });
            let texture = ctx.data(|data| data.get_temp::<egui::TextureHandle>(
                egui::Id::new(("chunk-icon", widgets::Icon::ArrowRotateLeft.slug())),
            )).unwrap().id();
            let icon = output.shapes.iter().find_map(|shape| match &shape.shape {
                egui::Shape::Mesh(mesh) if mesh.texture_id == texture => Some(mesh.calc_bounds()),
                _ => None,
            }).expect("missing restore icon");
            assert!((icon.center().x - (width - ACTION_SIZE / 2.)).abs() < 0.01);
            assert!((icon.center().y - row.center().y).abs() < 0.01,
                "action icon should be vertically centered: {icon:?} in {row:?}");
            let mut title_rows = None;
            let mut metadata_rows = None;
            let mut title_height = 0.;
            let mut metadata_height = 0.;
            for shape in &output.shapes {
                let egui::Shape::Text(text) = &shape.shape else { continue };
                let is_title = text.galley.text() == words;
                let is_metadata = text.galley.text() == metadata;
                if !is_title && !is_metadata {
                    continue;
                }
                let role = if is_title { theme::TypeRole::Body } else { theme::TypeRole::Caption };
                let bounds = text.galley.rect.translate(text.pos.to_vec2());
                assert!(
                    row.contains_rect(bounds),
                    "row text {:?} escapes the cut: text bounds {bounds:?}, row {row:?}",
                    text.galley.text(),
                );
                for placed in &text.galley.rows {
                    assert!(
                        (placed.rect().height() - role.line_height()).abs() < 0.5,
                        "row text {:?} does not use its role leading",
                        text.galley.text(),
                    );
                }
                if is_title {
                    title_rows = Some(text.galley.rows.len());
                    title_height = text.galley.size().y;
                } else {
                    metadata_rows = Some(text.galley.rows.len());
                    metadata_height = text.galley.size().y;
                }
            }
            let title_rows = title_rows.expect("missing cut title");
            assert!(metadata_rows.is_some_and(|rows| rows > 1), "metadata should wrap");
            let expected_height = title_height + DURATION_GAP + metadata_height;
            assert!(
                (row.height() - expected_height).abs() < 0.5,
                "row height {} does not match text height {expected_height}",
                row.height(),
            );
            if selected {
                assert!(title_rows > 1, "selected cut title should wrap");
            }
            (action, row)
        };
        let click = |pos: Pos2, pressed: bool| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        for selected in [false, true] {
            let (_, row) = render(vec![], selected);
            for (x, expected) in [
                (13., Action::Listen(11)),
                (width - ACTION_SIZE / 2., Action::Restore(11)),
            ] {
                let pos = egui::pos2(x, row.center().y);
                render(vec![], selected);
                render(vec![Event::PointerMoved(pos), click(pos, true)], selected);
                assert_eq!(render(vec![click(pos, false)], selected).0, Some(expected));
            }
        }
        let (_, row) = render(vec![], true);
        let pos = egui::pos2(13., row.bottom() - 2.);
        render(vec![Event::PointerMoved(pos), click(pos, true)], true);
        assert_eq!(render(vec![click(pos, false)], true).0, Some(Action::Listen(11)));
    }

    #[test]
    fn accessible_names_distinguish_identical_rows_in_the_accesskit_tree() {
        let ctx = Context::default();
        ctx.enable_accesskit();
        theme::apply(&ctx);
        let output = crate::app::test_frame(&ctx, RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(280., 160.))),
            ..Default::default()
        }, |ui| {
            for row in 0..2 {
                cut_row(ui, (row, 1000.), "um", "0.2 s", false, false, Action::Remove(0, row));
            }
        });
        let update = output.platform_output.accesskit_update.expect("AccessKit tree");
        let mut labels: Vec<_> = update.nodes.iter()
            .filter_map(|(_, node)| node.label())
            .filter(|label| label.contains("cut"))
            .collect();
        labels.sort_unstable();
        assert_eq!(labels, [
            "Preview cut 1: um at 0:01.0 · 0.2 s",
            "Preview cut 2: um at 0:01.0 · 0.2 s",
            "Remove cut 1: um at 0:01.0 · 0.2 s",
            "Remove cut 2: um at 0:01.0 · 0.2 s",
        ]);
    }

    #[test]
    fn empty_summary_shows_positive_zero() {
        assert_eq!(format!("{:.1}", saved_seconds(&Timeline::default())), "0.0");
    }

    #[test]
    fn analysis_returns_matches_without_applying_cuts() {
        use crate::project::model::{Phrase, SpeechMark, SpeechTrack};
        let mut analysed = Timeline::default();
        let mark = SpeechMark { voice_id: None, start: 500., end: 800., words: "um".into() };
        analysed.speech_tracks.push(Arc::new(SpeechTrack {
            voice_id: None, file: "mic.wav".into(), words: vec![],
            phrases: vec![Phrase { range: 0..0, mark }],
        }));
        assert_eq!(crate::engine::cleanup::transcript::reapply(&mut analysed, 3000.), 1);
        let initial = review_timeline(Timeline::default(), analysed.clone(), false, 3000.).unwrap();
        assert_eq!(suggestions(&initial), [(0, 0)]);
        assert!(initial.slices.is_empty() && initial.speech.is_empty());
        let loaded = review_timeline(analysed.clone(), analysed.clone(), true, 3000.).unwrap();
        assert_eq!(loaded, analysed);
        let refreshed = review_timeline(loaded, analysed, false, 3000.).unwrap();
        assert_eq!(suggestions(&refreshed), [(0, 0)]);
        assert!(refreshed.speech.is_empty());
    }
}
