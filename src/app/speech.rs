//! Speech cleanup and cut review in the Audio inspector.
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::thread::JoinHandle;

use egui::{Align, Color32, CornerRadius, RichText, Sense, Stroke, Ui, vec2};

use super::editor::{Deferred, Editor, Selection, Tab};
use super::theme::{self, pal};
use super::widgets::{caption, fmt_time, switch};
use crate::engine::cleanup::review;
use crate::fillers::{self, Draft};
use crate::project::model::Timeline;

struct Job {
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
    pub(super) notice: Option<String>,
    pub(super) clean: bool,
    pub(super) copied_until: f64,
}

impl State {
    pub(super) fn key_changed(&mut self) {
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
    match action {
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
                let mut draft = ed.project.clone();
                let count =
                    crate::engine::cleanup::transcript::reapply(&mut draft.timeline, duration);
                if count > 0 {
                    ed.commit(draft);
                } else {
                    ed.speech.notice = Some("No saved cuts available.".into());
                }
                return;
            }
            ed.pause();
            ed.speech.reset_review();
            ed.fresh = false;
            let pkg = ed.package.clone();
            let snapshot = ed.project.clone();
            let cancel = Arc::new(AtomicBool::new(false));
            ed.speech.job = Some(Job {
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
        Action::Listen(i) => {
            let tl = &ed.project.timeline;
            let Some(mark) = tl.speech.get(i) else { return };
            let at = mark.playback(tl, &ed.preview.scene.map);
            let stop = ed.speech.focus == Some(i) && ed.speech.stop_at.is_some();
            ed.pause();
            ed.selection = Selection::None;
            if ed.tab != Tab::Transcript {
                ed.tab = Tab::Audio;
            }
            ed.speech.focus = Some(i);
            ed.speech.scroll_list = true;
            ed.speech.scroll_timeline = true;
            if !stop {
                ed.seek(at - 1100.);
                ed.toggle_play();
                ed.speech.stop_at = Some((at + 1100.).min(ed.duration()));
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
                // Keep unrelated changes (e.g. background) made during analysis.
                ed.edit(|p| p.timeline = draft.project.timeline);
                ed.selection = Selection::None;
                ed.tab = Tab::Transcript;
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

fn waveform(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(vec2(23., 22.), Sense::hover());
    for (i, h) in [3., 6., 10., 5., 8., 3.].into_iter().enumerate() {
        let c = rect.left_center() + vec2(1. + 4. * i as f32, 0.);
        ui.painter().line_segment(
            [c - vec2(0., h), c + vec2(0., h)],
            Stroke::new(2., theme::accent()),
        );
    }
}

pub fn panel(ui: &mut Ui, ed: &mut Editor) {
    let tl = &ed.project.timeline;
    let active = !tl.speech.is_empty();
    let has_voice = !tl.voiceovers.is_empty();
    let available = has_voice || ed.rec.meta.mic.is_some();
    let busy = ed.speech.busy();
    let enabled = ed.voice.is_none() && ed.export.running.is_none();
    let palette = pal(ui);
    let mut action = None;
    if ui.min_rect().height() > 0.0 {
        ui.add_space(6.);
    }
    egui::Frame::new().fill(palette.control).corner_radius(CornerRadius::same(10))
        .stroke(Stroke::new(0.5,palette.control_border)).inner_margin(11.).show(ui,|ui|{
        ui.set_width(ui.available_width());
        ui.allocate_ui_with_layout(vec2(ui.available_width(), theme::CONTROL_H), egui::Layout::left_to_right(Align::Center), |ui|{
            waveform(ui);
            ui.label(RichText::new("Remove fillers").font(theme::semibold(13.)));
            ui.with_layout(egui::Layout::right_to_left(Align::Center),|ui|{
                let mut on=active||busy;
                ui.add_enabled_ui(enabled && (available||active),|ui|{
                    if switch(ui,if busy{"Cancel cleanup"}else{"Remove fillers"},&mut on).changed(){
                        action=Some(if busy{Action::Cancel}else if active{Action::RestoreAll}else{Action::Start});
                    }
                    if active && !busy
                        && ui.add(egui::Button::new(RichText::new("Re-analyse").size(11.)))
                            .on_hover_text("Replace current speech cuts. Sends narration to Mistral if it isn’t cached.")
                            .clicked()
                    {
                        action=Some(Action::Reanalyze);
                    }
                });
            });
        });
        ui.add_space(4.);
        if busy{
            ui.horizontal(|ui|{
                ui.add(egui::Spinner::new().size(13.));
                caption(ui,"Analyzing speech…");
                if ui.small_button("Cancel").clicked(){action=Some(Action::Cancel);}
            });
        }else if active{
            let summary=review::summary(tl);
            ui.label(RichText::new(if tl.speech[0].voice_id.is_some(){format!("{summary} of narration")}else{summary})
                .font(theme::semibold(12.)).color(palette.text));
            caption(ui,"Play a cut to review it. Restore brings the original audio back.");
            ui.add_space(4.);
            ui.separator();
            egui::ScrollArea::vertical().id_salt("speech-joins").max_height(220.).auto_shrink([false,true]).show(ui,|ui|{
                for (i,mark) in tl.speech.iter().enumerate(){
                    let at=mark.playback(tl,&ed.preview.scene.map);
                    let selected=ed.speech.focus==Some(i);
                    let playing=selected && ed.speech.stop_at.is_some();
                    let tint=if selected{theme::accent().gamma_multiply(0.15)}else{Color32::TRANSPARENT};
                    let frame=egui::Frame::new().fill(tint).corner_radius(6.).inner_margin(4.).show(ui,|ui|{
                        ui.horizontal(|ui|{
                            if ui.add_enabled(enabled,egui::Button::new(if playing{"⏸"}else{"▶"}).min_size(vec2(24.,24.)))
                                .on_hover_text("Listen across this cut").clicked(){action=Some(Action::Listen(i));}
                            let width=(ui.available_width()-69.).max(70.);
                            ui.allocate_ui_with_layout(vec2(width,32.),egui::Layout::top_down(Align::Min),|ui|{
                                ui.set_max_width(width);
                                ui.spacing_mut().item_spacing.y=2.;
                                let text=RichText::new(format!("{}  {}",i+1,mark.words)).font(theme::semibold(12.));
                                let label=egui::Label::new(text).sense(Sense::click());
                                let label=if selected{label.wrap()}else{label.truncate()};
                                if ui.add(label).on_hover_text(&mark.words).clicked(){action=Some(Action::Listen(i));}
                                caption(ui,&format!("{}   −{:.1} s",fmt_time(at),mark.saved_ms(tl)/1000.));
                            });
                            ui.with_layout(egui::Layout::right_to_left(Align::Center),|ui|{
                                if ui.add_enabled(enabled,egui::Button::new(RichText::new("Restore").size(11.)))
                                    .on_hover_text("Put this phrase back").clicked(){action=Some(Action::Restore(i));}
                            });
                        });
                    });
                    if selected && ed.speech.scroll_list {
                        frame.response.scroll_to_me(Some(Align::Center));
                        ed.speech.scroll_list=false;
                    }
                }
            });
        }else if crate::engine::cleanup::transcript::covers_narration(tl){
            caption(ui,"Turn on to reapply saved cuts offline.");
        }else if !available{
            caption(ui,"Record a voice-over or use a recording with microphone audio.");
        }else{
            caption(ui,if has_voice{"Sends full voice-overs to Mistral. Only narration is shortened."}
                else{"Sends the full microphone track to Mistral. Cuts shorten video and audio together."});
        }
        if let Some(note)=&ed.speech.notice{
            ui.add_space(4.);
            ui.label(RichText::new(note).size(11.5).color(palette.text));
            if note.contains("MISTRAL_API_KEY") || note.contains("HTTP 401") || note.contains("Keychain"){
                super::key_settings::button(ui);
            }
        }
    });
    ui.add_space(6.);
    if let Some(act) = action {
        ed.deferred = Some(Deferred::Speech(act));
    }
}
