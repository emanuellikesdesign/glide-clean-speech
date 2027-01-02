use super::*;
use std::cell::Cell;

fn context(dark: bool) -> egui::Context {
    let ctx = egui::Context::default();
    theme::apply(&ctx);
    ctx.set_theme(if dark { egui::Theme::Dark } else { egui::Theme::Light });
    // Describe settled frames, not the fade-in of a new dialog.
    crate::app::disable_animations(&ctx);
    ctx
}

const SCREEN: egui::Vec2 = egui::Vec2::new(800.0, 600.0);

fn frame(ctx: &egui::Context, events: Vec<egui::Event>, draw: impl FnMut(&mut Ui)) -> egui::FullOutput {
    let mut out = crate::app::test_frame(
        ctx,
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, SCREEN)),
            events,
            ..Default::default()
        },
        draw,
    );
    out.textures_delta.clear();
    out
}

/// Show `modal` for one frame and report what it did and what it painted.
fn step(
    ctx: &egui::Context,
    events: Vec<egui::Event>,
    modal: Modal,
    content: impl FnOnce(&mut Ui),
) -> (ModalResponse<()>, egui::FullOutput) {
    let mut response = None;
    let mut modal = Some(modal);
    let mut content = Some(content);
    let out = frame(ctx, events, |ui| {
        response = Some(modal.take().unwrap().show(ui.ctx(), content.take().unwrap()));
    });
    (response.unwrap(), out)
}

/// egui lays a new area out over two start-up frames (a sizing pass, then a
/// first layout centred on the sizing pass's size), and re-centres a modal one
/// frame after its size changes. So draw the same modal three times before
/// looking at where it paints.
fn settled(
    ctx: &egui::Context,
    events: Vec<egui::Event>,
    modal: impl Fn() -> Modal,
    content: impl Fn(&mut Ui),
) -> (ModalResponse<()>, egui::FullOutput) {
    for _ in 0..2 {
        let _ = step(ctx, vec![], modal(), |ui| content(ui));
    }
    step(ctx, events, modal(), |ui| content(ui))
}

fn key(key: egui::Key, modifiers: egui::Modifiers, repeat: bool) -> egui::Event {
    egui::Event::Key { key, physical_key: None, pressed: true, repeat, modifiers }
}

fn enter() -> egui::Event {
    key(egui::Key::Enter, egui::Modifiers::NONE, false)
}

fn escape() -> egui::Event {
    key(egui::Key::Escape, egui::Modifiers::NONE, false)
}

fn click(pos: egui::Pos2) -> Vec<egui::Event> {
    let button = |pressed| egui::Event::PointerButton {
        pos,
        pressed,
        button: egui::PointerButton::Primary,
        modifiers: egui::Modifiers::NONE,
    };
    vec![egui::Event::PointerMoved(pos), button(true), button(false)]
}

fn text<'a>(out: &'a egui::FullOutput, label: &str) -> &'a egui::epaint::TextShape {
    out.shapes.iter().find_map(|shape| match &shape.shape {
        egui::Shape::Text(text) if text.galley.text() == label => Some(text),
        _ => None,
    }).unwrap_or_else(|| panic!("missing text {label:?}"))
}

fn bounds(out: &egui::FullOutput, label: &str) -> egui::Rect {
    let text = text(out, label);
    egui::Rect::from_min_size(text.pos, text.galley.size())
}

/// Centre of a label's visible letters. Labels are centred on their ink, and
/// the font's line box leaves more room below the baseline than above.
fn center_of(out: &egui::FullOutput, label: &str) -> egui::Pos2 {
    text(out, label).visual_bounding_rect().center()
}

fn color_of(text: &egui::epaint::TextShape) -> Color32 {
    text.override_text_color.unwrap_or_else(|| {
        text.galley.job.sections.first().map(|section| section.format.color).unwrap_or(text.fallback_color)
    })
}

/// Every painted rectangle, including the ones egui groups with their shadows.
fn rects(out: &egui::FullOutput) -> Vec<&egui::epaint::RectShape> {
    fn collect<'a>(shape: &'a egui::Shape, rects: &mut Vec<&'a egui::epaint::RectShape>) {
        match shape {
            egui::Shape::Rect(rect) => rects.push(rect),
            egui::Shape::Vec(shapes) => shapes.iter().for_each(|shape| collect(shape, rects)),
            _ => {}
        }
    }
    let mut rects = Vec::new();
    out.shapes.iter().for_each(|shape| collect(&shape.shape, &mut rects));
    rects
}

fn painted(out: &egui::FullOutput, rect: egui::Rect, fill: Color32) -> bool {
    rects(out).iter().any(|shape| shape.rect == rect && shape.fill == fill)
}

/// The accent-filled button: the primary action.
fn primary_button(out: &egui::FullOutput) -> egui::Rect {
    rects(out).iter().find(|shape| shape.fill == theme::accent() && shape.rect.height() == theme::CONTROL_H)
        .map(|shape| shape.rect)
        .expect("primary button")
}

/// A flat action has no idle fill. Its label sits 8 pt inside the button.
fn flat_action(out: &egui::FullOutput, label: &str) -> egui::Rect {
    // A flat action hugs its label: 8 pt of padding on either side.
    let (ink, box_) = (center_of(out, label), bounds(out, label));
    egui::Rect::from_min_size(egui::pos2(box_.left() - 8.0, ink.y - theme::CONTROL_H / 2.0), vec2(box_.width() + 16.0, theme::CONTROL_H))
}

fn focus_ring(out: &egui::FullOutput, rect: egui::Rect, color: Color32) -> bool {
    rects(out).iter().any(|shape| shape.rect == rect && shape.stroke.width == 1.5 && shape.stroke.color == color)
}

/// Distance from a dialog surface's edge to its content.
fn inset(ctx: &egui::Context) -> f32 {
    let style = ctx.global_style();
    f32::from(style.spacing.window_margin.left) + style.visuals.window_stroke.width
}

const REMOVE: usize = 1;
const DONE: usize = 2;
const DESCRIPTION: &str = "A description that is long enough to wrap onto a second line inside the modal.";

fn sample(id: egui::Id) -> Modal {
    Modal::new(id, "Export")
        .description(DESCRIPTION)
        .actions([Action::secondary("Cancel"), Action::destructive("Remove"), Action::primary("Done")])
}

#[test]
fn modal_stacks_title_description_content_and_one_action_row() {
    for dark in [false, true] {
        let ctx = context(dark);
        let p = theme::palette(dark);
        let corner_radius = ctx.global_style().visuals.window_corner_radius;
        let inset = inset(&ctx);
        let id = egui::Id::new("structure");
        let (_, dimmed) = settled(&ctx, vec![], || sample(id), |_| ());
        assert!(painted(&dimmed, egui::Rect::from_min_size(egui::Pos2::ZERO, SCREEN), BACKDROP), "the editor behind should be dimmed");
        let (_, out) = settled(&ctx, vec![], || sample(id).status("Still running"), |ui| {
            ui.label("Content");
        });

        // Centred, on the theme's window frame.
        let modal = ctx.memory(|m| m.area_rect(id)).expect("modal rect");
        assert!((modal.center().to_vec2() - SCREEN / 2.0).length() < 0.01, "{modal:?}");
        assert!((modal.width() - (CONTENT_W + 2.0 * inset)).abs() < 0.01, "{modal:?}");
        let surface = rects(&out).into_iter().find(|shape| shape.rect == modal).expect("modal surface");
        assert!(surface.fill == p.popover && surface.stroke.color == p.control_border && surface.corner_radius == corner_radius,
            "the modal should use the theme's window frame");

        // A title row, then the description, then the content.
        let title = bounds(&out, "Export");
        assert_eq!(color_of(text(&out, "Export")), p.text);
        assert_eq!(text(&out, "Export").galley.job.sections[0].format.font_id, theme::TypeRole::Title.font());
        assert!((title.left() - (modal.left() + inset)).abs() < 0.5, "the title sits at the inset");
        let body = text(&out, DESCRIPTION);
        assert!(body.galley.rows.len() > 1, "the description should wrap");
        assert_eq!(color_of(body), p.secondary);
        let description = bounds(&out, DESCRIPTION);
        assert!((description.left() - title.left()).abs() < 0.5);
        assert!((description.top() - (modal.top() + inset + theme::CONTROL_H + theme::ROW_GAP)).abs() < 0.5,
            "the title row should be one control row");
        let content = bounds(&out, "Content");
        assert!((content.left() - title.left()).abs() < 0.5);
        assert!((content.top() - description.bottom() - theme::GROUP_GAP).abs() < 0.5);

        // One action row: the primary action on the right, the others to its left.
        let primary = primary_button(&out);
        assert!((primary.right() - (modal.right() - inset)).abs() < 0.5, "the primary action sits on the right");
        assert!((primary.bottom() - (modal.bottom() - inset)).abs() < 0.5, "the action row is last");
        assert!(primary.width() >= MIN_ACTION_W - 0.01);
        let done = bounds(&out, "Done");
        assert!((done.center().x - primary.center().x).abs() < 0.5, "Done should be centred in the primary action");
        assert_eq!(color_of(text(&out, "Done")), theme::ON_YELLOW);
        let cancel = flat_action(&out, "Cancel");
        let remove = flat_action(&out, "Remove");
        assert!((remove.right() + theme::ROW_GAP - primary.left()).abs() < 1.0, "Remove should sit one gap left of Done");
        assert_eq!((cancel.center().y, remove.center().y), (primary.center().y, primary.center().y));
        assert_eq!(color_of(text(&out, "Cancel")), p.secondary);
        assert_eq!(color_of(text(&out, "Remove")), p.warning, "a destructive action uses the warning color");
        assert!(!painted(&out, remove, theme::accent()), "a destructive action is never filled like the primary one");

        // A status line sits between the content and the divider over the actions.
        let status = bounds(&out, "Still running");
        assert_eq!(color_of(text(&out, "Still running")), p.secondary);
        assert!((status.top() - content.bottom() - theme::GROUP_GAP).abs() < 0.5);
        let divider = out.shapes.iter().find_map(|shape| match &shape.shape {
            egui::Shape::LineSegment { points, stroke } if stroke.color == p.separator => Some(points),
            _ => None,
        }).expect("divider");
        assert!((divider[0].y - status.bottom() - theme::GROUP_GAP).abs() < 0.5);
        assert!((primary.top() - divider[0].y - theme::GROUP_GAP).abs() < 0.5);
        assert!((divider[0].x - content.left()).abs() < 0.5 && (divider[1].x - primary.right()).abs() < 0.5);
    }
}

#[test]
fn a_modal_without_actions_ends_after_its_content() {
    let ctx = context(false);
    let p = theme::palette(false);
    let id = egui::Id::new("bare");
    let (_, out) = settled(&ctx, vec![], || Modal::new(id, "About"), |ui| {
        ui.label("Content");
    });
    let modal = ctx.memory(|m| m.area_rect(id)).unwrap();
    let content = bounds(&out, "Content");
    assert!((content.bottom() - (modal.bottom() - inset(&ctx))).abs() < 0.5, "nothing should follow the content");
    assert!(!out.shapes.iter().any(|shape| matches!(&shape.shape,
        egui::Shape::LineSegment { stroke, .. } if stroke.color == p.separator)));
}

#[test]
fn a_modal_keeps_its_size_once_it_has_settled() {
    let ctx = context(false);
    let id = egui::Id::new("settled");
    let mut rects = Vec::new();
    for _ in 0..4 {
        step(&ctx, vec![], sample(id), |ui| {
            ui.label("Content");
        });
        if let Some(rect) = ctx.memory(|m| m.area_rect(id)) {
            rects.push(rect);
        }
    }
    let settled = &rects[1..];
    assert!(settled.windows(2).all(|pair| pair[0] == pair[1]), "the modal should stop moving: {rects:?}");
}

#[test]
fn enter_runs_only_the_primary_action() {
    let ctx = context(false);
    let id = egui::Id::new("enter");
    let mut arm = true;
    let inside_clicked = Cell::new(false);
    let mut content = |ui: &mut Ui| {
        let inside = ui.button("Inside");
        if std::mem::take(&mut arm) {
            inside.request_focus();
        }
        inside_clicked.set(inside_clicked.get() | inside.clicked());
    };
    step(&ctx, vec![], sample(id), |ui| content(ui));
    step(&ctx, vec![], sample(id), |ui| content(ui));
    assert!(ctx.memory(|m| m.focused()).is_some(), "the content keeps the focus it took");

    // Enter runs the primary action, not the button that has focus.
    let (response, _) = step(&ctx, vec![enter()], sample(id), |ui| content(ui));
    assert_eq!(response.action, Some(DONE));
    assert!(!inside_clicked.get(), "a focused button inside the modal must not take Enter");
    assert!(!ctx.input(|i| i.key_pressed(egui::Key::Enter)), "the modal claims Enter");

    // Holding Enter doesn't run it again.
    let (response, _) = step(&ctx, vec![key(egui::Key::Enter, egui::Modifiers::NONE, true)], sample(id), |ui| content(ui));
    assert_eq!(response.action, None);
    assert!(!inside_clicked.get(), "a key repeat must not reach the focused button either");

    // Clicking an action still reports that action.
    let (_, out) = step(&ctx, vec![], sample(id), |ui| content(ui));
    let (response, _) = step(&ctx, click(center_of(&out, "Remove")), sample(id), |ui| content(ui));
    assert_eq!(response.action, Some(REMOVE));
    let (response, _) = step(&ctx, click(center_of(&out, "Done")), sample(id), |ui| content(ui));
    assert_eq!(response.action, Some(DONE));
}

#[test]
fn enter_waits_while_the_primary_action_is_disabled_or_a_list_is_open() {
    let ctx = context(false);
    let id = egui::Id::new("waiting");
    let waiting = || {
        Modal::new(id, "Save").actions([Action::secondary("Cancel"), Action::primary("Save key").disabled("Paste a key first")])
    };
    step(&ctx, vec![], waiting(), |_| ());
    let (response, _) = step(&ctx, vec![enter()], waiting(), |_| ());
    assert_eq!(response.action, None, "Enter can't run a disabled action");

    // A modified Enter isn't the modal's to claim.
    let (response, _) = step(&ctx, vec![key(egui::Key::Enter, egui::Modifiers::COMMAND, false)], waiting(), |_| ());
    assert_eq!(response.action, None);
    assert!(ctx.input(|i| i.key_pressed(egui::Key::Enter)), "an unclaimed Enter stays in the frame");

    // With a list open, Enter goes to the list.
    let list = |ui: &mut Ui| {
        ui.data_mut(|d| d.insert_temp(egui::Id::new("snapshot-menu-request"), "combo:codec".to_owned()));
        panel::value_dropdown(ui, "", "combo:codec", &mut 0, [0, 1], |v| if v == 0 { "H.264" } else { "HEVC" });
    };
    step(&ctx, vec![], sample(id), list);
    let (response, _) = step(&ctx, vec![enter()], sample(id), list);
    assert_eq!(response.action, None, "Enter belongs to the open list");
}

#[test]
fn a_modal_can_leave_enter_to_its_editor() {
    let ctx = context(false);
    let id = egui::Id::new("editor");
    let modal = || Modal::new(id, "Script").submit_on_enter(false).actions([Action::primary("Done")]);
    let mut script = String::from("Line one");
    let mut field = None;
    for _ in 0..2 {
        let _ = step(&ctx, vec![], modal(), |ui| {
            let editor = ui.add(egui::TextEdit::multiline(&mut script));
            editor.request_focus();
            field = Some(editor.id);
        });
    }
    assert_eq!(ctx.memory(|m| m.focused()), field);
    let (response, _) = step(&ctx, vec![enter()], modal(), |ui| {
        let editor = ui.add(egui::TextEdit::multiline(&mut script));
        assert_eq!(Some(editor.id), field, "the editor should keep its focus");
    });
    assert_eq!(response.action, None, "Enter should not close an editor");
    assert_eq!(script.matches('\n').count(), 1, "Enter should reach the editor: {script:?}");
}

#[test]
fn escape_and_a_click_outside_close_an_idle_modal_and_are_answered_while_busy() {
    let ctx = context(false);
    let id = egui::Id::new("closing");
    let idle = || Modal::new(id, "Export").actions([Action::secondary("Cancel"), Action::primary("Done")]);
    let (_, out) = settled(&ctx, vec![], idle, |ui| {
        ui.label("Content");
    });
    let (response, _) = step(&ctx, vec![escape()], idle(), |ui| {
        ui.label("Content");
    });
    assert!(response.closed && !response.blocked);
    assert!(!ctx.input(|i| i.key_pressed(egui::Key::Escape)), "the modal claims Esc");

    let modal = ctx.memory(|m| m.area_rect(id)).unwrap();
    let (response, _) = step(&ctx, click(egui::pos2(20.0, 20.0)), idle(), |ui| {
        ui.label("Content");
    });
    assert!(response.closed, "a click outside closes the modal");
    let inside = center_of(&out, "Content");
    assert!(modal.contains(inside));
    let (response, _) = step(&ctx, click(inside), idle(), |ui| {
        ui.label("Content");
    });
    assert!(!response.closed, "a click on the modal's own surface keeps it open");

    // A busy modal keeps its buttons and says why it stays open.
    let status = "The export is running. This window stays open until it finishes or you cancel it.";
    let busy = || Modal::new(id, "Exporting").status(status).closable(false).actions([Action::destructive("Cancel export")]);
    let (response, out) = settled(&ctx, vec![escape()], busy, |_| ());
    assert!(!response.closed && response.blocked, "Esc can't close a busy modal");
    assert!(!ctx.input(|i| i.key_pressed(egui::Key::Escape)), "a busy modal still claims Esc");
    assert!(out.shapes.iter().any(|shape| matches!(&shape.shape,
        egui::Shape::Text(text) if text.galley.text() == status)));
    let (response, _) = step(&ctx, click(egui::pos2(20.0, 20.0)), busy(), |_| ());
    assert!(!response.closed && response.blocked, "a click outside can't close a busy modal");
    let (response, out) = step(&ctx, vec![], busy(), |_| ());
    assert_eq!(response.action, None);
    let (response, _) = step(&ctx, click(center_of(&out, "Cancel export")), busy(), |_| ());
    assert_eq!(response.action, Some(0), "a busy modal keeps its buttons");
}

#[test]
fn the_dismiss_button_closes_an_idle_modal_and_waits_while_busy() {
    let ctx = context(false);
    let id = egui::Id::new("dismiss");
    let idle = || Modal::new(id, "Export").actions([Action::primary("Done")]);
    let _ = settled(&ctx, vec![], idle, |_| ());
    let modal = ctx.memory(|m| m.area_rect(id)).unwrap();
    // The dismiss control is a 20 pt target at the end of the title row.
    let target = egui::Rect::from_min_size(
        egui::pos2(modal.right() - inset(&ctx) - 20.0, modal.top() + inset(&ctx) + 5.0),
        egui::Vec2::splat(20.0),
    );
    assert!(target.intersects(modal));
    let (response, _) = step(&ctx, click(target.center()), idle(), |_| ());
    assert!(response.closed, "the dismiss button should close the modal");
    assert!(!response.blocked);
    let busy = || Modal::new(id, "Exporting").closable(false).actions([Action::destructive("Cancel export")]);
    step(&ctx, vec![], busy(), |_| ());
    let (response, _) = step(&ctx, click(target.center()), busy(), |_| ());
    assert!(!response.closed && !response.blocked, "a busy modal's dismiss button does nothing");
}

#[test]
fn the_backdrop_keeps_clicks_off_the_editor_behind() {
    let ctx = context(false);
    let id = egui::Id::new("blocking");
    let spot = egui::Rect::from_min_size(egui::pos2(40.0, 40.0), egui::Vec2::new(80.0, 30.0));
    let modal = || Modal::new(id, "Export").actions([Action::primary("Done")]);
    let behind_clicked = Cell::new(false);
    let behind = |ui: &mut Ui| {
        behind_clicked.set(behind_clicked.get() | ui.put(spot, egui::Button::new("Behind")).clicked());
    };
    frame(&ctx, vec![], |ui| behind(ui));
    frame(&ctx, click(spot.center()), |ui| behind(ui));
    assert!(behind_clicked.get(), "without a modal the button takes the click");

    behind_clicked.set(false);
    // egui registers a new area's widgets from its second frame.
    for _ in 0..2 {
        frame(&ctx, vec![], |ui| {
            behind(ui);
            modal().show(ui.ctx(), |_| ());
        });
    }
    let mut response = None;
    frame(&ctx, click(spot.center()), |ui| {
        behind(ui);
        response = Some(modal().show(ui.ctx(), |_| ()));
    });
    assert!(!behind_clicked.get(), "the editor behind a modal can't be clicked");
    assert!(response.unwrap().closed, "the click landed on the backdrop");
}

#[test]
fn keyboard_focus_moves_into_the_modal_and_back() {
    let ctx = context(false);
    let p = theme::palette(false);
    let id = egui::Id::new("focus");
    let modal = || Modal::new(id, "Export").actions([Action::secondary("Cancel"), Action::primary("Done")]);
    let mut editor = String::new();
    let mut before = None;
    // A button in the editor takes focus, then the modal opens over it.
    frame(&ctx, vec![], |ui| {
        let button = ui.button("Before");
        button.request_focus();
        before = Some(button.id);
    });
    assert_eq!(ctx.memory(|m| m.focused()), before);
    frame(&ctx, vec![], |ui| {
        let _ = ui.button("Before");
        modal().show(ui.ctx(), |_| ());
    });
    let out = frame(&ctx, vec![], |ui| {
        let _ = ui.button("Before");
        modal().show(ui.ctx(), |_| ());
    });
    assert_ne!(ctx.memory(|m| m.focused()), before, "focus should leave the editor behind");
    assert!(focus_ring(&out, primary_button(&out), p.text), "the primary action should show it has focus");

    // Esc closes the modal and hands focus back.
    let mut closed = false;
    frame(&ctx, vec![escape()], |ui| {
        let _ = ui.button("Before");
        closed = modal().show(ui.ctx(), |_| ()).closed;
    });
    assert!(closed);
    assert_eq!(ctx.memory(|m| m.focused()), before);

    // Content that takes focus on the modal's first frame keeps it.
    frame(&ctx, vec![], |ui| {
        let _ = ui.button("Before");
    });
    let mut field = None;
    frame(&ctx, vec![], |ui| {
        let _ = ui.button("Before");
        modal().show(ui.ctx(), |ui| {
            let editor = ui.add(egui::TextEdit::singleline(&mut editor));
            editor.request_focus();
            field = Some(editor.id);
        });
    });
    assert_eq!(ctx.memory(|m| m.focused()), field, "the modal leaves focus to its content");
}

#[test]
fn actions_keep_their_focus_when_the_content_above_them_changes() {
    let ctx = context(false);
    let p = theme::palette(false);
    let id = egui::Id::new("stable");
    let modal = || Modal::new(id, "Export").actions([Action::secondary("Cancel"), Action::primary("Export MP4")]);
    let (_, first) = settled(&ctx, vec![], modal, |ui| {
        ui.label("Resolution");
    });
    let before = primary_button(&first);
    assert!(focus_ring(&first, before, p.text));
    let (_, grown) = settled(&ctx, vec![], modal, |ui| {
        ui.label("Resolution");
        ui.label("Choose HEVC or reduce resolution.");
    });
    let after = primary_button(&grown);
    assert!(after.top() > before.top(), "the content should have grown");
    assert!(focus_ring(&grown, after, p.text), "focus should stay on the primary action");
}

#[test]
fn a_disabled_export_stays_neutral_and_readable() {
    for dark in [false, true] {
        let ctx = context(dark);
        let id = egui::Id::new("disabled");
        let (_, out) = settled(
            &ctx,
            vec![],
            || Modal::new(id, "Export").actions([Action::primary("Export MP4").disabled("Choose HEVC or reduce resolution")]),
            |ui| {
                ui.label("Content");
            },
        );
        let label = text(&out, "Export MP4");
        assert_eq!(label.opacity_factor, 1.0, "dark={dark}: the label was faded");
        let p = theme::palette(dark);
        assert_eq!(color_of(label), p.secondary);
        let at = label.visual_bounding_rect().center();
        assert!(rects(&out).iter().any(|shape| shape.rect.contains(at) && shape.fill == p.control));
    }
}

#[test]
fn a_destructive_action_hovers_in_the_warning_color() {
    let ctx = context(false);
    let p = theme::palette(false);
    let id = egui::Id::new("hover");
    let (_, idle) = settled(&ctx, vec![], || sample(id), |_| ());
    let remove = center_of(&idle, "Remove");
    let (_, hovered) = step(&ctx, vec![egui::Event::PointerMoved(remove)], sample(id), |_| ());
    let fill = |out: &egui::FullOutput, color| {
        rects(out).iter().find(|shape| shape.fill == color).map(|shape| shape.rect)
    };
    let tint = fill(&hovered, p.warning.gamma_multiply(0.14)).expect("hovering a destructive action should tint it with the warning color");
    assert_eq!(tint.height(), theme::CONTROL_H);
    assert!(tint.contains_rect(bounds(&idle, "Remove")));
    assert_eq!(color_of(text(&hovered, "Remove")), p.warning);
    let cancel = center_of(&idle, "Cancel");
    let (_, hovered) = step(&ctx, vec![egui::Event::PointerMoved(cancel)], sample(id), |_| ());
    let plain = fill(&hovered, p.hover).expect("a secondary action should keep the plain hover");
    assert!(plain.contains_rect(bounds(&idle, "Cancel")));
}

#[test]
fn a_strip_keeps_its_primary_action_at_the_right_edge() {
    let ctx = context(false);
    let p = theme::palette(false);
    let bar = egui::Rect::from_min_size(egui::pos2(100.0, 100.0), vec2(226.0, 40.0));
    let actions = [Action::secondary("Cancel"), Action::primary("Record")];
    let strip_row = |ui: &mut Ui| -> Option<usize> {
        ui.scope_builder(egui::UiBuilder::new().max_rect(bar), |ui| {
            strip(ui, |ui| action_row(ui, egui::Id::new("strip"), &actions, ActionLook::Quiet)).inner
        })
        .inner
    };
    let idle = frame(&ctx, vec![], |ui| assert_eq!(strip_row(ui), None));
    assert!(painted(&idle, bar, p.popover), "the strip should be the shared surface");
    let primary = primary_button(&idle);
    assert!((primary.right() - (bar.right() - 13.0)).abs() < 0.5, "the primary action should sit at the strip's right edge");
    assert!((primary.center().y - bar.center().y).abs() < 0.5);
    let cancel = flat_action(&idle, "Cancel");
    assert!((cancel.right() + theme::ROW_GAP - primary.left()).abs() < 1.0);
    assert!(cancel.left() >= bar.left() + 12.0);
    frame(&ctx, click(cancel.center()), |ui| assert_eq!(strip_row(ui), Some(0)));
    frame(&ctx, click(center_of(&idle, "Record")), |ui| assert_eq!(strip_row(ui), Some(1)));
}

#[test]
fn a_card_shares_the_modal_title_description_and_action_row() {
    let ctx = context(false);
    let p = theme::palette(false);
    let card = Card::new(egui::Id::new("safari"), "Safari")
        .description("Glide — Product tour")
        .actions([Action::secondary("Adjust area"), Action::primary("Record window")]);
    let size_row = |ui: &mut Ui| {
        ui.horizontal(|ui| {
            caption(ui, "1280 × 800 pt");
            let _ = flat_button(ui, "Resize", Some(Icon::AngleDown), false);
        });
    };
    let mut card = Some(card);
    let mut height = 0.0;
    let out = frame(&ctx, vec![], |ui| {
        let card = card.take().unwrap();
        height = card.height(ui, theme::CONTROL_H);
        let rect = egui::Rect::from_min_size(egui::pos2(50.0, 50.0), vec2(CARD_W, height));
        assert_eq!(card.show(ui, rect, size_row), None);
    });
    let inset = inset(&ctx);
    let surface = rects(&out).into_iter().map(|shape| shape.rect).find(|rect| rect.left() == 50.0 && rect.top() == 50.0)
        .expect("card surface");
    assert!(painted(&out, surface, p.popover));
    assert!((surface.width() - CARD_W).abs() < 0.5 && (surface.height() - height).abs() < 0.5, "the card should be exactly its computed size");
    let title = bounds(&out, "Safari");
    assert!((title.left() - (surface.left() + inset)).abs() < 0.5);
    let description = bounds(&out, "Glide — Product tour");
    assert_eq!(color_of(text(&out, "Glide — Product tour")), p.secondary);
    assert!((description.top() - title.bottom() - theme::DETAIL_GAP).abs() < 0.5);
    let size = bounds(&out, "1280 × 800 pt");
    // The size controls sit in a control-height row under the description.
    let row = egui::Rect::from_min_size(egui::pos2(surface.left(), description.bottom() + theme::GROUP_GAP), vec2(CARD_W, theme::CONTROL_H));
    assert!((size.center().y - row.center().y).abs() < 0.5, "the size row should follow the description");
    let primary = primary_button(&out);
    assert!((primary.right() - (surface.right() - inset)).abs() < 0.5);
    assert!((primary.bottom() - (surface.bottom() - inset)).abs() < 0.5);
    let adjust = rects(&out).into_iter().find(|r| r.fill == p.control && r.rect.contains(center_of(&out, "Adjust area"))).unwrap().rect;
    assert!((adjust.right() + theme::ROW_GAP - primary.left()).abs() < 1.0);
}

#[test]
fn a_card_without_a_subtitle_or_content_omits_both_rows() {
    let ctx = context(false);
    let p = theme::palette(false);
    let titled = Card::new(egui::Id::new("titled"), "Safari").description("Glide — Product tour").actions([Action::primary("Record window")]);
    let bare = Card::new(egui::Id::new("bare"), "No windows to select").actions([Action::primary("Record entire display")]);
    let mut cards = Some((titled, bare));
    let mut heights = (0.0, 0.0);
    let size_row = |ui: &mut Ui| {
        ui.horizontal(|ui| {
            caption(ui, "1280 × 800 pt");
        });
    };
    let out = frame(&ctx, vec![], |ui| {
        let (titled, bare) = cards.take().unwrap();
        heights = (titled.height(ui, theme::CONTROL_H), bare.height(ui, 0.0));
        let rect = |x: f32, h: f32| egui::Rect::from_min_size(egui::pos2(x, 50.0), vec2(CARD_W, h));
        titled.show(ui, rect(50.0, heights.0), size_row);
        bare.show(ui, rect(450.0, heights.1), |_| ());
    });
    assert_eq!(heights.0 - heights.1, theme::DETAIL_GAP + theme::BODY_LINE_H + theme::GROUP_GAP + theme::CONTROL_H);
    for (x, height) in [(50.0, heights.0), (450.0, heights.1)] {
        let surface = rects(&out).into_iter().map(|shape| shape.rect).find(|rect| rect.left() == x && rect.top() == 50.0)
            .unwrap_or_else(|| panic!("card at {x}"));
        assert!(painted(&out, surface, p.popover));
        assert!((surface.height() - height).abs() < 0.5, "the card at {x} should be its computed height");
    }
}

#[test]
fn two_surfaces_can_share_a_frame_without_sharing_widget_ids() {
    let ctx = context(false);
    let bar = egui::Rect::from_min_size(egui::pos2(100.0, 400.0), vec2(226.0, 40.0));
    let card_rect = egui::Rect::from_min_size(egui::pos2(100.0, 50.0), vec2(CARD_W, 180.0));
    let actions = [Action::secondary("Cancel"), Action::primary("Record")];
    let draw = |ui: &mut Ui| {
        Card::new(egui::Id::new("card"), "Safari").actions(actions.clone()).show(ui, card_rect, |_| ());
        ui.scope_builder(egui::UiBuilder::new().max_rect(bar), |ui| {
            strip(ui, |ui| action_row(ui, egui::Id::new("strip"), &actions, ActionLook::Quiet))
        });
    };
    // egui paints a warning over the second widget that reuses an id.
    frame(&ctx, vec![], draw);
    let out = frame(&ctx, vec![], draw);
    assert!(
        out.shapes.iter().all(|shape| !matches!(&shape.shape,
            egui::Shape::Text(text) if text.galley.text().contains("widget ID"))),
        "two action rows in one frame must not share widget ids"
    );
}

#[test]
fn a_hint_pill_uses_the_window_surface() {
    let ctx = context(false);
    let p = theme::palette(false);
    let corner_radius = ctx.global_style().visuals.window_corner_radius;
    let mut pill = egui::Rect::NOTHING;
    let out = frame(&ctx, vec![], |ui| {
        pill = hint(ui, egui::pos2(400.0, 60.0), "Drag to select an area");
    });
    assert!((pill.center().to_vec2() - egui::vec2(400.0, 60.0)).length() < 0.01);
    assert!(rects(&out).iter().any(|shape| shape.rect == pill && shape.fill == p.popover && shape.corner_radius == corner_radius));
    let text = bounds(&out, "Drag to select an area");
    assert!((text.center().to_vec2() - pill.center().to_vec2()).length() < 0.6);
    assert!(text.left() - pill.left() >= 10.0 && pill.right() - text.right() >= 10.0);
}

#[test]
fn pickers_are_dark_whatever_the_system_appearance() {
    let ctx = context(false);
    let dark = theme::palette(true);
    let mut popover = None;
    let out = frame(&ctx, vec![], |ui| {
        picker_style(ui);
        popover = Some(pal(ui).popover);
        hint(ui, egui::pos2(400.0, 60.0), "Drag to select an area");
    });
    assert_eq!(popover, Some(dark.popover));
    assert!(rects(&out).iter().any(|shape| shape.fill == dark.popover));
    assert_eq!(color_of(text(&out, "Drag to select an area")), dark.text);
}

fn luminance(c: Color32) -> f32 {
    let [r, g, b, _] = egui::Rgba::from(c).to_array();
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

#[test]
fn the_warning_color_reads_on_every_surface() {
    for dark in [false, true] {
        let p = theme::palette(dark);
        for surface in [p.window, p.sidebar, p.inspector, p.popover] {
            let (a, b) = (luminance(p.warning), luminance(surface));
            assert!((a.max(b) + 0.05) / (a.min(b) + 0.05) >= 4.5, "dark={dark}: warning on {surface:?}");
        }
    }
}
