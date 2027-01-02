use super::*;
use egui::{Color32, Context, Event, FullOutput, PointerButton, Pos2, Shape};

/// The dialog's content width.
const WIDTH: f32 = crate::app::widgets::modal::CONTENT_W;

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
    // Describe settled frames, not the fade-in of a new dialog.
    crate::app::disable_animations(ctx);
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

/// Click at a point of the dialog: let it settle, then press and release.
fn click_at(ctx: &Context, dialog: &mut Option<Dialog>, pos: Pos2) -> FullOutput {
    render(ctx, dialog, vec![]);
    let button = |pressed| Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    render(ctx, dialog, vec![Event::PointerMoved(pos), button(true)]);
    render(ctx, dialog, vec![button(false)])
}

fn click(ctx: &Context, dialog: &mut Option<Dialog>, label: &str) -> FullOutput {
    // Allow the dialog to resize after changing modes.
    render(ctx, dialog, vec![]);
    let pos = text_pos(&render(ctx, dialog, vec![]), label);
    click_at(ctx, dialog, pos)
}

/// The key field: the control-height box as wide as the dialog's content,
/// edged for either appearance.
fn key_field(output: &FullOutput) -> egui::Rect {
    let edges: Vec<Color32> = [theme::palette(false), theme::palette(true)]
        .iter()
        .flat_map(|p| [p.accent_line, p.control_border])
        .collect();
    output
        .shapes
        .iter()
        .find_map(|shape| match &shape.shape {
            Shape::Rect(rect)
                if (rect.rect.width() - WIDTH).abs() < 0.01
                    && (rect.rect.height() - theme::CONTROL_H).abs() < 0.01
                    && edges.contains(&rect.stroke.color) =>
            {
                Some(rect.rect)
            }
            _ => None,
        })
        .expect("key field")
}

/// The middle of the button inside the key field that shows or hides the key.
fn eye_pos(output: &FullOutput) -> Pos2 {
    let field = key_field(output);
    egui::pos2(field.right() - FIELD_INSET - 10.0, field.center().y)
}

fn click_eye(ctx: &Context, dialog: &mut Option<Dialog>) {
    let pos = eye_pos(&render(ctx, dialog, vec![]));
    click_at(ctx, dialog, pos);
}

fn has_text(output: &FullOutput, label: &str) -> bool {
    output.shapes.iter().any(|shape| matches!(&shape.shape, Shape::Text(text) if text.galley.text() == label))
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
    assert!((modal.center().x - 400.0).abs() < 1.0 && (modal.center().y - 350.0).abs() <= 0.5, "{modal:?}");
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
        assert_eq!(description.galley.job.halign, egui::Align::Center, "{state}: the copy is centred");
        let modal = ctx.memory(|m| m.area_rect(modal_id())).unwrap();
        assert!((description.pos.x - modal.center().x).abs() < 0.5, "{state}: the copy should sit on the axis");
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
    click_eye(&ctx, &mut dialog);
    assert!(dialog.as_ref().unwrap().reveal);
    assert!(contains_text(&render(&ctx, &mut dialog, vec![]), dummy));
    click_eye(&ctx, &mut dialog);
    assert!(!dialog.as_ref().unwrap().reveal);
    assert!(!contains_text(&render(&ctx, &mut dialog, vec![]), dummy));
    click(&ctx, &mut dialog, "Cancel");
    assert!(dialog.is_none());
}

#[test]
fn the_eye_keeps_the_keyboard_in_the_key_field() {
    let ctx = context();
    theme::apply(&ctx);
    let mut dialog = Some(Dialog::preview("empty").unwrap());
    settle(&ctx, &mut dialog);
    click_eye(&ctx, &mut dialog);
    // Typing goes straight back into the field.
    render(&ctx, &mut dialog, vec![Event::Text("k".into())]);
    assert_eq!(dialog.as_ref().unwrap().input.as_str(), "k");
    assert!(contains_text(&render(&ctx, &mut dialog, vec![]), "k"), "the revealed field shows what was typed");
}

#[test]
fn cancel_replacement_discards_input_and_keeps_saved_status() {
    let ctx = context();
    let mut dialog = Some(Dialog::preview("saved").unwrap());
    click(&ctx, &mut dialog, "Replace…");
    render(&ctx, &mut dialog, vec![]);
    render(&ctx, &mut dialog, vec![Event::Paste("disposable".into())]);
    click_eye(&ctx, &mut dialog);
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
fn the_key_field_spans_the_dialog_and_holds_nothing_but_the_eye() {
    for dark in [false, true] {
        let ctx = Context::default();
        theme::apply(&ctx);
        ctx.set_theme(if dark { egui::Theme::Dark } else { egui::Theme::Light });
        crate::app::disable_animations(&ctx);
        let mut dialog = Some(Dialog::preview("empty").unwrap());
        settle(&ctx, &mut dialog);
        let output = render(&ctx, &mut dialog, vec![]);
        let p = theme::palette(dark);
        let field = key_field(&output);
        let modal = ctx.memory(|m| m.area_rect(modal_id())).unwrap();
        assert!((field.width() - WIDTH).abs() < 0.01, "dark={dark}: the field is as wide as the content");
        assert!((field.left() - (modal.left() + inset(&ctx))).abs() < 0.5);
        // One border, in the focus color.
        let borders = output.shapes.iter().filter(|shape| matches!(&shape.shape,
            Shape::Rect(rect) if rect.rect == field && rect.stroke.color == p.accent_line)).count();
        assert_eq!(borders, 1, "dark={dark}: expected one focus border");
        // The eye sits inside the field's right end.
        let eye = eye_pos(&output);
        assert!(field.contains(eye));
        assert!(output.shapes.iter().any(|shape| matches!(&shape.shape,
            egui::Shape::Circle(circle) if (circle.center - eye).length() < 0.01 && circle.radius == 2.25)),
            "dark={dark}: the eye's pupil should be drawn");
        // Nothing else is asked of the reader around the field.
        for label in ["API key", "New API key", "Show", "Hide"] {
            assert!(!has_text(&output, label), "dark={dark}: the label {label:?} should be gone");
        }
        for note in [
            "Glide saves the key in macOS Keychain and checks it on first use.",
            "Saving replaces the key in macOS Keychain for the app and CLI.",
        ] {
            assert!(!contains_text(&output, note), "dark={dark}: the note {note:?} should be gone");
        }
    }
}

#[test]
fn a_waiting_save_key_keeps_the_accent_and_stays_readable() {
    for dark in [false, true] {
        let ctx = Context::default();
        theme::apply(&ctx);
        ctx.set_theme(if dark { egui::Theme::Dark } else { egui::Theme::Light });
        crate::app::disable_animations(&ctx);
        let mut dialog = Some(Dialog::preview("empty").unwrap());
        settle(&ctx, &mut dialog);
        let output = render(&ctx, &mut dialog, vec![]);
        let save = output.shapes.iter().find_map(|shape| match &shape.shape {
            Shape::Text(text) if text.galley.text() == "Save key" => Some(text),
            _ => None,
        }).expect("Save key label");
        let color = save.override_text_color.unwrap_or_else(|| {
            save.galley.job.sections.first().map(|section| section.format.color).unwrap_or(save.fallback_color)
        });
        assert_eq!(save.opacity_factor, 1.0, "dark={dark}: the label was faded");
        assert_eq!(color, theme::ON_YELLOW);
        assert!(contrast(color, theme::accent()) >= 7.0, "dark={dark}: contrast was {}", contrast(color, theme::accent()));
        let at = text_pos(&output, "Save key");
        assert!(output.shapes.iter().any(|shape| matches!(&shape.shape,
            Shape::Rect(rect) if rect.rect.contains(at) && rect.fill == theme::accent())),
            "dark={dark}: Save key should be yellow while it waits");
    }
}

/// Where a piece of text sits in the frame.
fn text_bounds(output: &FullOutput, label: &str) -> egui::Rect {
    let text = output.shapes.iter().find_map(|shape| match &shape.shape {
        Shape::Text(text) if text.galley.text() == label => Some(text),
        _ => None,
    }).unwrap_or_else(|| panic!("missing text {label:?}"));
    // A centred galley keeps its rectangle around the origin.
    text.galley.rect.translate(text.pos.to_vec2())
}

#[test]
fn the_key_dialog_centres_its_copy_and_tucks_its_actions_under_the_field() {
    let ctx = context();
    theme::apply(&ctx);
    crate::app::disable_animations(&ctx);
    let mut dialog = Some(Dialog::preview("empty").unwrap());
    settle(&ctx, &mut dialog);
    let output = render(&ctx, &mut dialog, vec![]);
    let axis = ctx.memory(|m| m.area_rect(modal_id())).unwrap().center().x;
    assert!((text_bounds(&output, "Mistral API key").center().x - axis).abs() < 1.0, "the title sits on the axis");
    let field = key_field(&output);
    assert!((field.center().x - axis).abs() < 0.5);
    // The actions are a centred pair right under the field, with no divider
    // between the field and them.
    let cancel_label = text_bounds(&output, "Cancel");
    let cancel = egui::Rect::from_min_max(
        egui::pos2(cancel_label.left() - 8.0, cancel_label.center().y - theme::CONTROL_H / 2.0),
        egui::pos2(cancel_label.right() + 8.0, cancel_label.center().y + theme::CONTROL_H / 2.0),
    );
    let save_button = output.shapes.iter().find_map(|shape| match &shape.shape {
        Shape::Rect(rect) if rect.fill == theme::accent() && rect.rect.contains(text_bounds(&output, "Save key").center()) => Some(rect.rect),
        _ => None,
    }).expect("Save key button");
    let pair = cancel.union(save_button);
    assert!((pair.center().x - axis).abs() < 1.0, "the actions are centred: {pair:?}");
    assert!((save_button.left() - cancel.right() - theme::ROW_GAP).abs() < 1.0, "Cancel hugs Save key");
    assert!((save_button.top() - field.bottom() - theme::GROUP_GAP).abs() < 0.5, "the actions should follow the field closely");
    let p = theme::palette(false);
    assert!(!output.shapes.iter().any(|shape| matches!(&shape.shape,
        egui::Shape::LineSegment { stroke, .. } if stroke.color == p.separator)));
}

#[test]
fn a_saved_key_offers_its_actions_in_one_row() {
    let ctx = context();
    theme::apply(&ctx);
    crate::app::disable_animations(&ctx);
    let mut dialog = Some(Dialog::preview("saved").unwrap());
    settle(&ctx, &mut dialog);
    let output = render(&ctx, &mut dialog, vec![]);
    let axis = ctx.memory(|m| m.area_rect(modal_id())).unwrap().center().x;
    assert!((text_bounds(&output, "Saved in macOS Keychain").center().x - axis).abs() < 1.5);
    let (remove, replace, done) = (text_pos(&output, "Remove…"), text_pos(&output, "Replace…"), text_pos(&output, "Done"));
    assert_eq!((remove.y, replace.y), (done.y, done.y));
    assert!(remove.x < replace.x && replace.x < done.x, "Remove, Replace, then the primary action");
    click(&ctx, &mut dialog, "Replace…");
    let state = dialog.as_ref().unwrap();
    assert!(state.mode == Mode::Replace && state.saved);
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
