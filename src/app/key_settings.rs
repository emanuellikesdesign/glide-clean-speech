//! A masked, transient editor. Never load the saved value into the field
//! or include credentials in the recording settings serialized to disk.
use super::{theme, widgets};
use crate::mistral_key::STORE;
use egui::{Align, Context, Id, Key, Layout, Modifiers, RichText, TextEdit, Ui};
use zeroize::{Zeroize, Zeroizing};

fn request_id() -> Id {
    Id::new("open-mistral-settings")
}

pub fn button(ui: &mut Ui) {
    if ui
        .button("Settings")
        .on_hover_text("Mistral API key  ⌘,")
        .clicked()
    {
        ui.ctx().data_mut(|d| d.insert_temp(request_id(), true));
    }
}

pub struct Dialog {
    input: Zeroizing<String>,
    saved: bool,
    confirm: bool,
    focus: bool,
    message: Option<String>,
}

impl Dialog {
    fn open() -> Self {
        let status = STORE.present();
        Self {
            input: Zeroizing::new(String::new()),
            saved: matches!(status, Ok(true)),
            confirm: false,
            focus: true,
            message: status.err().map(|e| format!("{e:#}")),
        }
    }

    fn draw(&mut self, ui: &mut Ui) -> bool {
        ui.set_width(354.);
        ui.label(RichText::new("Settings").font(theme::semibold(17.)));
        ui.add_space(8.);
        ui.separator();
        ui.add_space(8.);
        ui.horizontal(|ui| {
            ui.label(RichText::new("Mistral API key").font(theme::semibold(13.)));
            if self.saved {
                widgets::caption(ui, "Saved in Keychain");
            }
        });
        widgets::caption(
            ui,
            "Glide sends narration to Mistral when you use Remove fillers. Your Mistral account covers the cost.",
        );
        ui.add_space(6.);
        if std::env::var_os("MISTRAL_API_KEY").is_some() {
            ui.label("MISTRAL_API_KEY overrides the saved key for this session.");
        }
        let mut changed = false;
        if self.confirm {
            ui.label("Remove this key from macOS Keychain? Saved transcripts and edits will stay available.");
            ui.horizontal(|ui| {
                if ui.button("Cancel").clicked() {
                    self.confirm = false;
                }
                if ui.button("Remove key").clicked() {
                    match STORE.remove() {
                        Ok(()) => {
                            self.saved = false;
                            self.confirm = false;
                            self.message = Some("Saved key removed.".into());
                            changed = true;
                        }
                        Err(e) => self.message = Some(format!("{e:#}")),
                    }
                }
            });
        } else {
            let mut field = TextEdit::singleline(&mut *self.input)
                .password(true)
                .desired_width(f32::INFINITY)
                .hint_text(if self.saved {
                    "Paste a replacement key"
                } else {
                    "Paste your Mistral API key"
                })
                .show(ui);
            field.state.clear_undoer();
            if self.focus {
                field.response.request_focus();
                self.focus = false;
            }
            if field.response.changed() {
                self.message = None;
            }
            widgets::caption(ui, "Stored in macOS Keychain. Saving makes no API request.");
            ui.add_space(8.);
            ui.horizontal(|ui| {
                if self.saved && ui.button("Remove…").clicked() {
                    self.input.zeroize();
                    self.confirm = true;
                    self.message = None;
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let enabled = !self.input.trim().is_empty();
                    let save = ui
                        .add_enabled_ui(enabled, |ui| {
                            widgets::primary(
                                ui,
                                if self.saved {
                                    "Replace key"
                                } else {
                                    "Save key"
                                },
                            )
                        })
                        .inner;
                    let enter =
                        field.response.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                    if enabled && (save.clicked() || enter) {
                        match STORE.save(&self.input) {
                            Ok(()) => {
                                self.input.zeroize();
                                self.saved = true;
                                self.message = Some(
                                    "Saved. The next uncached request will check the key.".into(),
                                );
                                changed = true;
                            }
                            Err(e) => self.message = Some(format!("{e:#}")),
                        }
                    }
                    if ui
                        .button(if self.input.is_empty() {
                            "Done"
                        } else {
                            "Cancel"
                        })
                        .clicked()
                    {
                        ui.close();
                    }
                });
            });
        }
        if let Some(message) = &self.message {
            ui.add_space(4.);
            ui.label(message);
        }
        changed
    }
}

/// Return true after a successful save or removal.
pub fn show(ctx: &Context, dialog: &mut Option<Dialog>, available: bool) -> bool {
    let requested = ctx
        .data_mut(|data| data.remove_temp::<bool>(request_id()))
        .unwrap_or(false)
        || ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::Comma));
    if !available {
        *dialog = None;
        return false;
    }
    if requested && dialog.is_none() {
        *dialog = Some(Dialog::open());
    }
    let Some(state) = dialog else { return false };
    let out = egui::Modal::new(Id::new("mistral-settings")).show(ctx, |ui| state.draw(ui));
    if out.should_close() {
        *dialog = None;
    }
    out.inner
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn password_is_masked_and_dismissal_discards_input() {
        let ctx = Context::default();
        theme::install_fonts(&ctx);
        let mut dialog = Some(Dialog {
            input: Zeroizing::new(String::new()),
            saved: false,
            confirm: false,
            focus: true,
            message: None,
        });
        let frame = |dialog: &mut Option<Dialog>, events| {
            ctx.run_ui(
                egui::RawInput {
                    events,
                    ..Default::default()
                },
                |ui| {
                    assert!(!show(ui.ctx(), dialog, true));
                },
            )
        };
        frame(&mut dialog, vec![]);
        frame(&mut dialog, vec![]);
        let dummy = "example-test-value";
        frame(&mut dialog, vec![egui::Event::Paste(dummy.into())]);
        assert!(dialog.as_ref().unwrap().input.as_str() == dummy);
        let output = frame(&mut dialog, vec![]);
        assert!(
            output.shapes.iter().all(
                |s| !matches!(&s.shape,egui::Shape::Text(t) if t.galley.text().contains(dummy))
            )
        );
        frame(
            &mut dialog,
            vec![egui::Event::Key {
                key: Key::Escape,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::NONE,
            }],
        );
        assert!(dialog.is_none());
    }
}
