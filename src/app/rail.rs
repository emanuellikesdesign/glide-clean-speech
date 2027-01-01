//! Navigation shared by recording setup and the editor.
use super::{editor::Tab, icons::Icon, theme::pal};
use egui::{Sense, Stroke, StrokeKind, Ui, vec2};

pub const WIDTH: f32 = 52.;
pub(super) const ICON_SIZE: f32 = 16.;

pub(super) fn canvas(ui: &Ui) -> egui::Color32 {
    if ui.visuals().dark_mode { egui::Color32::from_rgb(28, 28, 30) } else { egui::Color32::from_rgb(228, 228, 231) }
}

fn panel(ui: &mut Ui, id: &'static str, contents: impl FnOnce(&mut Ui)) {
    let p = pal(ui);
    egui::Panel::right(id)
        .exact_size(WIDTH)
        .resizable(false)
        .show_separator_line(false)
        .frame(egui::Frame::new().fill(if id == "capture-rail" { p.window } else { canvas(ui) }).inner_margin(4))
        .show(ui, |ui| {
            let height = ui.available_height();
            egui::Frame::new().fill(p.inspector).corner_radius(22).inner_margin(3).stroke(Stroke::new(1., p.separator)).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 2.;
                let area = egui::ScrollArea::vertical().max_height((height - 8.).max(36.))
                    .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden);
                super::widgets::scroll_with_fades_on(ui, area, false, p.inspector, |ui, _| contents(ui));
            });
        });
}

fn highlight(ui: &Ui, index: Option<usize>) {
    let id = ui.id().with("rail-highlight");
    let Some(index) = index else {
        ui.data_mut(|d| d.remove::<bool>(id));
        return;
    };
    if !ui.data(|d| d.get_temp::<bool>(id).unwrap_or(false)) {
        super::motion::set_value(ui, id, index as f32);
        ui.data_mut(|d| d.insert_temp(id, true));
    }
    let y = super::motion::value(ui, id, index as f32) * (36. + ui.spacing().item_spacing.y);
    let rect = egui::Rect::from_min_size(ui.next_widget_position() + vec2(0., y), vec2(36., 36.));
    ui.painter().rect_filled(rect, 18, pal(ui).pressed);
}

pub fn setup(ui: &mut Ui, script: &mut bool) {
    panel(ui, "capture-rail", |ui| {
        highlight(ui, Some(usize::from(*script)));
        let capture = button(ui, None, "Capture", !*script);
        let prompter = button(ui, Some(Tab::Teleprompter), "Teleprompter", *script);
        if capture || prompter {
            *script = prompter;
        }
    });
}

pub fn editor(ui: &mut Ui, selected: Option<Tab>) -> Option<Tab> {
    let mut next = None;
    panel(ui, "editor-rail", |ui| {
        highlight(ui, Tab::ALL.iter().position(|(tab, _)| Some(*tab) == selected));
        for (tab, label) in Tab::ALL {
            if button(ui, Some(tab), label, selected == Some(tab)) {
                next = Some(tab);
            }
        }
    });
    next
}

pub(super) const fn icon(tab: Option<Tab>) -> Icon {
    match tab {
        None => Icon::VideoCamera,
        Some(Tab::Background) => Icon::Video,
        Some(Tab::Cursor) => Icon::Cursor,
        Some(Tab::Camera) => Icon::Camera,
        Some(Tab::Animation) => Icon::Bolt,
        Some(Tab::Audio) => Icon::VolumeHigh,
        Some(Tab::Transcript) => Icon::AlignTextJustify,
        Some(Tab::Fillers) => Icon::CommentsSlash,
        Some(Tab::Shortcuts) => Icon::Command,
        Some(Tab::Teleprompter) => Icon::Indent,
    }
}

fn button(ui: &mut Ui, tab: Option<Tab>, label: &str, selected: bool) -> bool {
    let (rect, response) = ui.allocate_exact_size(vec2(36., 36.), Sense::click());
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    response.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, selected, label));
    let p = pal(ui);
    let painter = ui.painter();
    if response.is_pointer_button_down_on() {
        painter.rect_filled(rect, 18, p.pressed);
    } else if !selected && response.hovered() {
        painter.rect_filled(rect, 18, p.hover);
    }
    if response.has_focus() {
        painter.rect_stroke(rect, 18, Stroke::new(1.5, p.text), StrokeKind::Inside);
    }
    let amount = super::motion::toggle(ui, response.id.with("selected"), selected);
    let color = super::widgets::lerp_color(if response.hovered() { p.text } else { p.secondary }, p.accent_text, amount);
    icon(tab).paint(ui, rect.center(), ICON_SIZE, color);
    if response.clicked() {
        ui.ctx().request_repaint();
    }
    if response.hovered() && !response.is_pointer_button_down_on() {
        super::widgets::left_tooltip(ui, &response, 12., label);
    }
    response.clicked()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn highlight_moves_between_tabs_and_snaps_with_reduced_motion() {
        let ctx = egui::Context::default();
        super::super::theme::apply(&ctx);
        let render = |time, selected, duration| {
            let out = crate::app::test_frame(&ctx, egui::RawInput {
                time: Some(time), ..Default::default()
            }, |ui| {
                ui.style_mut().animation_time = duration;
                ui.spacing_mut().item_spacing.y = 2.;
                highlight(ui, Some(selected));
            });
            out.shapes.iter().find_map(|s| match &s.shape {
                egui::Shape::Rect(r) if r.rect.size() == vec2(36., 36.) => Some(r.rect.top()),
                _ => None,
            }).unwrap()
        };
        let start = render(0., 0, 0.16);
        assert_eq!(render(0.01, 2, 0.16), start);
        let mid = render(0.09, 2, 0.16);
        let end = render(0.2, 2, 0.16);
        assert!(start < mid && mid < end);
        assert_eq!(end - start, 76.);
        assert_eq!(render(0.21, 0, 0.), start);
    }

    #[test]
    fn transcript_tooltip_has_compact_balanced_padding() {
        let ctx = egui::Context::default();
        super::super::theme::apply(&ctx);
        let render = |events| crate::app::test_frame(&ctx, egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(800., 600.))),
            events,
            ..Default::default()
        }, |ui| { editor(ui, None); });
        render(vec![]);
        render(vec![egui::Event::PointerMoved(egui::pos2(774., 178.))]);
        let out = render(vec![]);
        let text = out.shapes.iter().find_map(|s| match &s.shape {
            egui::Shape::Text(t) if t.galley.text() == "Transcript" => Some(egui::Rect::from_min_size(t.pos, t.galley.size())),
            _ => None,
        }).unwrap();
        let frame = out.shapes.iter().find_map(|s| match &s.shape {
            egui::Shape::Rect(r) if r.rect.contains_rect(text) && r.rect.height() < 50. => Some(r.rect),
            _ => None,
        }).unwrap();
        assert!((frame.center() - text.center()).length() <= 1.);
        assert!((frame.width() - text.width() - 16.).abs() <= 1., "{frame:?} {text:?}");
        assert!((frame.height() - text.height() - 10.).abs() <= 1., "{frame:?} {text:?}");
    }

    #[test]
    fn rail_has_equal_top_and_right_insets() {
        for capture in [true, false] {
            let ctx = egui::Context::default();
            let out = crate::app::test_frame(&ctx, egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(800., 600.))),
                ..Default::default()
            }, |ui| {
                if capture { setup(ui, &mut false); } else { editor(ui, None); }
            });
            let rail = out.shapes.iter().find_map(|s| match &s.shape {
                egui::Shape::Rect(r) if r.corner_radius == egui::CornerRadius::same(22) => Some(r.rect),
                _ => None,
            }).unwrap();
            assert_eq!(rail.top(), 800. - rail.right());
        }
    }

    #[test]
    fn capture_setup_rail_paints_its_navigation_glyphs() {
        let ctx = egui::Context::default();
        super::super::theme::apply(&ctx);
        let out = crate::app::test_frame(&ctx, egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(800., 600.))),
            ..Default::default()
        }, |ui| { setup(ui, &mut false); });
        let painted: std::collections::BTreeSet<_> = out.shapes.iter().filter_map(|s| match &s.shape {
            egui::Shape::Mesh(m) if m.texture_id != egui::TextureId::default() => Some(m.texture_id),
            _ => None,
        }).collect();
        let expected: std::collections::BTreeSet<_> = ["video-camera", "indent"].iter().map(|slug| {
            ctx.data(|d| d.get_temp::<egui::TextureHandle>(egui::Id::new(("chunk-icon", *slug))))
                .unwrap_or_else(|| panic!("rail did not load the {slug} mask")).id()
        }).collect();
        assert_eq!(painted, expected);
    }

    #[test]
    fn editor_rail_paints_the_svg_repo_navigation_glyphs() {
        let ctx = egui::Context::default();
        super::super::theme::apply(&ctx);
        let out = crate::app::test_frame(&ctx, egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(800., 600.))),
            ..Default::default()
        }, |ui| { editor(ui, None); });
        let painted: std::collections::BTreeSet<_> = out.shapes.iter().filter_map(|s| match &s.shape {
            egui::Shape::Mesh(m) if m.texture_id != egui::TextureId::default() => Some(m.texture_id),
            _ => None,
        }).collect();
        let expected: std::collections::BTreeSet<_> = [
            "video", "camera", "volume-high", "indent",
            "align-text-justify", "comments-slash", "cursor", "bolt", "command",
        ].iter().map(|slug| {
            ctx.data(|d| d.get_temp::<egui::TextureHandle>(egui::Id::new(("chunk-icon", *slug))))
                .unwrap_or_else(|| panic!("rail did not load the {slug} mask")).id()
        }).collect();
        assert_eq!(painted, expected);
    }

    #[test]
    fn hover_shows_panel_name_on_the_left_without_a_delay() {
        let ctx = egui::Context::default();
        super::super::theme::apply(&ctx);
        let render = |events| {
            crate::app::test_frame(&ctx, egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(800., 600.))),
                events,
                ..Default::default()
            }, |ui| { editor(ui, None); })
        };
        render(vec![]);
        render(vec![egui::Event::PointerMoved(egui::pos2(774., 74.))]);
        let out = render(vec![]);
        assert_eq!(out.platform_output.cursor_icon, egui::CursorIcon::PointingHand);
        assert!(out.shapes.iter().any(|s| matches!(&s.shape,
            egui::Shape::Text(t) if t.galley.text() == "Camera"
                && t.pos.x + t.galley.size().x < 800. - WIDTH)));
    }
}
