use egui::{Event, MouseWheelUnit, Pos2, RawInput, Rect, Shape, TouchPhase, Vec2};
use glide::app::editor::{Editor, Tab};
use glide::app::{inspector, theme};
use glide::project::model::SpeechTrack;
use glide::project::recording::Word;
use glide::render::Gpu;

const WIDTH: f32 = 320.0;
const HEIGHT: f32 = 700.0;

fn words(prefix: &str, count: usize) -> Vec<Word> {
    (0..count)
        .map(|i| {
            let start = 100.0 + i as f64 * 20.0;
            Word {
                text: format!("{prefix}{i:03}"),
                start,
                end: start + 15.0,
            }
        })
        .collect()
}

fn text_pos(output: &egui::FullOutput, text: &str) -> Option<Pos2> {
    output.shapes.iter().find_map(|shape| match &shape.shape {
        Shape::Text(text_shape) if text_shape.galley.text() == text => {
            Some(text_shape.pos + text_shape.galley.mesh_bounds.center().to_vec2())
        }
        _ => None,
    })
}

fn word_positions(output: &egui::FullOutput, prefix: &str) -> Vec<(String, Pos2)> {
    output
        .shapes
        .iter()
        .filter_map(|shape| match &shape.shape {
            Shape::Text(text) if text.galley.text().starts_with(prefix) => Some((
                text.galley.text().to_owned(),
                text.pos + text.galley.mesh_bounds.center().to_vec2(),
            )),
            _ => None,
        })
        .collect()
}

fn largest_movement(
    before: &egui::FullOutput,
    after: &egui::FullOutput,
    prefix: &str,
) -> Option<(String, f32, f32)> {
    let after = word_positions(after, prefix);
    word_positions(before, prefix)
        .into_iter()
        .filter_map(|(text, from)| {
            after
                .iter()
                .find(|(other, _)| other == &text)
                .map(|(_, to)| (text, from.y, to.y))
        })
        .max_by(|a, b| (a.1 - a.2).total_cmp(&(b.1 - b.2)))
}

fn scrollbar_blocks(output: &egui::FullOutput, top: f32, bottom: f32) -> Vec<Rect> {
    output
        .shapes
        .iter()
        .filter_map(|shape| match &shape.shape {
            Shape::Rect(rect)
                if rect.fill.a() > 0
                    && rect.rect.width() <= 12.0
                    && rect.rect.height() >= 24.0
                    && rect.rect.left() >= WIDTH - 30.0
                    && rect.rect.center().y > top
                    && rect.rect.center().y < bottom =>
            {
                Some(rect.rect)
            }
            _ => None,
        })
        .collect()
}

fn edge_scrims(output: &egui::FullOutput, top: f32, bottom: f32) -> Vec<Rect> {
    output
        .shapes
        .iter()
        .filter_map(|shape| match &shape.shape {
            Shape::Mesh(mesh)
                if mesh.vertices.len() > 4
                    && mesh.vertices.first().unwrap().color.a() == 255
                    && mesh.vertices.last().unwrap().color.a() == 0 =>
            {
                let bounds = mesh.calc_bounds();
                ((bounds.height() - theme::SCRIM_SIZE).abs() < 0.5
                    && bounds.width() > 100.0
                    && bounds.bottom() > top
                    && bounds.top() < bottom)
                    .then_some(bounds)
            }
            _ => None,
        })
        .collect()
}

fn wheel(unit: MouseWheelUnit, delta: f32) -> Event {
    Event::MouseWheel {
        unit,
        delta: Vec2::new(0.0, delta),
        phase: TouchPhase::Move,
        modifiers: Default::default(),
    }
}

#[test]
fn transcript_and_caption_options_scroll_under_scrims_without_scrollbar_blocks() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("TranscriptScroll.glide");
    glide::synth::write_package(&path, 3.0, 64, 64).unwrap();
    let mut ed = Editor::open(&path, Gpu::headless().unwrap()).unwrap();
    ed.tab = Tab::Transcript;
    ed.project.style.captions.show = true;
    ed.rec.transcript = words("caption", 80);
    ed.project.timeline.speech_tracks.push(
        SpeechTrack {
            voice_id: None,
            file: "voice.wav".into(),
            words: words("word", 120),
            phrases: vec![],
        }
        .into(),
    );

    ed.preview.set_project(&ed.project, &ed.rec);
    let ctx = egui::Context::default();
    theme::apply(&ctx);
    let mut time = 0.0;
    let mut render = |events: Vec<Event>| {
        time += 0.1;
        let mut output = ctx.run_ui(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(WIDTH, HEIGHT))),
                time: Some(time),
                events,
                ..Default::default()
            },
            |root| {
                egui::CentralPanel::default()
                    .frame(
                        egui::Frame::new()
                            .fill(theme::pal(root).inspector)
                            .inner_margin(egui::Margin::same(0)),
                    )
                    .show(root, |ui| inspector::ui(ui, &mut ed));
            },
        );
        output.textures_delta.clear();
        output
    };

    for _ in 0..5 { render(vec![]); }
    let initial = render(vec![]);
    let caption_top = text_pos(&initial, "Captions").unwrap().y;
    let transcript_top = text_pos(&initial, "Transcript").unwrap().y;
    let bottom = caption_top - theme::CONTROL_H;
    let pointer = Pos2::new(160.0, (transcript_top + bottom) / 2.0);
    let mut top = initial;
    for _ in 0..8 {
        top = render(vec![Event::PointerMoved(pointer)]);
    }

    let blocks = scrollbar_blocks(&top, transcript_top, bottom);
    let scrims = edge_scrims(&top, transcript_top, bottom);
    println!("transcript top={transcript_top} bottom={bottom} pointer={pointer:?}");
    println!("initial scrollbar blocks: {blocks:?}");
    println!("initial edge scrims: {scrims:?}");
    assert!(
        !scrims.is_empty(),
        "missing the transcript's bottom edge scrim"
    );
    assert!(
        blocks.is_empty(),
        "transcript paints a scrollbar block: {blocks:?}"
    );

    let mut scrolled = render(vec![
        Event::PointerMoved(pointer),
        wheel(MouseWheelUnit::Point, -180.0),
    ]);
    for _ in 0..8 {
        scrolled = render(vec![Event::PointerMoved(pointer)]);
    }
    let (text, before, after) = largest_movement(&top, &scrolled, "word")
        .expect("visible words before and after trackpad scrolling");
    println!("trackpad moved {text} from {before} to {after}");
    assert!(
        after < before - 100.0,
        "trackpad scrolling moved the transcript by {}",
        after - before
    );
    assert!(
        edge_scrims(&scrolled, transcript_top, bottom).len() >= 2,
        "scrolled transcript needs both edge scrims"
    );
    assert!(scrollbar_blocks(&scrolled, transcript_top, bottom).is_empty());

    // A wheel tick starts from wherever the trackpad left the view.
    let mut wheeled = render(vec![
        Event::PointerMoved(pointer),
        wheel(MouseWheelUnit::Line, -6.0),
    ]);
    for _ in 0..8 {
        wheeled = render(vec![Event::PointerMoved(pointer)]);
    }
    let first = |out: &egui::FullOutput| {
        word_positions(out, "word").first().map(|(text, _)| text.clone()).unwrap_or_default()
    };
    let before = first(&scrolled);
    let after = first(&wheeled);
    assert!(
        before < after && after.len() == before.len(),
        "wheel scrolling should move past {before}, found {after}",
    );
    assert!(scrollbar_blocks(&wheeled, transcript_top, bottom).is_empty());

    let edit = text_pos(&wheeled, "Edit captions").unwrap();
    for pressed in [true, false] {
        render(vec![Event::PointerMoved(edit), Event::PointerButton {
            pos: edit, pressed, button: egui::PointerButton::Primary, modifiers: Default::default(),
        }]);
    }
    for _ in 0..5 { render(vec![]); }
    let editing = render(vec![]);
    assert!(text_pos(&editing, "Transcript").is_none());
    let caption_pointer = Pos2::new(160.0, HEIGHT / 2.);
    let mut captions = render(vec![
        Event::PointerMoved(caption_pointer),
        wheel(MouseWheelUnit::Point, -120.0),
    ]);
    for _ in 0..8 {
        captions = render(vec![Event::PointerMoved(caption_pointer)]);
    }
    let (text, before, after) = largest_movement(&editing, &captions, "word")
        .expect("visible caption lines before and after caption-options scrolling");
    println!("caption options moved {text} from {before} to {after}");
    assert!(
        after < before - 80.0,
        "caption-options scrolling moved by {}",
        after - before
    );
    assert!(
        edge_scrims(&captions, 0., HEIGHT).len() >= 2,
        "scrolled caption options need both edge scrims"
    );
    assert!(scrollbar_blocks(&captions, 0., HEIGHT).is_empty());
    let done = text_pos(&captions, "Done").unwrap();
    for pressed in [true, false] {
        render(vec![Event::PointerMoved(done), Event::PointerButton {
            pos: done, pressed, button: egui::PointerButton::Primary, modifiers: Default::default(),
        }]);
    }
    for _ in 0..5 { render(vec![]); }
    assert_eq!(first(&wheeled), first(&render(vec![])), "caption edits preserve transcript scroll");
}
