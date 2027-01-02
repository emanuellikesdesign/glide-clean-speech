//! Only new input enters the field. Saved credentials stay in Keychain.
use super::widgets::modal::{Action, Modal};
use super::{theme, widgets};
use crate::mistral_key::{STORE, Store};
use anyhow::{Result, bail};
use egui::{Id, Key, Margin, Modifiers, Stroke, Ui, vec2};
use zeroize::{Zeroize, Zeroizing};

// Four equal columns, with the last two reserved for footer actions.
const COL: f32 = 96.;
const WIDTH: f32 = 4. * COL + 3. * theme::ROW_GAP;
const FIELD_INSET: f32 = 8.;
fn modal_id() -> Id {
    Id::new("mistral-settings")
}

fn request_id() -> Id {
    Id::new("open-mistral-settings")
}

pub fn button(ui: &mut Ui) {
    if ui.button("Settings").clicked() {
        request(ui.ctx());
    }
}

/// Inline actions open the same modal.
pub(super) fn request(ctx: &egui::Context) {
    ctx.data_mut(|d| d.insert_temp(request_id(), true));
}

pub fn request_on_click(response: egui::Response) {
    if response.clicked() {
        request(&response.ctx);
    }
}

#[derive(Clone, Copy, Default, PartialEq)]
enum Mode {
    #[default]
    View,
    Replace,
    Remove,
}

/// What an action in the modal's action row did.
#[derive(Debug, PartialEq)]
enum Outcome {
    /// The modal stays open.
    Stay,
    /// The modal should close.
    Close,
    /// A key was saved or removed. The modal stays open.
    Changed,
}

pub struct Dialog {
    store: Store<'static>,
    input: Zeroizing<String>,
    saved: bool,
    mode: Mode,
    focus: bool,
    reveal: bool,
    environment_override: bool,
    error: Option<String>,
    removed: bool,
}

impl Dialog {
    fn new() -> Self {
        Self {
            store: STORE,
            input: Zeroizing::new(String::new()),
            saved: false,
            mode: Mode::View,
            focus: true,
            reveal: false,
            environment_override: false,
            error: None,
            removed: false,
        }
    }

    fn open() -> Self {
        let mut dialog = Self::new();
        dialog.environment_override = std::env::var_os("MISTRAL_API_KEY").is_some();
        match dialog.store.present() {
            Ok(saved) => dialog.saved = saved,
            Err(e) => dialog.error = Some(format!("{e:#}")),
        }
        dialog
    }

    pub(crate) fn preview(state: &str) -> Result<Self> {
        let mut dialog = Self::new();
        dialog.saved = matches!(
            state,
            "saved" | "success" | "override" | "replace" | "remove"
        );
        match state {
            "empty" | "saved" | "success" => {}
            "override" => dialog.environment_override = true,
            "replace" => dialog.mode = Mode::Replace,
            "remove" => dialog.mode = Mode::Remove,
            "error" => {
                dialog.error =
                    Some("Couldn’t save the key. Unlock your login Keychain and try again.".into())
            }
            _ => bail!("unknown key settings preview: {state}"),
        }
        Ok(dialog)
    }

    fn reset(&mut self, mode: Mode) {
        self.input.zeroize();
        self.reveal = false;
        self.focus = true;
        self.error = None;
        self.removed = false;
        self.mode = mode;
    }

    fn editing(&self) -> bool {
        !self.saved || self.mode == Mode::Replace
    }

    fn title(&self) -> &'static str {
        if self.mode == Mode::Remove {
            "Remove Mistral API key?"
        } else {
            "Mistral API key"
        }
    }

    fn description(&self) -> &'static str {
        if self.mode == Mode::Remove {
            "This removes the key from macOS Keychain for both the app and CLI. Your edits stay intact. The key stays valid at Mistral."
        } else {
            "When you remove fillers, Glide sends narration to Mistral for transcription and cut suggestions. Mistral bills your account."
        }
    }

    /// The action row. Removing a key is never the primary action: Cancel is.
    fn actions(&self) -> Vec<Action> {
        match self.mode {
            Mode::Remove => vec![Action::destructive("Remove key"), Action::primary("Cancel")],
            Mode::Replace => vec![Action::secondary("Cancel"), self.save_action()],
            Mode::View if self.saved => vec![Action::destructive("Remove…"), Action::primary("Done")],
            Mode::View => vec![Action::secondary("Cancel"), self.save_action()],
        }
    }

    /// Save key, or Replace key when one is saved. Until there is input, the
    /// action stays visible and says why it waits.
    fn save_action(&self) -> Action {
        let label = if self.saved { "Replace key" } else { "Save key" };
        if self.input.trim().is_empty() {
            Action::primary(label).disabled("Paste your Mistral API key first")
        } else {
            Action::primary(label)
        }
    }

    /// Run the action at `index` of [`Self::actions`]. Enter runs the last
    /// one, the primary action.
    fn act(&mut self, index: usize) -> Outcome {
        match (self.mode, index) {
            // Remove key confirms; Remove… asks for it.
            (Mode::Remove, 0) => match self.store.remove() {
                Ok(()) => {
                    self.reset(Mode::View);
                    self.saved = false;
                    self.removed = true;
                    Outcome::Changed
                }
                Err(e) => {
                    self.error = Some(format!("{e:#}"));
                    Outcome::Stay
                }
            },
            (Mode::Remove, _) => {
                self.reset(Mode::View);
                Outcome::Stay
            }
            (Mode::View, 0) if self.saved => {
                self.reset(Mode::Remove);
                Outcome::Stay
            }
            // Cancel leaves replacement for a saved key and closes otherwise.
            (_, 0) => {
                if self.saved {
                    self.reset(Mode::View);
                    Outcome::Stay
                } else {
                    Outcome::Close
                }
            }
            // Done.
            (_, _) if !self.editing() => Outcome::Close,
            // Save key or Replace key. Without input the action is disabled.
            (_, _) => self.save(),
        }
    }

    fn save(&mut self) -> Outcome {
        if self.input.trim().is_empty() {
            return Outcome::Stay;
        }
        match self.store.save(&self.input) {
            Ok(()) => {
                self.reset(Mode::View);
                self.saved = true;
                Outcome::Changed
            }
            Err(e) => {
                self.error = Some(format!("{e:#}"));
                Outcome::Stay
            }
        }
    }

    fn field(&mut self, ui: &mut Ui) {
        let field_label = if self.saved { "New API key" } else { "API key" };
        let label = widgets::menu_section(ui, field_label);
        ui.horizontal(|ui| {
            let p = theme::pal(ui);
            let field_width = WIDTH - COL - theme::ROW_GAP;
            let radius = egui::CornerRadius::same(7);
            // One outer frame owns the fill and border; the inner editor has no frame.
            let frame = egui::Frame::new()
                .fill(p.field)
                .corner_radius(radius)
                .inner_margin(Margin::symmetric(FIELD_INSET as i8, 0))
                .show(ui, |ui| {
                    widgets::singleline_text_edit(&mut *self.input)
                        .frame(egui::Frame::NONE)
                        .margin(Margin::ZERO)
                        .password(!self.reveal)
                        .hint_text("Paste your Mistral API key")
                        .desired_width(field_width - 2. * FIELD_INSET)
                        .min_size(vec2(field_width - 2. * FIELD_INSET, theme::CONTROL_H))
                        .show(ui)
                });
            let frame_rect = frame.response.rect;
            let mut field = frame.inner;
            let _ = (*field.response).clone().labelled_by(label.id);
            field.state.clear_undoer();
            if self.focus {
                field.response.request_focus();
                self.focus = false;
            }
            let border = if field.response.has_focus() {
                Stroke::new(1.5, p.accent_line)
            } else {
                Stroke::new(1., p.control_border)
            };
            ui.painter()
                .rect_stroke(frame_rect, radius, border, egui::StrokeKind::Inside);
            if field.response.changed() {
                self.error = None;
                self.removed = false;
            }
            if ui
                .add_enabled(
                    !self.input.is_empty(),
                    egui::Button::new(if self.reveal { "Hide" } else { "Show" })
                        .min_size(vec2(COL, theme::CONTROL_H)),
                )
                .clicked()
            {
                self.reveal = !self.reveal;
            }
        });
        widgets::caption(
            ui,
            if self.removed {
                "Key removed from macOS Keychain."
            } else if self.saved {
                "Saving replaces the key in macOS Keychain for the app and CLI."
            } else {
                "Glide saves the key in macOS Keychain and checks it on first use."
            },
        );
    }

    fn content(&mut self, ui: &mut Ui) {
        if self.environment_override {
            widgets::gap(ui, theme::GROUP_GAP);
            ui.label(theme::text(theme::TypeRole::Heading, "Using MISTRAL_API_KEY", theme::pal(ui).text));
            widgets::caption(
                ui,
                "The environment variable takes priority. Changes here only affect Keychain.",
            );
        }
        // Removing asks only for a confirmation.
        if self.mode != Mode::Remove {
            widgets::gap(ui, theme::GROUP_GAP);
            if self.editing() {
                self.field(ui);
            } else {
                widgets::control_row(ui, "Saved in macOS Keychain", theme::CONTROL_H, |ui| {
                    if ui.add_sized(vec2(COL, theme::CONTROL_H), egui::Button::new("Replace…")).clicked() {
                        self.reset(Mode::Replace);
                    }
                });
                widgets::caption(
                    ui,
                    if self.removed {
                        "Key removed from macOS Keychain."
                    } else {
                        "Saving replaces the key in macOS Keychain for the app and CLI."
                    },
                );
            }
        }
        if let Some(error) = &self.error {
            widgets::gap(ui, theme::ROW_GAP);
            let area = egui::ScrollArea::vertical()
                .id_salt("keychain-error")
                .max_height(96.0)
                .auto_shrink([false, true]);
            let surface = theme::pal(ui).popover;
            let warning = theme::pal(ui).warning;
            widgets::scroll_with_fades_on(ui, area, false, surface, |ui, _| {
                let mut job = theme::layout_job(theme::TypeRole::Body, error.as_str(), warning, ui.available_width());
                job.wrap.break_anywhere = true;
                ui.add(egui::Label::new(job));
            });
        }
    }
}

/// Return true after a successful save or removal.
pub fn show(ui: &mut Ui, dialog: &mut Option<Dialog>, available: bool) -> bool {
    show_with(ui, dialog, available, Dialog::open)
}

fn show_with(ui: &mut Ui, dialog: &mut Option<Dialog>, available: bool, load: impl FnOnce() -> Dialog) -> bool {
    let ctx = ui.ctx().clone();
    let requested = ctx
        .data_mut(|data| data.remove_temp::<bool>(request_id()).unwrap_or(false))
        || ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::Comma));
    if !available {
        *dialog = None;
        return false;
    }
    if requested && dialog.is_none() {
        *dialog = Some(load());
    }
    let Some(state) = dialog else { return false };
    let out = Modal::new(modal_id(), state.title())
        .description(state.description())
        .actions(state.actions())
        .show(&ctx, |ui| state.content(ui));
    let mut close = out.closed;
    let mut changed = false;
    if let Some(index) = out.action {
        match state.act(index) {
            Outcome::Stay => {}
            Outcome::Close => close = true,
            Outcome::Changed => changed = true,
        }
    }
    if close {
        *dialog = None;
    }
    changed
}

#[cfg(test)]
mod tests;
