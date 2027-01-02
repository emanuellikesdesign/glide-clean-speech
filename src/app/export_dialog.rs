//! Task-focused export dialog on the shared modal: aligned fields, quiet
//! labels, grouped notes, and distinct settings, progress, success and
//! failure states.

use std::path::PathBuf;
use std::sync::atomic::Ordering;

use egui::{Align, Layout, Sense, Ui, vec2};

use super::editor::{Editor, res_label};
use super::theme::{self, pal};
use super::widgets::modal::{Action, Modal};
use super::widgets::{self, Icon};
use crate::export::Stats;
use crate::project::model::{Codec, ExportSettings, Quality};

/// Content height of a labeled field: the caption, the detail gap and the control.
const FIELD_H: f32 = theme::CAPTION_LINE_H + theme::DETAIL_GAP + theme::CONTROL_H;
const CODEC_ERROR: &str = "Choose HEVC or reduce resolution (H.264 max: 4096×2304).";
const SPEECH_BUSY: &str = "Analyzing speech… Export will be available when cleanup finishes.";
const EXPORTING: &str = "The export is running. This window stays open until it finishes or you cancel it.";

/// The first action sits on the left of the row: Cancel, Close, Export again,
/// or Cancel export while a job runs. The primary action sits on the right.
const FIRST: usize = 0;

type ExportResult = Result<(PathBuf, Stats), String>;

pub fn show(ctx: &egui::Context, ed: &mut Editor) {
    let running = ed.export.running.is_some();
    let result = ed.export.result.clone();
    let mut status = None;
    let (title, actions) = if running {
        ("Exporting", vec![Action::destructive("Cancel export")])
    } else {
        match result {
            Some(Ok(_)) => ("Export complete", vec![Action::secondary("Export again"), Action::primary("Done")]),
            Some(Err(_)) => ("Export failed", vec![Action::secondary("Close"), Action::primary("Retry")]),
            None => {
                let mut export = Action::primary(format!("Export {}", format_name(&ed.project.export)));
                if let Some(error) = codec_error(ed, &ed.project.export) {
                    export = export.disabled(error);
                } else if ed.speech.busy() {
                    export = export.disabled(SPEECH_BUSY);
                    status = Some(SPEECH_BUSY.to_owned());
                }
                ("Export", vec![Action::secondary("Cancel"), export])
            }
        }
    };
    let mut modal = Modal::new(egui::Id::new("export-dialog"), title).closable(!running).actions(actions);
    if let Some(status) = status {
        modal = modal.status(status);
    } else if running {
        modal = modal.status(EXPORTING);
    }
    let out = modal.show(ctx, |ui| {
        let max_content_h = (ctx.content_rect().height() - 220.0).clamp(120.0, 480.0);
        let area = egui::ScrollArea::vertical()
            .id_salt("export-content")
            .max_height(max_content_h)
            .auto_shrink([false, true]);
        widgets::scroll_with_fades_on(ui, area, false, pal(ui).popover, |ui, _| content(ui, ed));
    });

    let mut close = false;
    match out.action {
        // While a job runs, Cancel export is the only action.
        Some(FIRST) if running => {
            if let Some(run) = &ed.export.running {
                run.cancel.store(true, Ordering::SeqCst);
            }
        }
        Some(FIRST) => match result {
            // Export again returns to the settings.
            Some(Ok(_)) => ed.export.result = None,
            _ => close = true,
        },
        // Done closes; Export and Retry start a job.
        Some(_) if !matches!(result, Some(Ok(_))) => ed.start_export(),
        Some(_) => close = true,
        None => {}
    }
    if out.closed || close {
        ed.export.open = false;
        ed.export.result = None;
    }
}

fn content(ui: &mut Ui, ed: &mut Editor) {
    if ed.export.running.is_some() {
        progress(ui, ed);
    } else if let Some(result) = ed.export.result.clone() {
        result_panel(ui, &result);
    } else {
        settings(ui, ed);
    }
}

#[derive(Clone, Copy)]
enum Field {
    Codec,
    Resolution,
    FrameRate,
    Quality,
    TargetSize,
    KeyframeInterval,
    AudioBitrate,
}

fn shows_encoder_controls(s: &ExportSettings) -> bool {
    matches!(s.codec, Codec::H264 | Codec::Hevc)
}

fn settings(ui: &mut Ui, ed: &mut Editor) {
    let mut s = ed.project.export;
    field_pair(ui, &mut s, Field::Resolution, Field::FrameRate);
    if s.codec == Codec::Prores {
        field(ui, &mut s, Field::Codec, ui.available_width());
    } else {
        let right = if s.target_mb.is_some() { Field::TargetSize } else { Field::Quality };
        field_pair(ui, &mut s, Field::Codec, right);
    }
    if let Some(error) = codec_error(ed, &s) {
        note(ui, error);
    }
    if s.fits_size() {
        let mut fit = s.target_mb.is_some();
        if widgets::toggle_row(ui, "Fit to file size", &mut fit) {
            s.target_mb = fit.then_some(10);
        }
    }
    if shows_encoder_controls(&s) {
        field_pair(ui, &mut s, Field::KeyframeInterval, Field::AudioBitrate);
    }
    widgets::panel_divider(ui);
    summary(ui, ed, &s);
    widgets::panel_divider(ui);
    if s != ed.project.export {
        let mut draft = ed.project.clone();
        draft.export = s;
        ed.commit(draft);
    }
}

fn field_pair(ui: &mut Ui, s: &mut ExportSettings, left: Field, right: Field) {
    ui.horizontal(|ui| {
        let width = (ui.available_width() - theme::GROUP_GAP) / 2.0;
        field(ui, s, left, width);
        field(ui, s, right, width);
    });
}

/// A secondary label above a full-width control. The fixed row height keeps
/// the 16 pt caption, 4 pt detail gap and 30 pt control in a strict ratio.
fn field(ui: &mut Ui, s: &mut ExportSettings, kind: Field, width: f32) {
    ui.allocate_ui_with_layout(vec2(width, FIELD_H), Layout::top_down(Align::Min), |ui| {
        ui.spacing_mut().item_spacing.y = theme::DETAIL_GAP;
        let p = pal(ui);
        let label = match kind {
            Field::Codec => "Codec",
            Field::Resolution => "Resolution",
            Field::FrameRate => "Frame rate",
            Field::Quality => "Quality",
            Field::TargetSize => "Target size",
            Field::KeyframeInterval => "Keyframe interval",
            Field::AudioBitrate => "Audio bitrate",
        };
        ui.label(theme::text(theme::TypeRole::Caption, label, p.secondary));
        match kind {
            Field::Codec => {
                let options = [(Codec::H264, "H.264"), (Codec::Hevc, "HEVC"), (Codec::Prores, "ProRes")];
                let selected = options.iter().find(|(c, _)| *c == s.codec).unwrap().1;
                widgets::combo_box(ui, "codec", width, selected).show_ui(ui, |ui| {
                    for (codec, label) in options {
                        widgets::selectable_value(ui, &mut s.codec, codec, label);
                    }
                });
            }
            Field::Resolution => {
                let heights: &[u32] = &ExportSettings::HEIGHTS;
                let width = ui.available_width();
                widgets::combo_box(ui, "res", width, res_label(s.height)).show_ui(ui, |ui| {
                    for h in heights {
                        widgets::selectable_value(ui, &mut s.height, *h, &res_label(*h));
                    }
                });
            }
            Field::FrameRate => {
                let rates: &[u32] = &ExportSettings::FPS;
                let width = ui.available_width();
                widgets::combo_box(ui, "fps", width, format!("{} fps", s.fps)).show_ui(ui, |ui| {
                    for f in rates {
                        widgets::selectable_value(ui, &mut s.fps, *f, &format!("{f} fps"));
                    }
                });
            }
            Field::Quality => {
                let width = ui.available_width();
                widgets::combo_box(ui, "q", width, s.quality.label()).show_ui(ui, |ui| {
                    let options: &[Quality] = &Quality::ALL;
                    for q in options {
                        widgets::selectable_value(ui, &mut s.quality, *q, q.label());
                    }
                });
            }
            Field::TargetSize => {
                if let Some(mb) = s.target_mb.as_mut() {
                    let width = ui.available_width();
                    widgets::integer_input(ui, mb, 1..=4000, " MB", Some(width));
                }
            }
            Field::KeyframeInterval => {
                let width = ui.available_width();
                widgets::integer_input(ui, &mut s.keyframe_interval_secs, 1..=60, " s", Some(width));
            }
            Field::AudioBitrate => {
                let mut kbps = s.encoder_audio_bitrate() / 1000;
                let width = ui.available_width();
                let response = widgets::integer_input(ui, &mut kbps, ExportSettings::AAC_KBPS, " kbps", Some(width));
                if response.changed() {
                    s.audio_bitrate = kbps * 1000;
                }
            }
        }
    });
}

pub(crate) fn codec_error(ed: &Editor, s: &ExportSettings) -> Option<&'static str> {
    let (w, h) = ed.preview.scene.sizes.render_size(s.height);
    (s.codec_for(w, h) != s.codec).then_some(CODEC_ERROR)
}

fn file_details(ui: &mut Ui, path: &std::path::Path, size: &str, details: &str) {
    let p = pal(ui);
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = theme::DETAIL_GAP;
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        ui.add(egui::Label::new(theme::text(theme::TypeRole::Heading, name, p.text)).truncate())
            .on_hover_text(path.to_string_lossy());
        widgets::caption(ui, &format!("{size}  ·  {details}"));
    });
}

fn summary(ui: &mut Ui, ed: &Editor, s: &ExportSettings) {
    let (rw, rh) = ed.preview.scene.sizes.render_size(s.height);
    let (w, h) = crate::export::output_size(&ed.preview.scene.sizes, s);
    let seconds = ed.duration() / 1000.0;
    let mb = s.estimate_mb(w, h, seconds);
    let path = crate::export::default_output(&ed.package.root, s);
    let size = if mb < 1.0 { format!("≈ {:.0} KB", (mb * 1000.0).max(1.0)) } else { format!("≈ {mb:.1} MB") };
    let mut details = format!("{w} × {h}  ·  {seconds:.1} s");
    let count = ed.project.timeline.speech.len();
    if count > 0 {
        details.push_str(&format!("  ·  {count} speech cut{}", if count == 1 { "" } else { "s" }));
    }
    file_details(ui, &path, &size, &details);
    if s.fits_size() && s.target_mb.is_some_and(|target| mb > target as f64) {
        note(ui, "The estimated size exceeds your target. Raise the target or lower the audio bitrate.");
    }
    if (w, h) != (rw, rh) {
        note(ui, &format!("This Mac’s encoder reduces {rw} × {rh} to {w} × {h}."));
    }
}

fn note(ui: &mut Ui, text: &str) {
    let p = pal(ui);
    let width = ui.available_width();
    let text_width = (width - 16.0 - theme::ROW_GAP).max(1.0);
    let mut job = theme::layout_job(theme::TypeRole::Caption, text, p.text, text_width);
    job.wrap.break_anywhere = true;
    let text_h = ui.fonts_mut(|fonts| fonts.layout_job(job.clone())).size().y;
    ui.allocate_ui_with_layout(
        vec2(width, text_h.max(16.0)),
        Layout::left_to_right(Align::Min),
        |ui| {
            ui.spacing_mut().item_spacing.x = theme::ROW_GAP;
            let (rect, _) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
            Icon::TriangleExclamation.paint(ui, rect.center(), 16.0, p.accent_text);
            // Horizontal layouts default to Extend, which discards the job's wrap width.
            ui.add(egui::Label::new(job).wrap());
        },
    );
}

fn progress(ui: &mut Ui, ed: &Editor) {
    let s = ed.project.export;
    summary(ui, ed, &s);
    let Some(run) = &ed.export.running else { return };
    let fraction = run.progress();
    let p = pal(ui);
    ui.horizontal(|ui| {
        let elapsed = run.started.elapsed().as_secs_f64();
        if run.cancel.load(Ordering::Relaxed) {
            widgets::caption(ui, "Cancelling…");
        } else if fraction > 0.02 {
            widgets::caption(ui, &format!("About {:.0} s left", elapsed / fraction - elapsed));
        } else {
            widgets::caption(ui, "Preparing the encoder…");
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            widgets::caption(ui, &format!("{:.0}%", fraction * 100.0));
        });
    });
    ui.add(
        egui::ProgressBar::new(fraction as f32)
            .fill(p.accent_line)
            .desired_width(ui.available_width())
            .desired_height(theme::ROW_GAP),
    );
}

fn result_panel(ui: &mut Ui, result: &ExportResult) {
    match result {
        Ok((path, stats)) => {
            file_details(ui, path, &format!("{:.1} MB", stats.bytes as f64 / 1e6),
                &format!("{} × {}  ·  {:.1} s  ·  {:.1}× real time", stats.width, stats.height, stats.video_seconds, stats.speed()));
            let old_spacing = ui.spacing().item_spacing.x;
            ui.spacing_mut().item_spacing.x = theme::ROW_GAP;
            ui.columns(3, |cols| {
                let size = vec2(cols[0].available_width(), theme::CONTROL_H);
                if cols[0].add_sized(size, egui::Button::new("Show in Finder")).clicked() {
                    super::macos::reveal(path);
                }
                let size = vec2(cols[1].available_width(), theme::CONTROL_H);
                if cols[1].add_sized(size, egui::Button::new("Copy")).on_hover_text("Copy the file to the clipboard").clicked() {
                    super::macos::copy_file(path);
                }
                let size = vec2(cols[2].available_width(), theme::CONTROL_H);
                if cols[2].add_sized(size, egui::Button::new("Open")).clicked() {
                    super::macos::open(path);
                }
            });
            ui.spacing_mut().item_spacing.x = old_spacing;
        }
        Err(error) => {
            note(ui, error);
        }
    }
}

fn format_name(s: &ExportSettings) -> &'static str {
    match s.codec {
        Codec::Prores => "MOV",
        _ => "MP4",
    }
}

#[cfg(test)]
mod tests;
