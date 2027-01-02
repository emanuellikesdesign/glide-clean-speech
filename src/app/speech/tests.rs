use super::*;
use egui::{Context, Event, PointerButton, Pos2, RawInput, Rect};

#[test]
fn cut_separator_aligns_with_the_text_and_takes_one_point() {
    let ctx = Context::default();
    theme::apply(&ctx);
    let mut bottom = 0.;
    let output = crate::app::test_frame(&ctx, RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(280., 40.))),
        ..Default::default()
    }, |ui| {
        ui.spacing_mut().item_spacing.y = 0.;
        ui.add_space(1.);
        let row = ui.available_rect_before_wrap();
        cut_separator(ui, row, 0., 0.);
        cut_separator(ui, row, 1., 0.);
        cut_separator(ui, row, 0., 1.);
        bottom = ui.cursor().top();
    });
    assert_eq!(output.shapes.iter().filter(|s| matches!(s.shape, egui::Shape::LineSegment { .. })).count(), 1);
    let line = output.shapes.iter().find_map(|shape| match &shape.shape {
        egui::Shape::LineSegment { points, .. } => Some(points),
        _ => None,
    }).expect("missing cut separator");
    assert_eq!(line, &[Pos2::new(0., 0.5), Pos2::new(280., 0.5)]);
    assert_eq!(bottom, 1.);
    let margin = cut_margin();
    assert_eq!((margin.left, margin.right), (8, 8));
    let text = theme::BODY_LINE_H + DURATION_GAP + theme::CAPTION_LINE_H;
    assert_eq!(text + margin.sum().y + bottom, 64.);
}

#[test]
fn cut_title_and_metadata_share_the_same_edge_without_order_numbers() {
    let ctx = Context::default();
    theme::apply(&ctx);
    let output = crate::app::test_frame(&ctx, RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(280., 80.))),
        ..Default::default()
    }, |ui| {
        cut_row(ui, (0, 1000.), "uh", "− 0.10 sec", false, false, Action::Restore(0));
    });
    let position = |label: &str| output.shapes.iter().find_map(|shape| match &shape.shape {
        egui::Shape::Text(text) if text.galley.text() == label => Some(text.pos),
        _ => None,
    }).unwrap_or_else(|| panic!("missing {label}"));
    let title = position("uh");
    let metadata = position("− 0.10 sec");
    assert_eq!(title.x, metadata.x);
    assert!(!output.shapes.iter().any(|shape| matches!(&shape.shape,
        egui::Shape::Text(text) if text.galley.text() == "Restore" || text.galley.text().starts_with("1 ·")
    )), "rows should not show order numbers or action labels");
}

#[test]
fn restore_cut_uses_the_undo_direction() {
    let ctx = Context::default();
    theme::apply(&ctx);
    crate::app::test_frame(&ctx, RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(280., 80.))),
        ..Default::default()
    }, |ui| {
        cut_row(ui, (0, 1000.), "uh", "− 0.10 sec", false, false, Action::Restore(0));
    });
    let has_icon = |slug| ctx.data(|data| {
        data.get_temp::<egui::TextureHandle>(egui::Id::new(("chunk-icon", slug))).is_some()
    });
    assert!(has_icon("arrow-rotate-left"));
    assert!(!has_icon("arrow-rotate-right"));
}

#[test]
fn long_cut_keeps_preview_and_restore_in_their_columns() {
    let ctx = Context::default();
    theme::apply(&ctx);
    let width = theme::PANEL_W - 2. * f32::from(theme::PANEL_INSET);
    let words = "a long repeated phrase ".repeat(6);
    let timing = "12:30.0 · −2.3 s · wrapped metadata ".repeat(3);
    let metadata = timing.clone();
    let render = |events: Vec<Event>, selected| {
        let mut action = None;
        let mut row = Rect::NOTHING;
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(width, 400.))),
            events,
            ..Default::default()
        };
        let output = crate::app::test_frame(&ctx, input, |ui| {
            action = cut_row(ui, (11, 750000.), &words, &timing, selected, false, Action::Restore(11)).0;
            assert!(ui.min_rect().width() <= width + 0.5);
            row = ui.min_rect();
        });
        let texture = ctx.data(|data| data.get_temp::<egui::TextureHandle>(
            egui::Id::new(("chunk-icon", widgets::Icon::ArrowRotateLeft.slug())),
        )).unwrap().id();
        let icon = output.shapes.iter().find_map(|shape| match &shape.shape {
            egui::Shape::Mesh(mesh) if mesh.texture_id == texture => Some(mesh.calc_bounds()),
            _ => None,
        }).expect("missing restore icon");
        assert!((icon.center().x - (width - ACTION_SIZE / 2.)).abs() < 0.01);
        assert!((icon.center().y - row.center().y).abs() < 0.01,
            "action icon should be vertically centered: {icon:?} in {row:?}");
        let mut title_rows = None;
        let mut metadata_rows = None;
        let mut title_height = 0.;
        let mut metadata_height = 0.;
        for shape in &output.shapes {
            let egui::Shape::Text(text) = &shape.shape else { continue };
            let is_title = text.galley.text() == words;
            let is_metadata = text.galley.text() == metadata;
            if !is_title && !is_metadata {
                continue;
            }
            let role = if is_title { theme::TypeRole::Body } else { theme::TypeRole::Caption };
            let bounds = text.galley.rect.translate(text.pos.to_vec2());
            assert!(
                row.contains_rect(bounds),
                "row text {:?} escapes the cut: text bounds {bounds:?}, row {row:?}",
                text.galley.text(),
            );
            for placed in &text.galley.rows {
                assert!(
                    (placed.rect().height() - role.line_height()).abs() < 0.5,
                    "row text {:?} does not use its role leading",
                    text.galley.text(),
                );
            }
            if is_title {
                title_rows = Some(text.galley.rows.len());
                title_height = text.galley.size().y;
            } else {
                metadata_rows = Some(text.galley.rows.len());
                metadata_height = text.galley.size().y;
            }
        }
        let title_rows = title_rows.expect("missing cut title");
        assert!(metadata_rows.is_some_and(|rows| rows > 1), "metadata should wrap");
        let expected_height = title_height + DURATION_GAP + metadata_height;
        assert!(
            (row.height() - expected_height).abs() < 0.5,
            "row height {} does not match text height {expected_height}",
            row.height(),
        );
        if selected {
            assert!(title_rows > 1, "selected cut title should wrap");
        }
        (action, row)
    };
    let click = |pos: Pos2, pressed: bool| Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    for selected in [false, true] {
        let (_, row) = render(vec![], selected);
        for (x, expected) in [
            (13., Action::Listen(11)),
            (width - ACTION_SIZE / 2., Action::Restore(11)),
        ] {
            let pos = egui::pos2(x, row.center().y);
            render(vec![], selected);
            render(vec![Event::PointerMoved(pos), click(pos, true)], selected);
            assert_eq!(render(vec![click(pos, false)], selected).0, Some(expected));
        }
    }
    let (_, row) = render(vec![], true);
    let pos = egui::pos2(13., row.bottom() - 2.);
    render(vec![Event::PointerMoved(pos), click(pos, true)], true);
    assert_eq!(render(vec![click(pos, false)], true).0, Some(Action::Listen(11)));
}

#[test]
fn a_hovered_row_lights_up_and_shows_the_preview_icon_beside_its_words() {
    let ctx = Context::default();
    theme::apply(&ctx);
    crate::app::disable_animations(&ctx);
    let width = theme::PANEL_W - 2. * f32::from(theme::PANEL_INSET);
    let words = "a long repeated phrase ".repeat(6);
    let render = |events: Vec<Event>, playing: bool, selected: bool| {
        let (mut action, mut row) = (None, Rect::NOTHING);
        let output = crate::app::test_frame(&ctx, RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(width, 400.))),
            events,
            ..Default::default()
        }, |ui| {
            let (edit, bounds, _) = cut_frame(ui, true, 0, 1000., &words, "− 0.10 sec", selected, playing, Action::Restore(0));
            action = edit;
            row = bounds.rect;
        });
        let p = theme::palette(false);
        let highlight: Vec<_> = output.shapes.iter().filter_map(|shape| match &shape.shape {
            egui::Shape::Rect(rect) if rect.fill == p.hover || rect.fill == p.pressed => Some((rect.rect, rect.fill)),
            _ => None,
        }).collect();
        (action, row, highlight, output)
    };
    // The bounds of an icon painted in this frame, if any.
    let painted = |output: &egui::FullOutput, slug: &str| {
        let texture = ctx.data(|data| data.get_temp::<egui::TextureHandle>(egui::Id::new(("chunk-icon", slug)))).map(|t| t.id())?;
        output.shapes.iter().find_map(|shape| match &shape.shape {
            egui::Shape::Mesh(mesh) if mesh.texture_id == texture => Some(mesh.calc_bounds()),
            _ => None,
        })
    };
    let text_right = width - f32::from(cut_margin().right) - ACTION_SIZE - CUT_GAP - PREVIEW_ROOM;

    // At rest the row is plain and shows no icon.
    let (_, row, highlight, output) = render(vec![], false, false);
    assert!(painted(&output, "play").is_none() && painted(&output, "pause").is_none(), "no icon at rest");
    assert_eq!(highlight.len(), 0, "{highlight:?}");
    assert!((row.width() - width).abs() < 0.5, "the row spans the list: {row:?}");

    // Under the pointer the row highlights and the play icon appears beside the words.
    let pointer = egui::pos2(40., row.center().y);
    let (_, row, highlight, output) = render(vec![Event::PointerMoved(pointer)], false, false);
    assert!(painted(&output, "pause").is_none(), "nothing to pause at rest");
    assert_eq!(highlight.len(), 1, "{highlight:?}");
    assert_eq!(highlight[0], (row, theme::palette(false).hover));
    let icon = painted(&output, "play").expect("the play icon is painted");
    assert!((icon.center().x - (text_right + PREVIEW_ROOM / 2.)).abs() < 1., "{icon:?}");
    // Level with the words, whose block sits a little above the row's middle.
    let words_middle = row.top() + f32::from(cut_margin().top) + (theme::BODY_LINE_H + DURATION_GAP + theme::CAPTION_LINE_H) / 2.;
    assert!((icon.center().y - words_middle).abs() < 1., "{icon:?}");
    // Wrapped words end before the icon's room.
    let title = output.shapes.iter().find_map(|shape| match &shape.shape {
        egui::Shape::Text(text) if text.galley.text() == words => Some(text.galley.rect.translate(text.pos.to_vec2())),
        _ => None,
    }).unwrap();
    assert!(title.right() <= text_right + 0.5, "{title:?} runs under the preview icon at {text_right}");

    // The cut being played keeps its own, darker row.
    let (_, row, highlight, _) = render(vec![], false, true);
    assert_eq!(highlight, vec![(row, theme::palette(false).pressed)]);

    // While it plays, the icon offers a pause.
    let (.., output) = render(vec![Event::PointerMoved(pointer)], true, true);
    assert!(painted(&output, "play").is_none() && painted(&output, "pause").is_some(), "the icon offers a pause while the cut plays");

    // Clicking the words still previews the cut.
    let click = |pressed| Event::PointerButton { pos: pointer, button: PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
    render(vec![Event::PointerMoved(pointer), click(true)], false, false);
    let (action, ..) = render(vec![click(false)], false, false);
    assert_eq!(action, Some(Action::Listen(0)));
}

#[test]
fn accessible_names_distinguish_identical_rows_in_the_accesskit_tree() {
    let ctx = Context::default();
    ctx.enable_accesskit();
    theme::apply(&ctx);
    let output = crate::app::test_frame(&ctx, RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(280., 160.))),
        ..Default::default()
    }, |ui| {
        for row in 0..2 {
            cut_row(ui, (row, 1000.), "um", "0.2 s", false, false, Action::Remove(0, row));
        }
    });
    let update = output.platform_output.accesskit_update.expect("AccessKit tree");
    let mut labels: Vec<_> = update.nodes.iter()
        .filter_map(|(_, node)| node.label())
        .filter(|label| label.contains("cut"))
        .collect();
    labels.sort_unstable();
    assert_eq!(labels, [
        "Preview cut 1: um at 0:01.0 · 0.2 s",
        "Preview cut 2: um at 0:01.0 · 0.2 s",
        "Remove cut 1: um at 0:01.0 · 0.2 s",
        "Remove cut 2: um at 0:01.0 · 0.2 s",
    ]);
}

#[test]
fn empty_summary_shows_positive_zero() {
    assert_eq!(format!("{:.1}", saved_seconds(&Timeline::default())), "0.0");
}

#[test]
fn analysis_returns_matches_without_applying_cuts() {
    use crate::project::model::{Phrase, SpeechMark, SpeechTrack};
    let mut analysed = Timeline::default();
    let mark = SpeechMark { voice_id: None, start: 500., end: 800., words: "um".into() };
    analysed.speech_tracks.push(Arc::new(SpeechTrack {
        voice_id: None, file: "mic.wav".into(), words: vec![],
        phrases: vec![Phrase { range: 0..0, mark }],
    }));
    assert_eq!(crate::engine::cleanup::transcript::reapply(&mut analysed, 3000.), 1);
    let initial = review_timeline(Timeline::default(), analysed.clone(), false, 3000.).unwrap();
    assert_eq!(suggestions(&initial), [(0, 0)]);
    assert!(initial.slices.is_empty() && initial.speech.is_empty());
    let loaded = review_timeline(analysed.clone(), analysed.clone(), true, 3000.).unwrap();
    assert_eq!(loaded, analysed);
    let refreshed = review_timeline(loaded, analysed, false, 3000.).unwrap();
    assert_eq!(suggestions(&refreshed), [(0, 0)]);
    assert!(refreshed.speech.is_empty());
}
