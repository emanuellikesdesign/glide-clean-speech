//! Only new input enters the field. Saved credentials stay in Keychain.
use super::widgets::modal::{Action, Modal};
use super::{theme, widgets};
use crate::mistral_key::{STORE, Store};
use anyhow::{Result, bail};
use egui::{Id, Key, Margin, Modifiers, Stroke, Ui, vec2};
use zeroize::{Zeroize, Zeroizing};

/// Room between the key field's edge and its text.
const FIELD_INSET: f32 = 8.;
fn modal_id() -> Id {
    Id::new("mistral-settings")
}

fn request_id() -> Id {
    Id::new("open-mistral-settings")
}

pub fn button(ui: &mut Ui) {
    if super::panel::action(ui, "Settings").clicked() {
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

/// What the dialog can be asked to do from its action row.
#[derive(Clone, Copy, Debug, PartialEq)]
enum KeyAction {
    RemoveKey,
    AskToRemove,
    AskToReplace,
    Save,
    Cancel,
    Done,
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

    /// The action row, left to right. Removing a key is never the primary
    /// action: Cancel is.
    fn actions(&self) -> Vec<(KeyAction, Action)> {
        match self.mode {
            Mode::Remove => vec![(KeyAction::RemoveKey, Action::destructive("Remove key")), (KeyAction::Cancel, Action::primary("Cancel"))],
            Mode::Replace => vec![(KeyAction::Cancel, Action::secondary("Cancel")), (KeyAction::Save, self.save_action())],
            Mode::View if self.saved => vec![
                (KeyAction::AskToRemove, Action::destructive("Remove…")),
                (KeyAction::AskToReplace, Action::secondary("Replace…")),
                (KeyAction::Done, Action::primary("Done")),
            ],
            Mode::View => vec![(KeyAction::Cancel, Action::secondary("Cancel")), (KeyAction::Save, self.save_action())],
        }
    }

    /// Save key, or Replace key when one is saved. Until there is input, the
    /// action waits and says why on hover.
    fn save_action(&self) -> Action {
        let label = if self.saved { "Replace key" } else { "Save key" };
        if self.input.trim().is_empty() {
            Action::primary(label).disabled("Paste your Mistral API key first").keep_accent()
        } else {
            Action::primary(label)
        }
    }

    /// Run an action from [`Self::actions`]. Enter runs the primary one.
    fn act(&mut self, action: KeyAction) -> Outcome {
        match action {
            KeyAction::RemoveKey => match self.store.remove() {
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
            KeyAction::AskToRemove => {
                self.reset(Mode::Remove);
                Outcome::Stay
            }
            KeyAction::AskToReplace => {
                self.reset(Mode::Replace);
                Outcome::Stay
            }
            KeyAction::Save => self.save(),
            // Cancel backs out of a removal confirmation or of replacing a
            // saved key, and closes the dialog otherwise.
            KeyAction::Cancel => {
                if self.mode == Mode::Remove || self.saved {
                    self.reset(Mode::View);
                    Outcome::Stay
                } else {
                    Outcome::Close
                }
            }
            KeyAction::Done => Outcome::Close,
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

    /// The key field. The only other thing in it is the button that shows or
    /// hides the key.
    fn field(&mut self, ui: &mut Ui) {
        let p = theme::pal(ui);
        let radius = egui::CornerRadius::same(7);
        // One outer frame owns the fill and border. The editor inside has no
        // frame of its own.
        let frame = egui::Frame::new()
            .fill(p.field)
            .corner_radius(radius)
            .inner_margin(Margin::symmetric(FIELD_INSET as i8, 0))
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.x = theme::DETAIL_GAP;
                ui.horizontal(|ui| {
                    let editor = ui.available_width() - 20.0 - theme::DETAIL_GAP;
                    let field = widgets::singleline_text_edit(&mut *self.input)
                        .frame(egui::Frame::NONE)
                        .margin(Margin::ZERO)
                        .password(!self.reveal)
                        .hint_text("Paste your Mistral API key")
                        .desired_width(editor)
                        .min_size(vec2(editor, theme::CONTROL_H))
                        .show(ui);
                    let eye = widgets::reveal(ui, self.reveal, if self.reveal { "Hide key" } else { "Show key" });
                    (field, eye.clicked())
                })
                .inner
            });
        let (mut field, toggled) = frame.inner;
        field.state.clear_undoer();
        // The field keeps the keyboard, also right after a click on the eye.
        if self.focus || toggled {
            field.response.request_focus();
            self.focus = false;
            if toggled {
                self.reveal = !self.reveal;
            }
        }
        let border = if field.response.has_focus() {
            Stroke::new(1.5, p.accent_line)
        } else {
            Stroke::new(1., p.control_border)
        };
        ui.painter()
            .rect_stroke(frame.response.rect, radius, border, egui::StrokeKind::Inside);
        if field.response.changed() {
            self.error = None;
            self.removed = false;
        }
    }

    fn content(&mut self, ui: &mut Ui) {
        let text = theme::pal(ui).text;
        if self.environment_override {
            widgets::gap(ui, theme::GROUP_GAP);
            centered(ui, theme::TypeRole::Heading, "Using MISTRAL_API_KEY", text);
            centered(ui, theme::TypeRole::Caption, "The environment variable takes priority. Changes here only affect Keychain.", theme::pal(ui).secondary);
        }
        // Removing asks only for a confirmation.
        if self.mode != Mode::Remove {
            widgets::gap(ui, theme::GROUP_GAP);
            if self.editing() {
                if self.removed {
                    centered(ui, theme::TypeRole::Caption, "Key removed from macOS Keychain.", theme::pal(ui).secondary);
                }
                self.field(ui);
            } else {
                centered(ui, theme::TypeRole::Body, "Saved in macOS Keychain", text);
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
                job.halign = egui::Align::Center;
                ui.allocate_ui_with_layout(vec2(ui.available_width(), 0.0), egui::Layout::top_down(egui::Align::Center), |ui| {
                    ui.add(egui::Label::new(job));
                });
            });
        }
    }
}

/// One line of the dialog's copy, centred on its axis.
fn centered(ui: &mut Ui, role: theme::TypeRole, text: &str, color: egui::Color32) {
    ui.allocate_ui_with_layout(vec2(ui.available_width(), 0.0), egui::Layout::top_down(egui::Align::Center), |ui| {
        ui.label(theme::text(role, text, color));
    });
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
    let actions = state.actions();
    let out = Modal::new(modal_id(), state.title())
        .description(state.description())
        .centered(true)
        .actions(actions.iter().map(|(_, action)| action.clone()))
        .show(&ctx, |ui| state.content(ui));
    let mut close = out.closed;
    let mut changed = false;
    if let Some(index) = out.action {
        match state.act(actions[index].0) {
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
