//! A masked, transient editor. Never load the saved value into the field
//! or include credentials in the recording settings serialized to disk.
use super::theme;
use crate::mistral_key::{STORE, Store};
use anyhow::{Result, bail};
use egui::{
    Align, Color32, CornerRadius, Id, Key, Label, Layout, Margin, Modifiers, RichText, Sense,
    Stroke, TextEdit, Ui, vec2,
};
use zeroize::{Zeroize, Zeroizing};

const WIDTH: f32 = 440.0;
const PADDING: f32 = 24.0;
const CONTENT_WIDTH: f32 = WIDTH - 2.0 * PADDING;

fn request_id() -> Id {
    Id::new("open-mistral-settings")
}

pub fn button(ui: &mut Ui) {
    request_on_click(ui.button("Settings"));
}

pub fn request_on_click(response: egui::Response) {
    let response = response.on_hover_text("Settings · Mistral API key  ⌘,");
    if response.clicked() {
        response.ctx.data_mut(|d| d.insert_temp(request_id(), true));
    }
}

#[derive(Clone, Copy)]
enum NoticeKind {
    Success,
    Error,
}

struct Notice {
    kind: NoticeKind,
    text: String,
}

pub struct Dialog {
    store: Store<'static>,
    input: Zeroizing<String>,
    saved: bool,
    confirm: bool,
    focus: bool,
    reveal: bool,
    environment_override: bool,
    notice: Option<Notice>,
}

impl Dialog {
    fn open() -> Self {
        let store = STORE;
        let status = store.present();
        Self {
            store,
            input: Zeroizing::new(String::new()),
            saved: matches!(status, Ok(true)),
            confirm: false,
            focus: true,
            reveal: false,
            environment_override: std::env::var_os("MISTRAL_API_KEY").is_some(),
            notice: status.err().map(|e| Notice {
                kind: NoticeKind::Error,
                text: format!("{e:#}"),
            }),
        }
    }

    /// Deterministic, credential-free states for the hidden snapshot command.
    pub(crate) fn preview(state: &str) -> Result<Self> {
        let mut dialog = Self {
            store: STORE,
            input: Zeroizing::new(String::new()),
            saved: false,
            confirm: false,
            focus: true,
            reveal: false,
            environment_override: false,
            notice: None,
        };
        match state {
            "empty" => {}
            "saved" => dialog.saved = true,
            "success" => {
                dialog.saved = true;
                dialog.notice = Some(Notice {
                    kind: NoticeKind::Success,
                    text: "Key saved. Mistral will use it for the next uncached request.".into(),
                });
            }
            "override" => {
                dialog.saved = true;
                dialog.environment_override = true;
            }
            "remove" => {
                dialog.saved = true;
                dialog.confirm = true;
            }
            "error" => {
                dialog.notice = Some(Notice {
                    kind: NoticeKind::Error,
                    text: "Could not save the key in macOS Keychain. Unlock your login Keychain and try again.".into(),
                });
            }
            _ => bail!("unknown key settings preview: {state}"),
        }
        Ok(dialog)
    }

    fn draw(&mut self, ui: &mut Ui) -> bool {
        let palette = theme::pal(ui);
        let dark = ui.visuals().dark_mode;
        let green = if dark {
            Color32::from_rgb(48, 209, 88)
        } else {
            Color32::from_rgb(36, 138, 61)
        };
        let red = if dark {
            Color32::from_rgb(255, 105, 97)
        } else {
            Color32::from_rgb(210, 48, 42)
        };
        let muted = secondary_text(palette, dark);
        ui.set_width(CONTENT_WIDTH);
        ui.set_max_width(CONTENT_WIDTH);
        ui.spacing_mut().item_spacing = vec2(8.0, 8.0);

        // Header.
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("SPEECH CLEANUP")
                    .size(10.0)
                    .font(theme::semibold(10.0))
                    .color(theme::accent()),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui
                    .add(
                        egui::Button::new(RichText::new("×").size(20.0))
                            .frame(false)
                            .min_size(vec2(28.0, 28.0)),
                    )
                    .on_hover_text("Close")
                    .clicked()
                {
                    ui.close();
                }
            });
        });
        ui.add_space(2.0);
        ui.label(RichText::new("Mistral API key").font(theme::semibold(20.0)));
        ui.add_space(2.0);
        ui.add(
            Label::new(
                RichText::new(
                    "Remove fillers uploads narration to Mistral for transcription and cut selection. Usage is billed to your Mistral account.",
                )
                .size(12.5)
                .color(muted),
            )
            .wrap(),
        );

        if self.confirm {
            self.draw_confirmation(ui, palette, red, dark)
        } else {
            self.draw_editor(ui, palette, green, red, dark)
        }
    }

    fn draw_confirmation(
        &mut self,
        ui: &mut Ui,
        palette: theme::Palette,
        red: Color32,
        dark: bool,
    ) -> bool {
        let mut changed = false;
        ui.add_space(20.0);
        egui::Frame::new()
            .fill(red.gamma_multiply(if dark { 0.13 } else { 0.07 }))
            .corner_radius(CornerRadius::same(10))
            .inner_margin(Margin::same(16))
            .show(ui, |ui| {
                ui.set_width(CONTENT_WIDTH - 32.0);
                ui.label(RichText::new("Remove the saved key?").font(theme::semibold(14.0)));
                ui.add_space(6.0);
                ui.add(
                    Label::new(
                        RichText::new(
                            "New analysis will require a key. Existing transcripts, restored phrases, and video edits will stay on this Mac.",
                        )
                        .size(12.5)
                        .color(palette.text),
                    )
                    .wrap(),
                );
            });
        if let Some(notice) = &self.notice {
            ui.add_space(12.0);
            let text = notice.text.clone();
            notice_frame(ui, red, dark, |ui| {
                ui.add(Label::new(RichText::new(text).size(11.5).color(palette.text)).wrap());
            });
        }
        ui.add_space(20.0);
        ui.separator();
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if secondary_button(ui, "Back").clicked() {
                self.confirm = false;
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if danger_button(ui, "Remove key", red).clicked() {
                    match self.store.remove() {
                        Ok(()) => {
                            self.saved = false;
                            self.confirm = false;
                            self.notice = Some(Notice {
                                kind: NoticeKind::Success,
                                text: "Key removed from macOS Keychain.".into(),
                            });
                            changed = true;
                        }
                        Err(e) => {
                            self.notice = Some(Notice {
                                kind: NoticeKind::Error,
                                text: format!("{e:#}"),
                            });
                        }
                    }
                }
            });
        });
        changed
    }

    fn draw_editor(
        &mut self,
        ui: &mut Ui,
        palette: theme::Palette,
        green: Color32,
        red: Color32,
        dark: bool,
    ) -> bool {
        let mut changed = false;
        let muted = secondary_text(palette, dark);
        ui.add_space(16.0);
        if self.saved {
            egui::Frame::new()
                .fill(green.gamma_multiply(if dark { 0.12 } else { 0.07 }))
                .corner_radius(CornerRadius::same(8))
                .inner_margin(Margin::symmetric(12, 9))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let (rect, _) = ui.allocate_exact_size(vec2(8.0, 8.0), Sense::hover());
                        ui.painter().circle_filled(rect.center(), 4.0, green);
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new("Key saved in macOS Keychain")
                                .size(12.0)
                                .color(palette.text),
                        );
                    });
                });
        }

        if self.environment_override {
            ui.add_space(4.0);
            notice_frame(ui, theme::accent(), dark, |ui| {
                ui.label(RichText::new("Environment override active").font(theme::semibold(12.0)));
                ui.add_space(3.0);
                ui.add(
                    Label::new(
                        RichText::new(
                            "MISTRAL_API_KEY takes precedence over the Keychain key. Unset it to use the key saved here.",
                        )
                        .size(11.5)
                        .color(muted),
                    )
                    .wrap(),
                );
            });
        }

        ui.add_space(18.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new("API key").font(theme::semibold(12.5)));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui
                    .add(
                        egui::Button::new(if self.reveal { "Hide" } else { "Show" })
                            .min_size(vec2(56.0, 28.0)),
                    )
                    .on_hover_text("Show the key only while editing")
                    .clicked()
                {
                    self.reveal = !self.reveal;
                }
            });
        });
        ui.add_space(2.0);
        let mut field = None;
        let frame = egui::Frame::new()
            .fill(palette.field)
            .stroke(Stroke::new(1.0, palette.control_border))
            .corner_radius(CornerRadius::same(7))
            .inner_margin(Margin::symmetric(12, 8))
            .show(ui, |ui| {
                field = Some(
                    TextEdit::singleline(&mut *self.input)
                        .password(!self.reveal)
                        .frame(egui::Frame::NONE)
                        .desired_width(CONTENT_WIDTH - 26.0)
                        .min_size(vec2(CONTENT_WIDTH - 26.0, 22.0))
                        .margin(Margin::same(0))
                        .hint_text(if self.saved {
                            "Paste a new key to replace it"
                        } else {
                            "Paste your API key"
                        })
                        .show(ui),
                );
            });
        let mut field = field.unwrap();
        if field.response.has_focus() {
            ui.painter().rect_stroke(
                frame.response.rect,
                CornerRadius::same(7),
                Stroke::new(1.5, theme::accent()),
                egui::StrokeKind::Inside,
            );
        }
        field.state.clear_undoer();
        if self.focus {
            field.response.request_focus();
            self.focus = false;
        }
        if field.response.changed() {
            self.notice = None;
        }
        ui.add_space(3.0);
        ui.add(
            Label::new(
                RichText::new(
                    "Stored in Keychain, never in your project. Saving makes no API request.",
                )
                .size(11.0)
                .color(muted),
            )
            .wrap(),
        );

        if let Some(notice) = &self.notice {
            ui.add_space(10.0);
            let color = match notice.kind {
                NoticeKind::Success => green,
                NoticeKind::Error => red,
            };
            let icon = match notice.kind {
                NoticeKind::Success => "✓",
                NoticeKind::Error => "!",
            };
            let text = notice.text.clone();
            notice_frame(ui, color, dark, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(icon).font(theme::semibold(13.0)).color(color));
                    ui.add_space(4.0);
                    ui.add(Label::new(RichText::new(text).size(11.5).color(palette.text)).wrap());
                });
            });
        }

        ui.add_space(20.0);
        ui.separator();
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if self.saved
                && ui
                    .add(
                        egui::Button::new(RichText::new("Remove key…").size(12.0).color(red))
                            .min_size(vec2(100.0, 32.0)),
                    )
                    .on_hover_text("Remove the key from macOS Keychain")
                    .clicked()
            {
                self.input.zeroize();
                self.confirm = true;
                self.notice = None;
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let enabled = !self.input.trim().is_empty();
                let save = ui.add_enabled(
                    enabled,
                    primary_button(if self.saved {
                        "Replace key"
                    } else {
                        "Save key"
                    }),
                );
                let enter = field.response.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                if enabled && (save.clicked() || enter) {
                    match self.store.save(&self.input) {
                        Ok(()) => {
                            self.input.zeroize();
                            self.saved = true;
                            self.reveal = false;
                            self.notice = Some(Notice {
                                kind: NoticeKind::Success,
                                text:
                                    "Key saved. Mistral will use it for the next uncached request."
                                        .into(),
                            });
                            changed = true;
                        }
                        Err(e) => {
                            self.notice = Some(Notice {
                                kind: NoticeKind::Error,
                                text: format!("{e:#}"),
                            });
                        }
                    }
                }
                ui.add_space(8.0);
                let close_label = if self.input.is_empty() {
                    "Done"
                } else {
                    "Cancel"
                };
                if secondary_button(ui, close_label).clicked() {
                    ui.close();
                }
            });
        });
        changed
    }
}

fn secondary_text(palette: theme::Palette, dark: bool) -> Color32 {
    if dark {
        palette.secondary
    } else {
        Color32::from_rgb(0x6e, 0x6e, 0x73)
    }
}

fn notice_frame(ui: &mut Ui, color: Color32, dark: bool, add: impl FnOnce(&mut Ui)) {
    egui::Frame::new()
        .fill(color.gamma_multiply(if dark { 0.12 } else { 0.06 }))
        .stroke(Stroke::new(0.5, color.gamma_multiply(0.35)))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::same(12))
        .show(ui, |ui| {
            ui.set_width(CONTENT_WIDTH - 24.0);
            ui.set_max_width(CONTENT_WIDTH - 24.0);
            add(ui);
        });
}

fn primary_button(label: &'static str) -> egui::Button<'static> {
    egui::Button::new(
        RichText::new(label)
            .font(theme::semibold(12.5))
            .color(Color32::WHITE),
    )
    .fill(theme::accent())
    .stroke(Stroke::NONE)
    .corner_radius(CornerRadius::same(7))
    .min_size(vec2(104.0, 32.0))
}

fn secondary_button(ui: &mut Ui, label: &str) -> egui::Response {
    ui.add(egui::Button::new(RichText::new(label).size(12.5)).min_size(vec2(76.0, 32.0)))
}

fn danger_button(ui: &mut Ui, label: &str, red: Color32) -> egui::Response {
    ui.add(
        egui::Button::new(
            RichText::new(label)
                .font(theme::semibold(12.5))
                .color(Color32::WHITE),
        )
        .fill(red)
        .stroke(Stroke::NONE)
        .corner_radius(CornerRadius::same(7))
        .min_size(vec2(112.0, 32.0)),
    )
}

/// Return true after a successful save or removal.
pub fn show(ui: &mut Ui, dialog: &mut Option<Dialog>, available: bool) -> bool {
    let ctx = ui.ctx().clone();
    let dark = ui.visuals().dark_mode;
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
    let Some(state) = dialog else {
        return false;
    };
    let palette = theme::palette(dark);
    let out = egui::Modal::new(Id::new("mistral-settings"))
        .frame(
            egui::Frame::new()
                .fill(palette.popover)
                .stroke(Stroke::new(0.5, palette.control_border))
                .corner_radius(CornerRadius::same(14))
                .inner_margin(Margin::same(PADDING as i8))
                .shadow(egui::epaint::Shadow {
                    offset: [0, 12],
                    blur: 40,
                    spread: 0,
                    color: Color32::from_black_alpha(if dark { 90 } else { 45 }),
                }),
        )
        .show(&ctx, |ui| state.draw(ui));
    if out.should_close() {
        *dialog = None;
    }
    out.inner
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Context, Event, FullOutput, PointerButton, Pos2, Shape};

    fn render(ctx: &Context, dialog: &mut Option<Dialog>, events: Vec<Event>) -> FullOutput {
        ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, vec2(800.0, 700.0))),
                events,
                ..Default::default()
            },
            |ui| {
                show(ui, dialog, true);
            },
        )
    }

    fn text_pos(output: &FullOutput, label: &str) -> Pos2 {
        output
            .shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                Shape::Text(text) if text.galley.text() == label => {
                    Some(text.pos + text.galley.mesh_bounds.center().to_vec2())
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("missing text {label:?}"))
    }

    fn click(ctx: &Context, dialog: &mut Option<Dialog>, label: &str) -> FullOutput {
        let pos = text_pos(&render(ctx, dialog, vec![]), label);
        let button = |pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        render(ctx, dialog, vec![Event::PointerMoved(pos), button(true)]);
        render(ctx, dialog, vec![button(false)])
    }

    fn contains_text(output: &FullOutput, needle: &str) -> bool {
        output.shapes.iter().any(|shape| {
            matches!(&shape.shape, Shape::Text(text) if text.galley.text().contains(needle))
        })
    }

    fn context() -> Context {
        let ctx = Context::default();
        theme::install_fonts(&ctx);
        ctx
    }

    #[test]
    fn password_is_masked_and_escape_discards_input() {
        let ctx = context();
        let mut dialog = Some(Dialog::preview("empty").unwrap());
        render(&ctx, &mut dialog, vec![]);
        render(&ctx, &mut dialog, vec![]);
        let dummy = "example-test-value";
        render(&ctx, &mut dialog, vec![Event::Paste(dummy.into())]);
        assert_eq!(dialog.as_ref().unwrap().input.as_str(), dummy);
        let output = render(&ctx, &mut dialog, vec![]);
        assert!(!contains_text(&output, dummy));
        assert!(contains_text(&output, "Cancel"));
        render(
            &ctx,
            &mut dialog,
            vec![Event::Key {
                key: Key::Escape,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::NONE,
            }],
        );
        assert!(dialog.is_none());
    }

    #[test]
    fn revealing_a_key_is_opt_in() {
        let ctx = context();
        let mut dialog = Some(Dialog::preview("empty").unwrap());
        render(&ctx, &mut dialog, vec![]);
        render(&ctx, &mut dialog, vec![]);
        let dummy = "example-test-value";
        render(&ctx, &mut dialog, vec![Event::Paste(dummy.into())]);
        click(&ctx, &mut dialog, "Show");
        assert!(dialog.as_ref().unwrap().reveal);
        assert!(contains_text(&render(&ctx, &mut dialog, vec![]), dummy));
        click(&ctx, &mut dialog, "Hide");
        assert!(!dialog.as_ref().unwrap().reveal);
        assert!(!contains_text(&render(&ctx, &mut dialog, vec![]), dummy));
        click(&ctx, &mut dialog, "Cancel");
        assert!(dialog.is_none());
    }

    #[test]
    fn every_preview_state_renders_without_panicking() {
        for state in ["empty", "saved", "success", "override", "remove", "error"] {
            let ctx = context();
            let mut dialog = Some(Dialog::preview(state).unwrap());
            for _ in 0..2 {
                assert!(
                    !render(&ctx, &mut dialog, vec![]).shapes.is_empty(),
                    "{state}"
                );
            }
        }
    }

    #[test]
    #[ignore = "uses a disposable macOS Keychain item"]
    fn save_replace_back_and_remove_through_the_dialog() {
        struct Cleanup(Store<'static>);
        impl Drop for Cleanup {
            fn drop(&mut self) {
                let _ = self.0.remove();
            }
        }

        let service =
            Box::leak(format!("{}.ui-test.{}", STORE.0, std::process::id()).into_boxed_str());
        let store = Store(service);
        let _cleanup = Cleanup(store);
        store.remove().unwrap();
        let ctx = context();
        let mut dialog = Some(Dialog::preview("empty").unwrap());
        dialog.as_mut().unwrap().store = store;
        render(&ctx, &mut dialog, vec![]);
        render(&ctx, &mut dialog, vec![]);

        let first = "first-disposable-test-key";
        render(&ctx, &mut dialog, vec![Event::Paste(first.into())]);
        click(&ctx, &mut dialog, "Save key");
        assert_eq!(
            security_framework::passwords::get_generic_password(service, "Mistral API key")
                .unwrap(),
            first.as_bytes()
        );
        assert!(dialog.as_ref().unwrap().saved);
        assert!(dialog.as_ref().unwrap().input.is_empty());

        click(&ctx, &mut dialog, "Paste a new key to replace it");
        let second = "second-disposable-test-key";
        render(&ctx, &mut dialog, vec![Event::Paste(second.into())]);
        assert_eq!(dialog.as_ref().unwrap().input.as_str(), second);
        click(&ctx, &mut dialog, "Replace key");
        assert_eq!(
            security_framework::passwords::get_generic_password(service, "Mistral API key")
                .unwrap(),
            second.as_bytes()
        );

        click(&ctx, &mut dialog, "Remove key…");
        assert!(dialog.as_ref().unwrap().confirm);
        click(&ctx, &mut dialog, "Back");
        assert!(!dialog.as_ref().unwrap().confirm);
        assert!(dialog.as_ref().unwrap().saved);
        click(&ctx, &mut dialog, "Remove key…");
        click(&ctx, &mut dialog, "Remove key");
        assert!(!dialog.as_ref().unwrap().saved);
        assert!(
            security_framework::passwords::get_generic_password(service, "Mistral API key")
                .is_err()
        );
    }
}
