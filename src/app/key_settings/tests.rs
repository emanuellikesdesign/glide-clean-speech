use super::*;
use egui::{Color32, Context, Event, FullOutput, PointerButton, Pos2, Shape};

fn enter() -> Vec<Event> {
    // A press and its release, the way a real key arrives.
    let key = |pressed| Event::Key {
        key: Key::Enter,
        physical_key: None,
        pressed,
        repeat: false,
        modifiers: Modifiers::NONE,
    };
    vec![key(true), key(false)]
}

fn render_at(
    ctx: &Context,
    dialog: &mut Option<Dialog>,
    events: Vec<Event>,
    time: f64,
) -> FullOutput {
    crate::app::test_frame(
        ctx,
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, vec2(800.0, 700.0))),
            time: Some(time),
            events,
            ..Default::default()
        },
        |ui| {
            show(ui, dialog, true);
        },
    )
}

fn render(ctx: &Context, dialog: &mut Option<Dialog>, events: Vec<Event>) -> FullOutput {
    render_at(ctx, dialog, events, 0.0)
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
    // Allow the dropdown to resize after changing modes.
    render(ctx, dialog, vec![]);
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
    output.shapes.iter().any(
        |shape| matches!(&shape.shape, Shape::Text(text) if text.galley.text().contains(needle)),
    )
}

fn luminance(color: Color32) -> f32 {
    let linear = |value: u8| {
        let value = value as f32 / 255.0;
        if value <= 0.04045 {
            value / 12.92
        } else {
            ((value + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * linear(color.r()) + 0.7152 * linear(color.g()) + 0.0722 * linear(color.b())
}

fn contrast(a: Color32, b: Color32) -> f32 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

fn context() -> Context {
    let ctx = Context::default();
    theme::install_fonts(&ctx);
    ctx
}

#[test]
fn command_comma_opens_settings_without_a_pointer() {
    let ctx = context();
    theme::apply(&ctx);
    let mut dialog = None;
    let input = egui::RawInput {
        events: vec![Event::Key {
            key: Key::Comma, physical_key: None, pressed: true, repeat: false,
            modifiers: Modifiers::COMMAND,
        }],
        ..Default::default()
    };
    let _ = crate::app::test_frame(&ctx, input, |ui| {
        show_with(ui, &mut dialog, true, Dialog::new);
    });
    assert!(dialog.is_some());
}

/// A new dialog takes egui a few frames to settle; look at it afterwards.
fn settle(ctx: &Context, dialog: &mut Option<Dialog>) {
    for _ in 0..3 {
        render(ctx, dialog, vec![]);
    }
}

fn inset(ctx: &Context) -> f32 {
    let style = ctx.global_style();
    f32::from(style.spacing.window_margin.left) + style.visuals.window_stroke.width
}

#[test]
fn the_dialog_is_a_modal_centred_on_the_window() {
    let ctx = context();
    theme::apply(&ctx);
    let mut dialog = Some(Dialog::preview("empty").unwrap());
    settle(&ctx, &mut dialog);
    let modal = ctx.memory(|m| m.area_rect(modal_id())).unwrap();
    assert!((modal.center().x - 400.0).abs() < 0.5 && (modal.center().y - 350.0).abs() < 0.5, "{modal:?}");
    assert!((modal.width() - (WIDTH + 2.0 * inset(&ctx))).abs() < 0.5, "{modal:?}");
    for (pos, stays) in [(modal.min + vec2(28., 24.), true), (egui::pos2(20., 500.), false)] {
        let button = |pressed| Event::PointerButton {
            pos, pressed, button: PointerButton::Primary, modifiers: Modifiers::NONE,
        };
        render(&ctx, &mut dialog, vec![Event::PointerMoved(pos), button(true)]);
        render(&ctx, &mut dialog, vec![button(false)]);
        assert_eq!(dialog.is_some(), stays);
    }
}

#[test]
fn descriptions_wrap_without_stretching_words() {
    for state in ["empty", "remove", "error"] {
        let ctx = context();
        theme::apply(&ctx);
        let mut dialog = Some(Dialog::preview(state).unwrap());
        settle(&ctx, &mut dialog);
        let out = render(&ctx, &mut dialog, vec![]);
        let description = out.shapes.iter().find_map(|shape| match &shape.shape {
            Shape::Text(t) if t.galley.text().contains("Mistral") && t.galley.rows.len() > 1 => Some(t),
            _ => None,
        }).unwrap();
        assert!(!description.galley.job.justify);
        assert_eq!(description.galley.job.sections[0].format.line_height, Some(theme::BODY_LINE_H));
        let modal = ctx.memory(|m| m.area_rect(modal_id())).unwrap();
        assert!((description.pos.x - modal.left() - inset(&ctx)).abs() < 0.5, "{state}");
    }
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
fn enter_runs_the_primary_action_and_never_the_destructive_one() {
    let ctx = context();
    theme::apply(&ctx);
    // Done is the primary action of a saved key: Enter closes the dialog.
    let mut dialog = Some(Dialog::preview("saved").unwrap());
    render(&ctx, &mut dialog, vec![]);
    render(&ctx, &mut dialog, enter());
    assert!(dialog.is_none());

    // Cancel is the primary action of the removal confirmation, so Enter
    // backs out of it and the key stays.
    let mut dialog = Some(Dialog::preview("remove").unwrap());
    render(&ctx, &mut dialog, vec![]);
    render(&ctx, &mut dialog, enter());
    let state = dialog.as_ref().unwrap();
    assert!(state.mode == Mode::View && state.saved && !state.removed);

    // Without input the primary action waits: Enter leaves the dialog and its
    // empty field alone.
    let mut dialog = Some(Dialog::preview("empty").unwrap());
    render(&ctx, &mut dialog, vec![]);
    render(&ctx, &mut dialog, enter());
    let state = dialog.as_ref().unwrap();
    assert!(state.input.is_empty() && state.mode == Mode::View);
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
fn cancel_replacement_discards_input_and_keeps_saved_status() {
    let ctx = context();
    let mut dialog = Some(Dialog::preview("saved").unwrap());
    click(&ctx, &mut dialog, "Replace…");
    render(&ctx, &mut dialog, vec![]);
    render(&ctx, &mut dialog, vec![Event::Paste("disposable".into())]);
    click(&ctx, &mut dialog, "Show");
    assert!(dialog.as_ref().unwrap().reveal);
    click(&ctx, &mut dialog, "Cancel");
    let state = dialog.as_ref().unwrap();
    assert!(state.saved && state.input.is_empty() && !state.reveal && state.mode == Mode::View);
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
fn field_row_has_one_focus_border_and_uses_the_available_width() {
    for dark in [false, true] {
        let ctx = Context::default();
        theme::apply(&ctx);
        ctx.set_theme(if dark {
            egui::Theme::Dark
        } else {
            egui::Theme::Light
        });
        let mut dialog = Some(Dialog::preview("empty").unwrap());
        for i in 0..8 {
            render_at(&ctx, &mut dialog, vec![], i as f64 * 0.1);
        }
        let output = render_at(&ctx, &mut dialog, vec![], 1.0);
        let p = theme::palette(dark);
        let expected_width = WIDTH - COL - theme::ROW_GAP;
        let borders: Vec<_> = output
            .shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                Shape::Rect(rect)
                    if (rect.rect.width() - expected_width).abs() < 0.01
                        && (rect.rect.height() - theme::CONTROL_H).abs() < 0.01
                        && rect.stroke.color == p.accent_line =>
                {
                    Some(rect)
                }
                _ => None,
            })
            .collect();
        assert_eq!(borders.len(), 1, "dark={dark}: expected one field border");
        let field = borders[0];
        let show_pos = text_pos(&output, "Show");
        let show = output
            .shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                Shape::Rect(rect)
                    if (rect.rect.width() - COL).abs() < 0.01
                        && (rect.rect.height() - theme::CONTROL_H).abs() < 0.01
                        && rect.rect.contains(show_pos) =>
                {
                    Some(rect)
                }
                _ => None,
            })
            .expect("Show button bounds");
        assert!(
            (field.rect.right() + theme::ROW_GAP - show.rect.left()).abs() < 0.25,
            "dark={dark}: field/Show gap was {}",
            show.rect.left() - field.rect.right()
        );
    }
}

#[test]
fn disabled_save_is_neutral_and_readable_in_both_appearances() {
    for dark in [false, true] {
        let ctx = Context::default();
        theme::apply(&ctx);
        ctx.set_theme(if dark {
            egui::Theme::Dark
        } else {
            egui::Theme::Light
        });
        let mut dialog = Some(Dialog::preview("empty").unwrap());
        for i in 0..8 {
            render_at(&ctx, &mut dialog, vec![], i as f64 * 0.1);
        }
        let output = render_at(&ctx, &mut dialog, vec![], 1.0);
        let p = theme::palette(dark);
        let save = output
            .shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                Shape::Text(text) if text.galley.text() == "Save key" => Some(text),
                _ => None,
            })
            .expect("Save key label");
        let color = save.override_text_color.unwrap_or_else(|| {
            save.galley
                .job
                .sections
                .first()
                .map(|section| section.format.color)
                .unwrap_or(save.fallback_color)
        });
        assert_eq!(
            save.opacity_factor, 1.0,
            "dark={dark}: disabled label was faded"
        );
        assert!(
            contrast(color, p.control) >= 4.5,
            "dark={dark}: contrast was {}",
            contrast(color, p.control)
        );
        let save_pos = text_pos(&output, "Save key");
        assert!(output.shapes.iter().any(|shape| matches!(&shape.shape,
            Shape::Rect(rect) if rect.rect.contains(save_pos) && rect.fill == p.control)));
        assert!(!output.shapes.iter().any(|shape| matches!(&shape.shape,
            Shape::Rect(rect) if rect.rect.contains(save_pos) && rect.fill == theme::accent())));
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

    let service = Box::leak(format!("{}.ui-test.{}", STORE.0, std::process::id()).into_boxed_str());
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
        security_framework::passwords::get_generic_password(service, "Mistral API key").unwrap(),
        first.as_bytes()
    );
    assert!(dialog.as_ref().unwrap().saved);
    assert!(dialog.as_ref().unwrap().input.is_empty());

    click(&ctx, &mut dialog, "Replace…");
    render(&ctx, &mut dialog, vec![]);
    let second = "second-disposable-test-key";
    render(&ctx, &mut dialog, vec![Event::Paste(second.into())]);
    assert_eq!(dialog.as_ref().unwrap().input.as_str(), second);
    // Enter runs the primary action, Replace key.
    render(&ctx, &mut dialog, enter());
    assert_eq!(
        security_framework::passwords::get_generic_password(service, "Mistral API key").unwrap(),
        second.as_bytes()
    );

    click(&ctx, &mut dialog, "Remove…");
    assert!(dialog.as_ref().unwrap().mode == Mode::Remove);
    click(&ctx, &mut dialog, "Cancel");
    assert!(dialog.as_ref().unwrap().mode == Mode::View);
    assert!(dialog.as_ref().unwrap().saved);
    click(&ctx, &mut dialog, "Remove…");
    click(&ctx, &mut dialog, "Remove key");
    assert!(!dialog.as_ref().unwrap().saved);
    assert!(
        security_framework::passwords::get_generic_password(service, "Mistral API key").is_err()
    );
}
