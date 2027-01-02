//! The teleprompter script: its badges, how long it takes to read, and the
//! focused editor that covers the canvas.

use egui::text::{CCursor, LayoutJob, TextFormat};
use egui::widgets::text_edit::TextEditOutput;
use egui::{Align2, Color32, CornerRadius, FontId, Galley, Layout, Rect, RichText, Sense, Stroke, Ui, pos2, vec2};

use super::super::{panel, theme::{self, pal}, widgets};
use super::TeleprompterSettings;
use crate::engine::prompter::{Mark, MarkKind, Script, format_duration};

/// Fill of a pause badge: dark enough for white letters.
pub(crate) const PAUSE_BADGE: Color32 = Color32::from_rgb(0x64, 0x64, 0x69);
/// Fill of a slow or fast badge.
pub(crate) const PACE_BADGE: Color32 = Color32::from_rgb(0x25, 0x63, 0xeb);
pub(crate) const BADGE_TEXT: Color32 = Color32::WHITE;

/// The fill of a script badge.
pub(crate) fn badge_fill(mark: &Mark) -> Color32 {
    if matches!(mark.kind, MarkKind::Pause(_)) { PAUSE_BADGE } else { PACE_BADGE }
}

/// Text size of a script editor, in points.
#[derive(Clone, Copy, PartialEq)]
pub(super) struct FieldLook {
    pub size: f32,
    /// Rows an empty editor shows.
    pub rows: usize,
    /// Where the cursor starts when the editor takes focus.
    pub at_end: bool,
}

pub(super) const SMALL_FIELD: FieldLook = FieldLook { size: 13.0, rows: 17, at_end: false };
const FOCUSED_FIELD: FieldLook = FieldLook { size: 20.0, rows: 40, at_end: true };
fn focus_edit_id() -> egui::Id {
    egui::Id::new("script-focus-editor")
}

fn focus_text_id() -> egui::Id {
    egui::Id::new("script-focus-editor-text")
}

/// Whether the focused editor is open, when it opened, and when the script
/// panel was last drawn. The editor closes by itself once the panel goes
/// away, so it never reappears over a view the reader has left.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Focus {
    open: bool,
    opened: u64,
    frame: u64,
}

fn focus_id() -> egui::Id {
    egui::Id::new("script-focus")
}

/// The script field: a 294 pt pad with the script in it, its markup shown
/// as badges. Returns whether the script changed, and whether the field
/// has focus.
pub(super) fn field(ui: &mut Ui, tp: &mut TeleprompterSettings) -> (bool, bool) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 294.), Sense::hover());
    panel::pad(ui, rect);
    let surface = pal(ui).field;
    let mut editor = ui.new_child(egui::UiBuilder::new().max_rect(rect.shrink(12.)));
    let area = egui::ScrollArea::vertical().id_salt("script-text").auto_shrink(false);
    let mut changed = false;
    let mut focused = false;
    widgets::scroll_with_fades_on(&mut editor, area, false, surface, |ui, _| {
        edit(ui, &mut tp.script, SMALL_FIELD, ui.id().with("script-text"), |response, has_focus| {
            changed = response.changed();
            focused = has_focus;
        });
    });
    if focused {
        ui.painter().rect_stroke(rect, 8, Stroke::new(1.5, pal(ui).accent_line), egui::StrokeKind::Inside);
    }
    (changed, focused)
}

/// The characters a text cursor spans, lowest first.
type Selection = (usize, usize);

/// The script's text cursor at the start of the frame, if the editor has one.
fn selection(ui: &Ui, id: egui::Id) -> Option<Selection> {
    egui::TextEdit::load_state(ui.ctx(), id).and_then(|state| state.cursor.char_range()).map(|r| {
        (r.primary.index.0.min(r.secondary.index.0), r.primary.index.0.max(r.secondary.index.0))
    })
}

/// Which badges show for a script: not the ones the cursor is in or that
/// text is selected across, since their markup is being edited.
fn shown(script: &Script, editing: Option<Selection>) -> Vec<bool> {
    script.marks().iter().map(|m| {
        let from = script.text[..m.start].chars().count();
        let until = script.text[..m.end].chars().count();
        !editing.is_some_and(|(lo, hi)| hi > from && lo < until)
    }).collect()
}

/// How each byte of a script is drawn: 0 text, 1 emphasized, 2 hidden
/// under a badge.
fn styles(script: &Script, shown: &[bool]) -> Vec<u8> {
    let mut style = vec![0u8; script.text.len()];
    for e in script.emphasis() {
        style[e.start..e.end].fill(1);
    }
    for (m, shown) in script.marks().iter().zip(shown) {
        if *shown {
            style[m.start..m.end].fill(2);
        }
    }
    style
}

/// A multiline script editor. Emphasized words are drawn in the accent
/// color, and each piece of markup is shown as a badge in its place. A
/// badge steps aside while the cursor is in it, so its markup can be edited.
fn edit(
    ui: &mut Ui,
    text: &mut String,
    look: FieldLook,
    id: egui::Id,
    report: impl FnOnce(&egui::Response, bool),
) {
    let editing = selection(ui, id);
    let font = FontId::proportional(look.size);
    let field_font = font.clone();
    let color = pal(ui).text;
    let accent = pal(ui).accent_text;
    let strong = theme::semibold(look.size);
    let line_height = (look.size * 1.45).max(ui.fonts_mut(|f| f.row_height(&font)));
    let mut layouter = move |ui: &Ui, text: &dyn egui::TextBuffer, wrap_width: f32| {
        let text = text.as_str();
        let script = Script::parse(text);
        let style = styles(&script, &shown(&script, editing));
        let mut job = LayoutJob::simple(String::new(), font.clone(), color, wrap_width);
        // Hiding trailing spaces feels wrong while typing.
        job.keep_trailing_whitespace = true;
        let mut plain = TextFormat::simple(font.clone(), color);
        plain.line_height = Some(line_height);
        let mut emphasized = plain.clone();
        emphasized.font_id = strong.clone();
        emphasized.color = accent;
        let mut hidden = plain.clone();
        hidden.color = Color32::TRANSPARENT;
        let formats = [plain, emphasized, hidden];
        let mut at = 0;
        while at < text.len() {
            let kind = style[at];
            let end = (at..text.len()).find(|&b| style[b] != kind).unwrap_or(text.len());
            job.append(&text[at..end], 0.0, formats[usize::from(kind)].clone());
            at = end;
        }
        ui.fonts_mut(|f| f.layout_job(job))
    };
    let edit = egui::TextEdit::multiline(text)
        .id(id)
        .frame(egui::Frame::NONE)
        .desired_width(f32::INFINITY)
        .desired_rows(look.rows)
        .cursor_at_end(look.at_end)
        .hint_text(RichText::new("Type or paste your script…").color(pal(ui).secondary).font(field_font.clone()))
        .font(field_font)
        .layouter(&mut layouter);
    let output = edit.show(ui);
    // The text may have changed while this frame was edited; its badges follow it.
    let script = Script::parse(text);
    let shown = shown(&script, editing);
    let chars = |byte: usize| script.text[..byte].chars().count();
    let marks: Vec<(usize, usize, &Mark)> = script.marks().iter().map(|m| (chars(m.start), chars(m.end), m)).collect();
    paint_badges(ui, &marks, &shown, &output, look);
    report(&output.response, output.response.has_focus());
}

fn paint_badges(
    ui: &Ui,
    marks: &[(usize, usize, &Mark)],
    shown: &[bool],
    output: &TextEditOutput,
    look: FieldLook,
) {
    if marks.is_empty() {
        return;
    }
    let galley = &output.galley;
    // Glyph positions are relative to the galley, which starts at its left edge.
    let origin = output.galley_pos - vec2(galley.rect.left(), 0.0);
    let painter = ui.painter_at(output.text_clip_rect);
    let label_font = theme::semibold((look.size * 0.72).clamp(8.5, 13.0));
    let padding = look.size * 0.45;
    for ((from, until, mark), shown) in marks.iter().zip(shown) {
        if !shown {
            continue;
        }
        let label = painter.layout_no_wrap(mark.label(), label_font.clone(), BADGE_TEXT);
        let width = label.size().x + 2.0 * padding;
        for row in row_rects(galley, *from, *until) {
            let row = row.translate(origin.to_vec2());
            let height = (row.height() - 1.0).max(label.size().y + 4.0);
            let pill = Rect::from_center_size(row.center(), vec2(row.width().max(width) + 2.0, height));
            painter.rect_filled(pill, CornerRadius::same((height / 2.0) as u8), badge_fill(mark));
            painter.galley(pill.center() - label.size() / 2.0, label.clone(), BADGE_TEXT);
        }
    }
}

/// Where characters `from..until` of a galley are drawn: one rect per row,
/// since a line break can split a badge.
fn row_rects(galley: &Galley, from: usize, until: usize) -> Vec<Rect> {
    let start = galley.layout_from_cursor(CCursor::new(from));
    let end = galley.layout_from_cursor(CCursor::new(until));
    let mut rows = Vec::new();
    for index in start.row..=end.row {
        let Some(placed) = galley.rows.get(index) else { continue };
        let bounds = placed.rect();
        let left = if index == start.row { galley.pos_from_layout_cursor(&start).min.x } else { bounds.left() };
        let right = if index == end.row { galley.pos_from_layout_cursor(&end).min.x } else { bounds.right() };
        if right > left {
            rows.push(Rect::from_min_max(pos2(left, bounds.top()), pos2(right, bounds.bottom())));
        }
    }
    rows
}

/// How long the script takes to read: its words at the reading speed, plus
/// its pauses. Empty when there is nothing to read.
pub(super) fn estimate(script: &Script, wpm: f32) -> String {
    if script.is_empty() {
        return String::new();
    }
    let pauses = script.marks().iter().filter(|m| m.kind.pause_secs() > 0.0).count();
    let mut text = format!(
        "{} · about {} at {} words a minute",
        count(script.len(), "word"),
        format_duration(script.estimated_duration_secs(f64::from(wpm))),
        wpm.round(),
    );
    if pauses > 0 {
        text.push_str(&format!(" · {}", count(pauses, "pause")));
    }
    text
}

fn count(n: usize, word: &str) -> String {
    if n == 1 { format!("1 {word}") } else { format!("{n} {word}s") }
}

/// The button that opens the focused editor, at the right end of the
/// Script heading (`heading` is the heading's rect). Its right edge leaves
/// room for what ends at `before`.
pub(super) fn focus_button(ui: &mut Ui, before: f32, heading: Rect) -> bool {
    let label = "Focus";
    let font = theme::TypeRole::Body.font();
    let width = ui.painter().layout_no_wrap(label.to_owned(), font.clone(), Color32::PLACEHOLDER).size().x;
    let rect = Rect::from_min_max(pos2(before - width - 8.0, heading.bottom() - 15.0), pos2(before, heading.bottom()));
    let response = ui.interact(rect, ui.id().with("focus-script"), Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    if response.hovered() {
        ui.painter().rect_filled(rect, 4, pal(ui).hover);
    }
    ui.painter().text(rect.right_center() - vec2(4.0, 0.0), Align2::RIGHT_CENTER, label, font, pal(ui).secondary);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, "Focus script"));
    response.on_hover_text("Edit the script in a large editor").clicked()
}

/// The focused editor: the script in a large field over the canvas, with
/// its badges and how long it takes to read. Esc or Done returns to the
/// editor. Returns whether the script or its reading speed changed.
pub(super) fn focus_editor(ui: &mut Ui, tp: &mut TeleprompterSettings) -> bool {
    let ctx = ui.ctx();
    let frame = ctx.cumulative_frame_nr();
    let mut focus: Focus = ctx.data_mut(|d| d.get_temp(focus_id())).unwrap_or_default();
    if focus.open && frame > focus.frame + 1 {
        // The script panel wasn't drawn since the frame before this one.
        focus.open = false;
        ctx.memory_mut(|m| m.surrender_focus(focus_text_id()));
    }
    focus.frame = frame;
    ctx.data_mut(|d| d.insert_temp(focus_id(), focus));
    if !focus.open {
        return false;
    }

    let p = pal(ui);
    let mut changed = false;
    let content = ctx.content_rect();
    let width = (content.width() - 2.0 * theme::TASK_GAP).clamp(320.0, 880.0);
    let height = (content.height() - 2.0 * theme::TASK_GAP).max(FOCUSED_FIELD.size * 9.0);
    let footer = theme::CONTROL_H + 2.0 * theme::GROUP_GAP;
    let modal = egui::Modal::new(focus_edit_id())
        .frame(
            egui::Frame::new()
                .fill(p.popover)
                .corner_radius(CornerRadius::same(14))
                .inner_margin(theme::GROUP_GAP)
                .stroke(Stroke::new(1.0, p.control_border)),
        )
        .show(ctx, |ui| {
            ui.set_width(width);
            ui.set_min_height(height);
            ui.set_max_height(height);
            ui.spacing_mut().item_spacing = vec2(theme::DETAIL_GAP, theme::DETAIL_GAP);
            let top = ui.cursor().top();
            ui.horizontal(|ui| {
                ui.label(theme::text(theme::TypeRole::Title, "Script", p.text));
                ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.add_sized([72.0, theme::CONTROL_H], super::recording_button(ui, "Done")).clicked() {
                        ui.close();
                    }
                });
            });
            let estimate = estimate(&Script::parse(&tp.script), tp.wpm);
            if !estimate.is_empty() {
                ui.label(theme::text(theme::TypeRole::Body, estimate, p.secondary));
            }
            let editor_top = ui.cursor().top() + theme::ROW_GAP;
            let editor = Rect::from_min_size(
                pos2(ui.cursor().left(), editor_top),
                vec2(ui.available_width(), (top + height - editor_top - footer).max(FOCUSED_FIELD.size * 3.0)),
            );
            ui.painter().rect(editor, 8, p.field, Stroke::new(1.0, p.control_border), egui::StrokeKind::Inside);
            let surface = p.field;
            let area = egui::ScrollArea::vertical()
                .id_salt("script-focus-text")
                .max_height(editor.height() - 2.0 * theme::GROUP_GAP as f32)
                .auto_shrink([false, true]);
            ui.scope_builder(
                egui::UiBuilder::new().max_rect(editor.shrink(theme::GROUP_GAP as f32)),
                |ui| {
                    widgets::scroll_with_fades_on(ui, area, false, surface, |ui, _| {
                        edit(ui, &mut tp.script, FOCUSED_FIELD, focus_text_id(), |response, _| {
                            changed |= response.changed();
                        });
                    });
                },
            );
            if focus.opened == frame {
                // Typing goes straight into the script.
                ui.memory_mut(|m| m.request_focus(focus_text_id()));
            }
            let footer = Rect::from_min_size(
                pos2(editor.left(), editor.bottom() + theme::GROUP_GAP as f32),
                vec2(ui.available_width(), theme::CONTROL_H),
            );
            let speed = Rect::from_min_size(footer.right_top() - vec2(220.0, 0.0), vec2(220.0, footer.height()));
            ui.scope_builder(egui::UiBuilder::new().max_rect(speed), |ui| {
                let mut wpm = f64::from(tp.wpm);
                if widgets::scrub(ui, "Reading speed", &mut wpm, 80.0..=260.0, " wpm") {
                    tp.wpm = wpm as f32;
                    changed = true;
                }
            });
            let markup = ui.painter().layout_job(theme::layout_job(
                theme::TypeRole::Caption,
                "Markup: [pause 2], [slow] … [/slow], [fast] … [/fast], *word*",
                p.secondary,
                (speed.left() - footer.left() - theme::ROW_GAP).max(0.0),
            ));
            ui.painter().galley(footer.left_center() - vec2(0.0, markup.size().y / 2.0), markup, p.secondary);
        });
    // Esc closes the editor even when a tooltip is showing above it.
    let escape = modal.is_top_modal && ctx.input(|i| i.key_pressed(egui::Key::Escape));
    if escape || modal.should_close() {
        ctx.data_mut(|d| d.insert_temp(focus_id(), Focus { open: false, opened: frame, frame }));
        ctx.memory_mut(|m| m.surrender_focus(focus_text_id()));
    }
    changed
}

/// Opens the focused editor.
pub(in crate::app) fn open_focus(ui: &Ui) {
    let frame = ui.ctx().cumulative_frame_nr();
    ui.ctx().data_mut(|d| d.insert_temp(focus_id(), Focus { open: true, opened: frame, frame }));
}

