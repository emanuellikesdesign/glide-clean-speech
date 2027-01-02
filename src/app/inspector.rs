//! Inspector: style sections, and properties of the selected timeline item.

use egui::{Color32, CornerRadius, Sense, Stroke, Ui, vec2};

use super::editor::{Deferred, Editor, Selection, Tab};
use super::panel;
use super::theme::{self, pal};
use super::widgets::{self, caption, divided_section, percent, row, section, slider, toggle_row};
use crate::engine::geom::v2;
use crate::engine::spring::SpringConfig;
use crate::project::model::*;

pub fn ui(ui: &mut Ui, ed: &mut Editor) {
    // Project roots isolate inspector widget, animation and focus state even
    // when different projects reuse the same timeline item IDs.
    let tab = (ed.selection == Selection::None).then_some(ed.tab);
    let scope = (ed.package.root.clone(), tab, ed.selection);
    ui.push_id(scope, |ui| ui_inner(ui, ed));
}

fn ui_inner(ui: &mut Ui, ed: &mut Editor) {
    widgets::panel_spacing(ui);
    widgets::inspector_scroll_style(ui);
    if ed.selection == Selection::None && ed.tab == Tab::Transcript {
        if ed.editing_captions {
            widgets::inspector_content(ui);
            caption_lines(ui, ed);
            return;
        }
        // Give unused caption space back to the playback-following transcript.
        let height_id = ui.id().with("caption-height");
        let available = ui.available_height();
        let limit = (available * 0.45).min(320.);
        let height = ui.data(|d| d.get_temp::<f32>(height_id)).unwrap_or(theme::CONTROL_H).min(limit);
        let top = (available - height - theme::TASK_GAP - theme::ROW_GAP).max(0.);
        ui.allocate_ui(vec2(ui.available_width(), top), |ui| {
            super::transcript::panel(ui, ed);
        });
        ui.scope(|ui| {
            widgets::inspector_content(ui);
            widgets::panel_divider(ui);
        });
        let mut draft = ed.project.clone();
        let area = egui::ScrollArea::vertical()
            .id_salt("caption-options")
            .max_height(limit)
            .auto_shrink([false, true])
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden);
        let surface = pal(ui).inspector;
        let measured = widgets::scroll_with_fades_on(ui, area, false, surface, |ui, _| {
            widgets::inspector_content(ui);
            captions(ui, ed, &mut draft);
            ui.min_rect().height()
        });
        ui.data_mut(|d| d.insert_temp(height_id, measured));
        if (measured.min(limit) - height).abs() > 0.5 {
            ui.ctx().request_discard("caption controls changed height");
        }
        ed.commit(draft);
        return;
    }
    let panel = (ed.selection == Selection::None).then_some(ed.tab);
    let area = egui::ScrollArea::vertical()
        .id_salt(("inspector", panel, std::mem::discriminant(&ed.selection)))
        .auto_shrink(false)
        // Long panels fade at their edges instead of showing a scrollbar handle.
        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden);
    let surface = pal(ui).inspector;
    widgets::scroll_with_fades_on(ui, area, false, surface, |ui, _| {
        widgets::inspector_content(ui);
        let mut draft = ed.project.clone();
        if !matches!(ed.selection, Selection::Slice(_) | Selection::Mask(_)) {
            panel::begin(ui);
        }
        match ed.selection {
            Selection::Zoom(id) => zoom_panel(ui, ed, &mut draft, id),
            Selection::Slice(id) => slice_panel(ui, &mut draft, id),
            Selection::Layout(id) => layout_panel(ui, &mut draft, id),
            Selection::VoiceOver(id) => voice_panel(ui, &mut draft, id),
            Selection::Mask(id) => mask_panel(ui, &mut draft, id),
            Selection::None => {
                match ed.tab {
                    Tab::Background => background(ui, ed, &mut draft),
                    Tab::Cursor => cursor(ui, ed, &mut draft),
                    Tab::Camera => {
                        camera(ui, &mut draft, ed.rec.meta.camera.is_some());
                        if draft.style.camera.weatherman && let Some(error) = &ed.preview.camera_error {
                            caption(ui, &format!("Couldn’t remove the camera background: {error}"));
                        }
                    }
                    Tab::Audio => audio(ui, ed, &mut draft),
                    Tab::Fillers => super::speech::panel(ui, ed),
                    Tab::Transcript | Tab::Teleprompter => (),
                    Tab::Shortcuts => shortcuts(ui, &mut draft, ed.rec.keys.len()),
                    Tab::Animation => animation(ui, ed, &mut draft),
                }
            }
        }
        ed.commit(draft);
        selection_actions(ui, ed);
        // Actions that edit the project themselves run after the draft lands.
        match ed.deferred.take() {
            Some(Deferred::StartVoice) => ed.start_voiceover(),
            Some(Deferred::StopVoice) => ed.stop_voiceover(),
            Some(Deferred::Speech(action)) => super::speech::perform(ed, action),
            None => {}
        }
    });
}

fn selection_actions(ui: &mut Ui, ed: &mut Editor) {
    if ed.selection == Selection::None { return; }
    let timeline = &ed.project.timeline;
    let at = |src| ed.preview.scene.map.to_playback_nearest(src);
    let segment = match ed.selection {
        Selection::Zoom(id) => timeline.zooms.iter().find(|z|z.id==id).map(|z|(at(z.start),at(z.end),"Delete zoom")),
        Selection::Layout(id) => timeline.layouts.iter().find(|l|l.id==id).map(|l|(at(l.start),at(l.end),"Delete camera layout")),
        Selection::VoiceOver(id) => timeline.voiceovers.iter().find(|v|v.id==id).map(|v|(at(v.start),at(v.start)+v.playback_ms(),"Delete voice-over")),
        _ => None,
    };
    if let Some((start,end,name))=segment {
        panel::section(ui,"Segment");
        ui.add_space(8.);
        if panel::timing(ui,start,end,name).clicked() { ed.delete_selection(); }
        return;
    }
    widgets::gap(ui, theme::GROUP_GAP);
    if panel_action(ui, "Done") {
        ed.selection = Selection::None;
        return;
    }
    widgets::panel_divider(ui);
    delete_action(ui, ed);
}

pub(super) fn delete_action(ui: &mut Ui, ed: &mut Editor) -> bool {
    let label = match ed.selection {
        Selection::None => return false,
        Selection::Slice(_) => "Delete clip",
        Selection::Zoom(_) => "Delete zoom",
        Selection::Mask(_) => "Delete mask",
        Selection::Layout(_) => "Delete camera layout",
        Selection::VoiceOver(_) => "Delete voice-over",
    };
    let last_clip = matches!(ed.selection, Selection::Slice(_)) && ed.project.timeline.slices.len() <= 1;
    let delete = ui.add_enabled_ui(!last_clip, |ui| {
        widgets::icon_text_button(ui, widgets::Icon::Trash, label, None)
    }).inner;
    if delete.on_hover_text(format!("{label} (⌫)")).on_disabled_hover_text("Keep at least one clip in the timeline.").clicked() {
        ed.delete_selection();
        return true;
    }
    false
}

/// The same delete command as a full-width row for the timeline context menu.
pub(super) fn menu_delete_action(ui: &mut Ui, ed: &mut Editor) -> bool {
    let label = match ed.selection {
        Selection::None => return false,
        Selection::Slice(_) => "Delete clip",
        Selection::Zoom(_) => "Delete zoom",
        Selection::Mask(_) => "Delete mask",
        Selection::Layout(_) => "Delete camera layout",
        Selection::VoiceOver(_) => "Delete voice-over",
    };
    let last_clip = matches!(ed.selection, Selection::Slice(_)) && ed.project.timeline.slices.len() <= 1;
    let delete = widgets::menu_icon_item_enabled(ui, label, widgets::Icon::Trash, !last_clip)
        .on_hover_text(format!("{label} (⌫)"))
        .on_disabled_hover_text("Keep at least one clip in the timeline.");
    if delete.clicked() {
        ed.delete_selection();
        return true;
    }
    false
}

#[cfg(test)]
mod tests;

/// Ask for a PNG or JPEG, check it decodes, and copy it into the package.
fn choose_image(ed: &mut Editor) -> Option<String> {
    let f = rfd::FileDialog::new().add_filter("Images", &["png", "jpg", "jpeg"]).pick_file()?;
    match crate::render::Image::from_png(&f).and_then(|_| ed.package.import_asset(&f, "background")) {
        Ok(rel) => Some(rel),
        Err(e) => {
            ed.status = Some(format!("Couldn't use that image: {e:#}"));
            None
        }
    }
}

const SWATCH_RADIUS: u8 = 6;

fn swatch(ui: &mut Ui, side: f32, selected: bool, name: &str, paint: impl FnOnce(&egui::Painter, egui::Rect)) -> bool {
    let (rect, resp) = ui.allocate_exact_size(egui::Vec2::splat(side), Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    paint(ui.painter(), rect);
    let stroke = if selected { Stroke::new(2.0, pal(ui).accent_line) } else { Stroke::new(1.0, pal(ui).control_border) };
    ui.painter().rect_stroke(rect.shrink(1.0), CornerRadius::same(SWATCH_RADIUS), stroke, egui::StrokeKind::Inside);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, name));
    resp.clicked()
}

fn gradient_swatch(painter: &egui::Painter, rect: egui::Rect, stops: &[(Color, f64)]) {
    let rect = rect.shrink(1.0);
    let outline = widgets::bubble_outline(rect, SWATCH_RADIUS.into(), 0.0);
    let rgb = |(Color([r, g, b, _]), _): (Color, f64)| Color32::from_rgb(r, g, b);
    let left = rgb(stops[0]);
    let right = rgb(stops[stops.len() - 1]);
    let middle = if stops.len() == 3 { rgb(stops[1]) } else { widgets::lerp_color(left, right, 0.5) };
    let mut mesh = egui::Mesh::default();
    for (i, &point) in outline.iter().enumerate() {
        let t = (point.x - rect.left()) / rect.width();
        let color = if t < 0.5 { widgets::lerp_color(left, middle, t * 2.) } else { widgets::lerp_color(middle, right, t * 2. - 1.) };
        mesh.colored_vertex(point, color);
        // Split both horizontal edges so the 50% stop spans the full height.
        let next = outline[(i + 1) % outline.len()];
        if (point.x < rect.center().x) != (next.x < rect.center().x) {
            mesh.colored_vertex(egui::pos2(rect.center().x, point.y), middle);
        }
    }
    let center = mesh.vertices.len() as u32;
    mesh.colored_vertex(rect.center(), middle);
    for i in 0..center {
        mesh.add_triangle(center, i, (i + 1) % center);
    }
    painter.add(mesh);
}

#[derive(Clone, Copy, PartialEq)]
enum K {
    Wall,
    Grad,
    Col,
    Img,
}

const BACKGROUND_OPTIONS: [(K, &str); 3] = [(K::Grad, "Gradient"), (K::Col, "Solid"), (K::Img, "Image")];

fn background_title(background: &Background) -> &'static str {
    if matches!(background, Background::Wallpaper { .. }) { "Background · Wallpaper" } else { "Background" }
}

fn background(ui: &mut Ui, ed: &mut Editor, d: &mut Project) {
    let s = &mut d.style;
    let title = background_title(&s.background);
    panel::title(ui, title);
    {
        if s.padding <= 0.0 && s.device == DeviceFrame::None {
            caption(ui, "The recording covers the background at 0% padding.");
            if panel::action(ui, "Show background with 8% padding").clicked() {
                s.padding = Style::REVEAL_PADDING;
            }
        }
        let mut k = match s.background {
            Background::Wallpaper { .. } => K::Wall,
            Background::Gradient { .. } => K::Grad,
            Background::Color { .. } => K::Col,
            Background::Image { .. } => K::Img,
        };
        let changed = if k == K::Wall {
            widgets::choice(ui, &mut k, &BACKGROUND_OPTIONS)
        } else {
            panel::dropdown(ui, "Type", &mut k, &BACKGROUND_OPTIONS)
        };
        if changed {
            s.background = match k {
                K::Wall => s.background.clone(),
                K::Grad => Background::default(),
                K::Col => Background::Color { color: Color::rgb(52, 120, 246) },
                // Ask for the image straight away; cancelling keeps the old background.
                K::Img => choose_image(ed).map_or_else(|| s.background.clone(), |path| Background::Image { path }),
            };
        }
        widgets::gap(ui, theme::ROW_GAP);
        match &mut s.background {
            // Legacy wallpaper projects keep rendering their saved background.
            // There is intentionally no picker for replacing one wallpaper with another.
            Background::Wallpaper { .. } => {}
            Background::Gradient { angle, stops } => {
                let side = widgets::color_tile_side(ui);
                ui.horizontal(|ui| {
                    // Explicit gaps keep the swatches in a single row.
                    ui.spacing_mut().item_spacing = vec2(0.0, theme::ROW_GAP);
                    for (index, &(name, preset)) in GRADIENTS.iter().enumerate() {
                        if index > 0 {
                            ui.add_space(theme::ROW_GAP);
                        }
                        if swatch(ui, side, stops == preset, name, |p, r| gradient_swatch(p, r, preset)) {
                            *angle = 90.;
                            *stops = preset.to_vec();
                        }
                    }
                });
                panel::slider(ui, "Angle", angle, 0.0..=360.0, 1., "°");
                let count = stops.len();
                for (i, (c, _)) in stops.iter_mut().enumerate() {
                    let label = if i == 0 { "From" } else if i + 1 == count { "To" } else { "Middle" };
                    let rect = panel::trailing(ui, label, 172.);
                    panel::color_field(ui, rect, &format!("Stop {i}"), c);
                }
            }
            Background::Color { color } => {
                let rect = panel::trailing(ui, "Color", 172.);
                panel::color_field(ui, rect, "Background", color);
            }
            Background::Image { path } => {
                ui.horizontal(|ui| {
                    if ui.button("Choose image…").clicked()
                        && let Some(rel) = choose_image(ed)
                    {
                        *path = rel;
                    }
                    if ui.button("Desktop wallpaper").on_hover_text("Use your current macOS desktop picture").clicked() {
                        let tmp = std::env::temp_dir().join(format!("glide-wallpaper-{}.png", std::process::id()));
                        match super::macos::save_desktop_wallpaper(&tmp).and_then(|_| ed.package.import_asset(&tmp, "wallpaper")) {
                            Ok(rel) => *path = rel,
                            Err(e) => ed.status = Some(format!("Couldn't use the desktop wallpaper: {e:#}")),
                        }
                        let _ = std::fs::remove_file(&tmp);
                    }
                });
                caption(ui, &std::path::Path::new(path.as_str()).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "No image".into()));
            }
        }
        // Blurring a flat colour or a gradient changes nothing.
        let blur = matches!(s.background, Background::Wallpaper { .. } | Background::Image { .. });
        super::motion::settings(ui, ui.id().with("background-blur"), blur.then_some(&mut s.background_blur), 0., |ui, blur| {
            panel::slider(ui, "Blur", blur, 0.0..=60.0, 1., "px");
        });
    }
    panel::section(ui, "Frame");
    use crate::project::model::DeviceFrame as D;
    let mut aspects = Aspect::PRESETS.map(|(name, value)| (value, name)).to_vec();
    if !aspects.iter().any(|(value, _)| *value == s.aspect) {
        aspects.push((s.aspect, "Custom"));
    }
    panel::dropdown(ui, "Aspect ratio", &mut s.aspect, &aspects);
    panel::dropdown(ui, "Device", &mut s.device, &[(D::None, "None"), (D::Laptop, "Laptop"), (D::Phone, "Phone"), (D::Tablet, "Tablet")]);
    panel::section(ui, "Style");
    let [padding, inset] = panel::pair(ui);
    panel::number(ui, padding, "Padding", &mut s.padding, 0.0..=40., 1., "%");
    panel::number(ui, inset, "Inset", &mut s.inset.padding, 0.0..=60., 1., " px");
    let color = if s.device == D::None {
        let [radius, color] = panel::pair(ui);
        panel::number(ui, radius, "Radius", &mut s.corner_radius, 0.0..=60., 1., "px");
        color
    } else {
        panel::trailing(ui, "Inset color", 172.)
    };
    // The renderer multiplies the two alpha channels. Only combine them on edit.
    let mut tint = s.inset.color;
    tint.0[3] = (tint.0[3] as f64 * s.inset.alpha).round() as u8;
    let original = tint;
    panel::color_field(ui, color, "Inset", &mut tint);
    if tint != original {
        s.inset.alpha = f64::from(tint.0[3]) / 255.;
        tint.0[3] = 255;
        s.inset.color = tint;
    }
    panel::divider(ui);
    let mut enabled = s.shadow.intensity > 0.;
    let id = ui.id().with(("canvas-shadow", &ed.package.root));
    if panel::switch(ui, "Shadow", &mut enabled, true).changed() {
        if enabled {
            s.shadow.intensity = ui.data(|d| d.get_temp(id)).unwrap_or(Shadow::default().intensity);
        } else {
            ui.data_mut(|d| d.insert_temp(id, s.shadow.intensity));
            s.shadow.intensity = 0.;
        }
    }
    super::motion::collapse(ui, ui.id().with("canvas-shadow-options"), enabled, |ui| {
        panel::shadow(ui, &mut s.shadow);
    });
    panel::divider(ui);
    let recording = v2(ed.rec.meta.screen.width as f64, ed.rec.meta.screen.height as f64);
    if panel::reset_heading(ui, "Crop") {
        s.crop = crate::engine::geom::Rect::UNIT;
    }
    crop_box_model(ui, recording, &mut s.crop);
    caption(ui, &format!("Source resolution · {} × {}", recording.x, recording.y));
}

fn panel_action(ui: &mut Ui, label: &str) -> bool {
    ui.add_sized([ui.available_width(), theme::CONTROL_H], egui::Button::new(label)).clicked()
}

pub(super) fn crop_box_header(ui: &mut Ui, recording: crate::engine::geom::Vec2) {
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new("Crop").font(theme::semibold(theme::BODY)).color(pal(ui).text));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            widgets::caption(ui, &format!("Source · {} × {}", recording.x.round() as u32, recording.y.round() as u32));
        });
    });
    widgets::gap(ui, theme::HEADING_GAP);
}

/// A small, editable box model: the outer rectangle is the source and the
/// quiet center is the portion that remains after cropping.
pub(super) fn crop_box_model(ui: &mut Ui, recording: crate::engine::geom::Vec2, crop: &mut crate::engine::geom::Rect) -> bool {
    let (mut l, mut t, mut r, mut b) = (
        crop.x * 100.0,
        crop.y * 100.0,
        (1.0 - crop.x - crop.w) * 100.0,
        (1.0 - crop.y - crop.h) * 100.0,
    );
    let (outer, _) = ui.allocate_exact_size(vec2(ui.available_width(), super::shadow::PAD_HEIGHT), Sense::hover());
    // Nested radii stay concentric: 8 pt outside, 4 pt after this moat.
    let canvas = outer.shrink(4.0);
    // Preserve a readable center even when both opposing edges are at 45%.
    let max_x = ((canvas.width() - 120.0) / 2.0).max(24.0);
    let max_y = ((canvas.height() - 72.0) / 2.0).max(24.0);
    let inset = |value: f64, max: f32| max * (value as f32 / 45.0).clamp(0.0, 1.0);
    let inner = egui::Rect::from_min_max(
        canvas.min + vec2(inset(l, max_x), inset(t, max_y)),
        canvas.max - vec2(inset(r, max_x), inset(b, max_y)),
    );
    let p = pal(ui);
    let painter = ui.painter();
    painter.rect_filled(outer, CornerRadius::same(8), p.field);
    let accent = |alpha| Color32::from_rgba_unmultiplied(p.accent_line.r(), p.accent_line.g(), p.accent_line.b(), alpha);
    let strength = l.max(r).max(t).max(b);
    if strength > 0.001 {
        painter.rect_filled(canvas, CornerRadius::same(4), accent(14 + (strength as f32 * 0.2) as u8));
    }
    // Uncropped edges inherit the outer radius; cropped inner corners use 6 pt.
    let radius = |value: f64| if value > 0.001 { 6 } else { 4 };
    let corners = CornerRadius {
        nw: radius(l).max(radius(t)),
        ne: radius(r).max(radius(t)),
        sw: radius(l).max(radius(b)),
        se: radius(r).max(radius(b)),
    };
    painter.rect_filled(inner, corners, p.inspector);
    if strength > 0.001 {
        painter.rect_stroke(inner, corners, Stroke::new(1.0, accent(96)), egui::StrokeKind::Inside);
    }
    let dimensions = format!("{} × {}", (recording.x * crop.w).round() as u32, (recording.y * crop.h).round() as u32);
    painter.text(
        outer.center(),
        egui::Align2::CENTER_CENTER,
        dimensions,
        theme::semibold(if outer.width() < 255. { 11. } else { theme::BODY }),
        p.text,
    );

    let left = crop_value(ui, egui::pos2(outer.left() + 40.0, outer.center().y), "left", &mut l);
    let right = crop_value(ui, egui::pos2(outer.right() - 40.0, outer.center().y), "right", &mut r);
    let top = crop_value(ui, egui::pos2(outer.center().x, outer.top() + 23.0), "top", &mut t);
    let bottom = crop_value(ui, egui::pos2(outer.center().x, outer.bottom() - 23.0), "bottom", &mut b);
    if left || right {
        crop.x = l / 100.;
        crop.w = (1. - crop.x - r / 100.).max(0.1);
    }
    if top || bottom {
        crop.y = t / 100.;
        crop.h = (1. - crop.y - b / 100.).max(0.1);
    }
    left || right || top || bottom
}

fn crop_value(ui: &mut Ui, center: egui::Pos2, label: &'static str, value: &mut f64) -> bool {
    let rect = egui::Rect::from_center_size(center, vec2(64.0, theme::CONTROL_H));
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect).id_salt(label));
    panel::number_field(&mut child, rect, ("", label), value, 0.0..=45., 0.5, "%")
}

fn spring_controls(ui: &mut Ui, c: &mut SpringConfig) {
    panel::slider(ui, "Rigidity", &mut c.stiffness, 5.0..=1500., 1., "");
    panel::slider(ui, "Smoothness", &mut c.damping, 5.0..=200., 1., "");
    let mut momentum = egui::remap_clamp(c.mass, 0.1..=15., 0. ..=100.);
    if panel::slider(ui, "Momentum", &mut momentum, 0. ..=100., 0.01, "%") {
        c.mass = egui::remap_clamp(momentum, 0. ..=100., 0.1..=15.);
    }
}

fn percentage(ui: &mut Ui, label: &str, value: &mut f64, min: f64, max: f64) -> bool {
    let mut n = *value * 100.;
    if panel::slider(ui, label, &mut n, min..=max, 1., "%") {
        *value = n / 100.;
        return true;
    }
    false
}

fn cursor_preview_id(ed: &Editor, skin: CursorSkin, image_id: u32) -> egui::Id {
    egui::Id::new(("cursor-style-preview", &ed.package.root, std::mem::discriminant(&skin), image_id))
}

// Recorded pointers can occupy only a small corner of their transparent bitmap.
// Trim the picker thumbnail only; the recording needs the original hotspot.
fn pointer_thumbnail(image: &crate::render::Image) -> egui::ColorImage {
    let (w, h) = (image.width as usize, image.height as usize);
    let (mut left, mut top, mut right, mut bottom) = (w, h, 0, 0);
    for (i, pixel) in image.rgba.chunks_exact(4).enumerate() {
        if pixel[3] < 32 { continue; }
        left = left.min(i % w);
        top = top.min(i / w);
        right = right.max(i % w + 1);
        bottom = bottom.max(i / w + 1);
    }
    if right <= left {
        let (arrow, _, _) = crate::render::cursor_artwork(CursorSkin::Vector, None, None);
        return egui::ColorImage::from_rgba_premultiplied([arrow.width as usize, arrow.height as usize], &arrow.rgba);
    }
    let mut cropped = Vec::with_capacity((right - left) * (bottom - top) * 4);
    for y in top..bottom {
        cropped.extend_from_slice(&image.rgba[(y*w + left)*4..(y*w + right)*4]);
    }
    egui::ColorImage::from_rgba_premultiplied([right - left, bottom - top], &cropped)
}

fn cursor_preview_texture(ui: &Ui, ed: &Editor, skin: CursorSkin) -> egui::TextureHandle {
    let image_id = ed.preview.scene.cursor_image_at(ed.source_at_playhead());
    let id = cursor_preview_id(ed, skin, image_id);
    if let Some(texture) = ui.ctx().data(|d| d.get_temp::<egui::TextureHandle>(id)) {
        return texture;
    }
    let recorded = ed.rec.cursors.iter().find(|c| c.id == image_id);
    let image = crate::render::cursor_artwork(skin, recorded, Some(&ed.package.root)).0;
    let pixels = if skin == CursorSkin::System {
        pointer_thumbnail(&image)
    } else {
        egui::ColorImage::from_rgba_premultiplied([image.width as usize, image.height as usize], &image.rgba)
    };
    let texture = ui.ctx().load_texture(format!("cursor-preview-{skin:?}-{image_id}"), pixels, egui::TextureOptions::LINEAR);
    ui.ctx().data_mut(|d| d.insert_temp(id, texture.clone()));
    texture
}

fn cursor_style_picker(ui: &mut Ui, ed: &Editor, selected: &mut CursorSkin) {
    let options = [(CursorSkin::System, "Original"), (CursorSkin::Vector, "Vector"), (CursorSkin::Touch, "Touch")];
    panel::icon_segments(ui, "", selected, &options, |ui, center, skin, _, active| {
        let p = pal(ui);
        let color = if active { p.accent_text } else { p.text };
        if skin == CursorSkin::Vector {
            widgets::Icon::Cursor.paint(ui, center, 14., color);
            return;
        }
        let texture = cursor_preview_texture(ui, ed, skin);
        let size = if skin == CursorSkin::Touch { 21. } else { 18. };
        let [width, height] = texture.size();
        let scale = size / width.max(height).max(1) as f32;
        let rect = egui::Rect::from_center_size(center, vec2(width as f32 * scale, height as f32 * scale));
        let tint = if active { color } else { Color32::WHITE };
        ui.painter().image(texture.id(), rect, egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.,1.)), tint);
    });
}

fn click_effect_preview(ui: &Ui, center: egui::Pos2, kind: u8, _: &str, active: bool) {
    let p = pal(ui);
    let painter = ui.painter();
    let color = if active { p.accent_text } else { p.text };
    let ink = |alpha| Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), alpha);
    match kind {
        0 => widgets::Icon::Ban.paint(ui, center, 14., color),
        1 => {
            painter.circle_filled(center, 10.0, ink(12));
            painter.circle_filled(center, 7.0, ink(35));
            painter.circle_filled(center, 4.0, ink(160));
        }
        _ => {
            for (radius, alpha) in [(3.0, 170), (5.5, 100), (8.0, 45)] {
                painter.circle_stroke(center, radius, Stroke::new(1.2, ink(alpha)));
            }
            painter.circle_filled(center, 1.5, ink(170));
        }
    }
}

fn click_effect_picker(ui: &mut Ui, value: &mut ClickEffect) {
    let mut active = match value {
        ClickEffect::None => 0,
        ClickEffect::Circle => 1,
        ClickEffect::Ripple { .. } => 2,
    };
    let old = active;
    panel::icon_segments(ui, "", &mut active, &[(0,"None"), (1,"Circle"), (2,"Ripple")], click_effect_preview);
    if old != active {
        *value = match active {
            0 => ClickEffect::None,
            1 => ClickEffect::Circle,
            _ => ClickEffect::Ripple { strength: 2. },
        };
    }
}

fn cursor(ui: &mut Ui, ed: &Editor, d: &mut Project) {
    let c = &mut d.style.cursor;
    let a = &mut d.style.audio;
    let mut show = !c.hide;
    if panel::switch(ui, "Cursor", &mut show, true).changed() { c.hide = !show; }
    super::motion::collapse(ui, ui.id().with("cursor-appearance"), show, |ui| {
        cursor_appearance(ui, ed, c);
    });
    panel::divider(ui);
    panel::switch(ui, "Click sounds", &mut a.click_sounds, true);
    super::motion::collapse(ui, ui.id().with("click-sound-volume"), a.click_sounds, |ui| {
        percentage(ui, "Volume", &mut a.click_volume, 0., 100.);
    });
    super::motion::collapse(ui, ui.id().with("cursor-movement"), show, |ui| {
        panel::section(ui, "Movement");
        smoothing(ui, c);
    });
}

fn smoothing(ui: &mut Ui, c: &mut CursorStyle) {
    super::motion::settings(ui, ui.id().with("cursor-tilt"), c.smoothing.is_some().then_some(&mut c.tilt), 0., |ui, tilt| {
        percentage(ui, "Tilt", tilt, 0., 100.);
    });
    let mut options = vec![(None, "Off"), (Some(SpringConfig::CURSOR_RAPID), "Responsive"),
        (Some(SpringConfig::CURSOR_SMOOTH), "Balanced"), (Some(SpringConfig::CURSOR_MEDIUM), "Gentle")];
    if !options.iter().any(|(v,_)| *v == c.smoothing) { options.push((c.smoothing, "Custom")); }
    panel::dropdown(ui, "Smoothing", &mut c.smoothing, &options);
    super::motion::settings(ui, ui.id().with("cursor-spring"), c.smoothing.as_mut(), 0., spring_controls);
}

fn cursor_appearance(ui: &mut Ui, ed: &Editor, c: &mut CursorStyle) {
    cursor_style_picker(ui, ed, &mut c.skin);
    if ed.rec.mouse.is_empty() { caption(ui, "This recording has no cursor data."); }
    panel::section(ui, "Visibility");
    panel::size_menu(ui, "Size", &mut c.size, 4.);
    let mut idle = c.hide_idle_ms.is_some();
    if panel::toggle_row(ui, "Hide when idle", &mut idle) { c.hide_idle_ms = idle.then_some(2000.); }
    super::motion::settings(ui, ui.id().with("cursor-hide-idle-slider"), c.hide_idle_ms.as_mut(), 0., |ui, idle_ms| {
        panel::slider(ui, "Hide after", idle_ms, 500.0..=10_000., 1., "ms");
    });
    let mut looping = c.loop_ms.is_some();
    if panel::toggle_row(ui, "Loop position at end", &mut looping) { c.loop_ms = looping.then_some(1000.); }
    super::motion::settings(ui, ui.id().with("cursor-loop-slider"), c.loop_ms.as_mut(), 0., |ui, loop_ms| {
        panel::slider(ui, "Loop over", loop_ms, 300.0..=5000., 1., "ms");
    });
    let mut freeze = !looping && c.freeze_ms > 0.;
    let freeze_switch = ui.add_enabled_ui(!looping, |ui| {
        panel::switch(ui, "Freeze at end", &mut freeze, false)
            .on_disabled_hover_text("Turn off Loop position at end to freeze the cursor.")
    }).inner;
    if freeze_switch.changed() { c.freeze_ms = if freeze { 1000. } else { 0. }; }
    let freeze_visible = !looping && c.freeze_ms > 0.;
    super::motion::settings(ui, ui.id().with("cursor-freeze-slider"), freeze_visible.then_some(&mut c.freeze_ms), 0., |ui, freeze_ms| {
        panel::slider(ui, "Freeze for", freeze_ms, 200.0..=5000., 1., "ms");
    });
    panel::section(ui, "Click effects");
    click_effect_picker(ui, &mut c.click_effect);
    let ripple = match &mut c.click_effect {
        ClickEffect::Ripple { strength } => Some(strength),
        _ => None,
    };
    super::motion::settings(ui, ui.id().with("click-ripple-strength"), ripple, 0., |ui, strength| {
        panel::slider(ui, "Strength", strength, 0.5..=5., 0.01, "");
    });
}

pub(super) fn camera(ui: &mut Ui, d: &mut Project, has: bool) {
    panel::begin(ui);
    if !has {
        panel::heading(ui, "Camera");
        caption(ui, "This recording has no camera track. Turn on Camera in Capture before your next recording.");
        return;
    }
    let c = &mut d.style.camera;
    let mut show = !c.hide;
    if panel::switch(ui, "Camera", &mut show, true).changed() { c.hide = !show; }
    super::motion::collapse(ui, ui.id().with("camera-options"), show, |ui| {
        panel::camera_look(ui, c);
        panel::camera_shadow(ui, c);
    });
}

fn captions(ui: &mut Ui, ed: &mut Editor, d: &mut Project) {
    panel::begin(ui);
    let s = &mut d.style.captions;
    panel::switch(ui, "Captions", &mut s.show, true);
    super::motion::settings(ui, ui.id().with("caption-settings"), s.show.then_some(s), 0., |ui, s| {
        slider(ui, "Text size", &mut s.size, 0.5..=2.0, "×");
        if ed.rec.transcript.is_empty() && d.timeline.speech_tracks.is_empty() {
            if ed.rec.meta.mic.is_some() {
                transcribe_controls(ui, ed);
            } else {
                widgets::description(ui, "Record with the microphone to generate captions.");
            }
        } else {
            if ui.add_enabled_ui(ed.voice.is_none() && ed.transcribing.is_none(), |ui| panel::action(ui, "Edit captions")).inner.clicked() {
                ed.editing_captions = true;
            }
            if !d.timeline.speech_tracks.is_empty() { return; }
            let confirm_id = ui.id().with("replace-captions");
            let confirm = ui.data(|d| d.get_temp::<bool>(confirm_id).unwrap_or(false));
            if ed.transcribing.is_some() {
                transcribe_controls(ui, ed);
            } else if confirm {
                caption(ui, "This replaces your captions, including any edits.");
                transcribe_controls(ui, ed);
                if panel::action(ui, "Cancel").clicked() || ed.transcribing.is_some() {
                    ui.data_mut(|d| d.remove::<bool>(confirm_id));
                }
            } else if panel::action(ui, "Transcribe again").clicked() {
                ui.data_mut(|d| d.insert_temp(confirm_id, true));
            }
        }
    });
}

fn caption_lines(ui: &mut Ui, ed: &mut Editor) {
    use crate::engine::captions;
    ui.horizontal(|ui| {
        widgets::heading_text(ui, "Captions");
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if widgets::primary_tool_button(ui, "Done").clicked() { ed.editing_captions = false; }
        });
    });
    let scene = &ed.preview.scene;
    let playback = scene.playback_captions();
    let mut legacy = Vec::new();
    if playback.is_none() {
        for line in captions::lines(&ed.rec.transcript) {
            let start = scene.map.to_playback_nearest(line.start);
            let end = scene.map.to_playback_nearest(line.end);
            if end > start {
                legacy.push((line, start, end));
            }
        }
    }
    let count = playback.map_or(legacy.len(), |rows| rows.len());
    let unit = if count == 1 { "caption" } else { "captions" };
    widgets::description(ui, &format!("{count} {unit} · Press Return for the next line"));
    panel::divider(ui);
    let mut seek = None;
    let mut edited = None;
    let row_id = |i| egui::Id::new(("caption-row", &ed.package.root, i));
    let area = egui::ScrollArea::vertical().id_salt("caption-editor").auto_shrink([false, false])
        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden);
    widgets::scroll_with_fades_on(ui, area, false, pal(ui).inspector, |ui, _| {
        for i in 0..count {
            let (line, time, end) = if let Some(rows) = playback {
                let line = &rows[i].line;
                (line, line.start, line.end)
            } else {
                (&legacy[i].0, legacy[i].1, legacy[i].2)
            };
            let id = row_id(i);
            let mut text = ui.data(|d| d.get_temp::<String>(id)).unwrap_or_else(|| line.text());
            ui.horizontal(|ui| {
                if widgets::flat_button_quiet(ui, &widgets::fmt_time(time), None, false).clicked() { seek = Some(time); }
                let enter = ui.memory(|m| m.has_focus(id)) && ui.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Enter));
                let response = ui.add(egui::TextEdit::multiline(&mut text).id(id).desired_rows(1)
                    .margin(egui::Margin::same(8)).desired_width((ui.available_width() - 30.).max(1.)).font(egui::FontId::proportional(15.)));
                if text.split_whitespace().count() as f64 * 300. > end - time {
                    let (rect, warning) = ui.allocate_exact_size(vec2(18., 18.), Sense::hover());
                    widgets::Icon::TriangleExclamation.paint(ui, rect.center(), 16., pal(ui).accent_text);
                    warning.on_hover_text("Fast reading pace: over 200 words per minute");
                }
                if response.gained_focus() {
                    seek = Some(time);
                    response.scroll_to_me(None);
                }
                if response.changed() { ui.data_mut(|d| d.insert_temp(id, text.clone())); }
                if enter || response.lost_focus() || !ed.editing_captions {
                    ui.data_mut(|d| d.remove::<String>(id));
                    let clean = text.split_whitespace().collect::<Vec<_>>().join(" ");
                    if clean != line.text() { edited = Some((i, clean)); }
                }
                if enter {
                    if i + 1 < count { ui.memory_mut(|m| m.request_focus(row_id(i + 1))); }
                    else { response.surrender_focus(); }
                }
            });
        }
    });
    if let Some((i, text)) = edited {
        if let Some(rows) = playback {
            let mut draft = ed.project.clone();
            rows[i].replace(&mut draft.timeline, &text);
            ed.commit(draft);
        } else {
            let mut words = ed.rec.transcript.clone();
            captions::edit_line(&mut words, &legacy[i].0, &text);
            match crate::project::write_json(&crate::transcribe::transcript_path(&ed.package), &words) {
                Ok(()) => {
                    ed.rec.transcript = words;
                    ed.preview.set_project(&ed.project, &ed.rec);
                }
                Err(e) => ed.status = Some(format!("Couldn't save captions: {e:#}")),
            }
        }
    }
    if let Some(time) = seek && ed.voice.is_none() { ed.seek(time); }
}

/// Quiet status and the Transcribe button (or progress while running).
fn transcribe_controls(ui: &mut Ui, ed: &mut Editor) {
    if ed.transcribing.is_some() {
        ui.horizontal(|ui| {
            ui.spinner();
            caption(ui, "Transcribing with Voxtral…");
        });
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(250));
        return;
    }
    caption(ui, "Voxtral via Mistral. The microphone track is sent to Mistral once and cached.");
    if let Some(error) = &ed.transcribe_error {
        caption(ui, &format!("Transcription failed: {error}"));
        if error.contains("MISTRAL_API_KEY") || error.contains("HTTP 401") || error.contains("Keychain") {
            super::key_settings::button(ui);
        }
    }
    if ed.speech.key_missing() {
        widgets::description(ui, "New audio requires a Mistral API key. Cached results work offline.");
        if panel_action(ui, "Add API key") {
            super::key_settings::request(ui.ctx());
        }
    }
    if panel_action(ui, "Transcribe microphone") {
        ed.start_transcription();
    }
}

fn volume(ui: &mut Ui, label: &str, gain: &mut f64, max: f64) {
    let mut percent = *gain * 100.;
    if slider(ui, label, &mut percent, 0.0..=max * 100., "%") {
        *gain = percent / 100.;
    }
}

fn voice_panel(ui: &mut Ui, d: &mut Project, id: u64) {
    let Some(vo) = d.timeline.voiceovers.iter_mut().find(|vo| vo.id == id) else { return };
    panel::title(ui, "Voice-over");
    percentage(ui, "Volume", &mut vo.volume, 0., 200.);
}

// Empty tracks only need a disclosure. Once audio exists the switch mutes
// the track, keeping the source and its edits for the next time it is enabled.
fn audio_switch(ui: &mut Ui, ed: &Editor, label: &str, populated: bool, muted: &mut bool, recording: bool) -> bool {
    panel::divider(ui);
    let id = ui.id().with((&ed.package.root, label));
    let mut on = recording || if populated { !*muted } else { ui.data(|d| d.get_temp(id).unwrap_or(false)) };
    ui.add_enabled_ui(!recording, |ui| panel::switch(ui, label, &mut on, true));
    if populated || on { *muted = !on; }
    ui.data_mut(|d| d.insert_temp(id, on));
    on
}

fn audio(ui: &mut Ui, ed: &mut Editor, d: &mut Project) {
    let mic = ed.rec.meta.mic.is_some();
    let system = ed.rec.meta.system_audio.is_some();
    let a = &mut d.style.audio;
    let narration = !a.mute_voiceovers && !d.timeline.voiceovers.is_empty();
    let mut mic_on = mic && !a.mute_mic;
    let mut system_on = system && !a.mute_system;
    panel::title(ui, "Audio mix");
    let peaks = *ed.peaks.lock().unwrap_or_else(|e| e.into_inner());
    let silent = |p: Option<f32>| peaks.is_some() && super::editor::TrackPeaks::silent(p);
    if mic {
        let mut on = mic_on;
        if panel::toggle_row(ui, "Microphone", &mut on) {
            a.mute_mic = !on;
            mic_on = on;
        }
        if mic_on && silent(peaks.and_then(|p| p.mic)) { caption(ui, "The microphone track is silent."); }
    }
    super::motion::collapse(ui, ui.id().with("enhance-voice"), mic_on || narration, |ui| {
        panel::toggle_row(ui, "Enhance voice", &mut a.enhance_mic);
    });
    percentage(ui, "Master volume", &mut a.volume, 0., 200.);
    if system {
        let mut on = system_on;
        if panel::toggle_row(ui, "System audio", &mut on) {
            a.mute_system = !on;
            system_on = on;
        }
        if system_on && silent(peaks.and_then(|p| p.system)) { caption(ui, "The system audio track is silent."); }
    }
    super::motion::collapse(ui, ui.id().with("voice-modulation"), mic_on || narration, |ui| {
        panel::section(ui, "Voice modulation");
        // Pitch between presets keeps its exact value and reads as Custom.
        let mut preset = match a.voice_pitch {
            -3.0 => 0,
            0.0 => 1,
            3.0 => 2,
            _ => -1,
        };
        let types = [(0, "Masculine"), (1, "Natural"), (2, "Feminine")];
        let mut options = types.to_vec();
        if preset == -1 {
            options.push((-1, "Custom"));
        }
        if panel::dropdown(ui, "Type", &mut preset, &options) && preset != -1 {
            a.voice_pitch = f64::from(preset - 1) * 3.;
        }
        panel::slider(ui, "Pitch", &mut a.voice_pitch, -3.0..=3., 0.1, " st");
        percentage(ui, "Warmth", &mut a.voice_warmth, 0., 100.);
    });
    let voice_on = audio_switch(ui, ed, "Voice-over", !d.timeline.voiceovers.is_empty(), &mut a.mute_voiceovers, ed.voice.is_some());
    super::motion::collapse(ui, ui.id().with("voiceover-options"), voice_on, |ui| {
        let ducking_available = narration && (mic_on || system_on);
        super::motion::collapse(ui, ui.id().with("voiceover-ducking"), ducking_available, |ui| {
            panel::toggle_row(ui, "Lower recorded audio", &mut a.duck_under_voiceover);
            super::motion::collapse(ui, ui.id().with("voiceover-ducking-level"), a.duck_under_voiceover, |ui| {
                percentage(ui, "Reduced level", &mut a.duck_level, 0., 100.);
            });
        });
        voice_rows(ui, ed, &mut d.timeline.voiceovers);
        if let Some(voice) = &ed.voice {
            if panel::action(ui, &format!("Stop recording · {}", widgets::fmt_time(voice.elapsed() * 1000.))).clicked() {
                ed.deferred = Some(Deferred::StopVoice);
            }
        } else {
            if panel::action(ui, "Record from playhead").on_hover_text("Record narration while the preview plays silently").clicked() {
                ed.deferred = Some(Deferred::StartVoice);
            }
            if crate::capture::camera::builtin_mic_off(None) {
                caption(ui, "Open the lid or choose another microphone in System Settings › Sound.");
            }
        }
    });
    let music_on = audio_switch(ui, ed, "Background music", a.music.is_some(), &mut a.mute_music, false);
    super::motion::collapse(ui, ui.id().with("music-options"), music_on, |ui| {
        let choose = if let Some(path) = &a.music {
            let file = std::path::Path::new(path).file_name().unwrap_or_default().to_string_lossy();
            ui.add(egui::Label::new(file.as_ref()).truncate()).on_hover_text(path);
            percentage(ui, "Volume", &mut a.music_volume, 0., 100.);
            ui.columns(2, |cols| {
                let replace = panel::action(&mut cols[0], "Replace…").clicked();
                if panel::action(&mut cols[1], "Remove").clicked() { a.music = None; }
                replace
            })
        } else {
            panel::action(ui, "Choose music…").clicked()
        };
        if choose && let Some(f) = rfd::FileDialog::new().add_filter("Audio", &["mp3", "m4a", "wav", "aac", "aiff"]).pick_file() {
            a.music = Some(f.to_string_lossy().into_owned());
        }
    });
}

pub(super) fn shortcuts(ui: &mut Ui, d: &mut Project, keys: usize) {
    let s = &mut d.style.shortcuts;
    panel::begin(ui);
    panel::switch(ui, "Keystrokes", &mut s.show, true);
    super::motion::settings(ui, ui.id().with("keystroke-options"), s.show.then_some(s), 0., |ui, s| {
        panel::dropdown(ui, "Show", &mut s.single_keys, &[(false, "Shortcuts only"), (true, "All keys")]);
        panel::key_size(ui, &mut s.size);
        if keys == 0 {
            caption(ui, "No keystrokes were recorded. For your next recording, enable Record keystrokes and allow Input Monitoring in System Settings.");
        }
    });
}

/// Narration takes. A new take unfolds and a deleted one folds away while
/// the rows below it move up.
fn voice_rows(ui: &mut Ui, ed: &Editor, voiceovers: &mut Vec<VoiceOver>) {
    let rows_id = ui.id().with("voiceover-rows");
    let seen_id = rows_id.with("seen");
    let seen = ui.ctx().data(|data| data.get_temp::<bool>(seen_id)).unwrap_or(false);
    let previous: Vec<u64> = ui.ctx().data(|data| data.get_temp(rows_id)).unwrap_or_default();
    let map = &ed.preview.scene.map;
    let mut remove = None;
    let mut rows: Vec<u64> = Vec::new();
    // Returns how visible the row is once this frame is drawn.
    let mut draw = |ui: &mut Ui, id: u64, take: Option<&mut VoiceOver>| {
        // The gap above a row grows and shrinks with the row.
        ui.push_id(id, |ui| {
            let row = ui.id().with("voiceover-row");
            if seen && !previous.contains(&id) {
                super::motion::insert(ui, row);
            }
            super::motion::settings(ui, row, take, 8., |ui, take| {
                let at = map.to_playback_nearest(take.start);
                if panel::timing(ui, at, at + take.playback_ms(), "Delete voice-over").clicked() {
                    remove = Some(take.id);
                }
                percentage(ui, "Volume", &mut take.volume, 0., 200.);
            })
        }).inner
    };
    let mut order: Vec<_> = voiceovers.iter().map(|v| v.id).collect();
    for (index, &id) in previous.iter().enumerate() {
        if !order.contains(&id) {
            order.insert(index.min(order.len()), id);
        }
    }
    for id in order {
        let take = voiceovers.iter_mut().find(|v| v.id == id);
        let present = take.is_some();
        if draw(ui, id, take) > 0. || present { rows.push(id); }
    }
    if let Some(id) = remove { voiceovers.retain(|v| v.id != id); }
    ui.ctx().data_mut(|data| {
        data.insert_temp(rows_id, rows);
        data.insert_temp(seen_id, true);
    });
}

fn motion_blur(ui: &mut Ui, m: &mut MotionBlur) {
    percentage(ui, "Amount", &mut m.amount, 0., 100.);
    percentage(ui, "Cursor", &mut m.cursor, 0., 100.);
    percentage(ui, "Panning", &mut m.screen_move, 0., 100.);
    percentage(ui, "Zoom", &mut m.screen_zoom, 0., 100.);
}

fn animation(ui: &mut Ui, ed: &mut Editor, d: &mut Project) {
    panel::title(ui, "Zoom animation");
    let spring = &mut d.style.screen_spring;
    let mut options = vec![(SpringConfig::SCREEN_FOCUSED, "Focused"), (SpringConfig::SCREEN_SMOOTH, "Smooth")];
    if !options.iter().any(|(cfg,_)| cfg == spring) { options.push((*spring, "Custom")); }
    panel::dropdown(ui, "Type", spring, &options);
    spring_controls(ui, spring);
    panel::section(ui, "Motion blur");
    motion_blur(ui, &mut d.style.motion_blur);
    panel::section(ui, "Automatic zooms");
    panel::slider(ui, "Default level", &mut d.style.default_zoom, 1.2..=4., 0.01, "×");
    if panel::action(ui, "Rebuild zooms from clicks").clicked() {
        let events = crate::engine::events::Events::new(ed.rec.mouse.clone());
        d.timeline.zooms = crate::engine::zoom::auto_zooms(&events.downs, ed.rec.meta.duration_ms, d.style.default_zoom, &mut d.timeline);
    }
    let n = d.timeline.zooms.len();
    caption(ui, &format!("{n} zoom{}", if n == 1 { "" } else { "s" }));
    panel::section(ui, "Typing");
    let runs = crate::engine::typing::ranges(&ed.rec.keys);
    if runs.is_empty() {
        caption(ui, if ed.rec.keys.is_empty() { "No key presses were recorded." } else { "No typing sections found." });
        return;
    }
    let secs: f64 = runs.iter().map(|(s, e)| e - s).sum::<f64>() / 1000.0;
    caption(ui, &format!("{} typing section{} ({secs:.1} s). Speed them up:", runs.len(), if runs.len() == 1 { "" } else { "s" }));
    ui.columns(3, |cols| {
        for (col, speed) in cols.iter_mut().zip([2.0, 3.0, 4.0]) {
            if panel::action(col, &format!("{speed}×")).clicked() {
                let n = crate::engine::typing::speed_up(&mut d.timeline, &runs, speed);
                ed.status = Some(format!("Sped up {n} typing section{} to {speed}×", if n == 1 { "" } else { "s" }));
            }
        }
    });
}

fn zoom_panel(ui: &mut Ui, ed: &Editor, d: &mut Project, id: u64) {
    let Some(z) = d.timeline.zooms.iter_mut().find(|z| z.id == id) else { return };
    let mut enabled = !z.disabled;
    if panel::switch(ui, "Zoom", &mut enabled, true).changed() { z.disabled = !enabled; }
    super::motion::collapse(ui, ui.id().with(("zoom-options", id)), enabled, |ui| {
        let current = match z.mode {
            ZoomMode::Auto => 0,
            ZoomMode::Manual { .. } => 1,
            ZoomMode::FollowMouse => 2,
        };
        let mut mode = current;
        panel::segments(ui, "", &mut mode, &[(0, "Auto"), (1, "Manual"), (2, "Cursor")]);
        caption(ui, "Click the preview to choose where to zoom.");
        panel::slider(ui, "Level", &mut z.scale, 1.0..=5., 0.01, "×");
        panel::section(ui, "Focus");
        let time = ed.source_at_playhead().max(z.start).min(z.end);
        let mut target = ed.preview.scene.zoom_target(z, time);
        if mode != current {
            z.mode = match mode {
                1 => ZoomMode::Manual { target },
                2 => ZoomMode::FollowMouse,
                _ => ZoomMode::Auto,
            };
        }
        if panel::coordinates(ui, &mut target.x, &mut target.y, false) {
            z.mode = ZoomMode::Manual { target };
        }
        panel::toggle_row(ui, "Instant zoom", &mut z.instant);
        let snapping = !matches!(z.mode, ZoomMode::Manual { .. });
        super::motion::settings(ui, ui.id().with(("zoom-edge-snapping", id)), snapping.then_some(&mut z.snap_edges), 0., |ui, edges| {
            percentage(ui, "Edge snapping", edges, 0., 50.);
        });
    });
}

fn selection_timing(ui: &mut Ui, timing: &str) {
    widgets::panel_divider(ui);
    widgets::small_label(ui, timing);
}

fn slice_panel(ui: &mut Ui, d: &mut Project, id: u64) {
    let Some(s) = d.timeline.slices.iter_mut().find(|s| s.id == id) else { return };
    section(ui, "Clip", |ui| {
        row(ui, "Speed", |ui| {
            widgets::combo_box(ui, "clip-speed", theme::PROPERTY_W, format!("{}×", s.speed)).show_ui(ui, |ui| {
                for sp in [0.25, 0.5, 0.75, 1.0, 1.25, 1.5, 2.0, 3.0, 4.0, 8.0] {
                    widgets::selectable_value(ui, &mut s.speed, sp, &format!("{sp}×"));
                }
            });
        });
    });
    divided_section(ui, "Volume", |ui| {
        volume(ui, "Microphone", &mut s.mic_volume, 2.);
        volume(ui, "System audio", &mut s.system_volume, 2.);
    });
    divided_section(ui, "Cursor", |ui| {
        toggle_row(ui, "Hide cursor", &mut s.hide_cursor);
        toggle_row(ui, "Raw cursor movement", &mut s.no_smoothing);
    });
    selection_timing(ui, &format!("Source {} – {}", widgets::fmt_time(s.start), widgets::fmt_time(s.end)));
}

fn layout_panel(ui: &mut Ui, d: &mut Project, id: u64) {
    let Some(l) = d.timeline.layouts.iter_mut().find(|l| l.id == id) else { return };
    panel::title(ui, "Camera layout");
    panel::segments(ui, "", &mut l.kind, &[(LayoutKind::Both, "Both"), (LayoutKind::ScreenOnly, "Screen"), (LayoutKind::CameraOnly, "Camera")]);
    let both = l.kind == LayoutKind::Both;
    super::motion::settings(ui, ui.id().with(("camera-size", id)), both.then_some(&mut l.camera_size), 0., |ui, camera_size| {
        let mut size = camera_size.unwrap_or(d.style.camera.size);
        if percentage(ui, "Camera size", &mut size, 10., 80.) { *camera_size = Some(size); }
    });
}

fn mask_panel(ui: &mut Ui, d: &mut Project, id: u64) {
    use crate::project::model::{Mask, MaskKind};
    let Some(m) = d.timeline.masks.iter_mut().find(|m| m.id == id) else { return };
    section(ui, "Mask", |ui| {
        let before = m.kind;
        widgets::choice(ui, &mut m.kind, &[(MaskKind::Blur, "Blur"), (MaskKind::Pixelate, "Pixelate"), (MaskKind::Highlight, "Highlight")]);
        if m.kind != before {
            m.amount = Mask::default_amount(m.kind);
        }
        match m.kind {
            MaskKind::Blur => slider(ui, "Blur", &mut m.amount, 2.0..=60.0, " px"),
            MaskKind::Pixelate => slider(ui, "Pixel size", &mut m.amount, 4.0..=60.0, " px"),
            MaskKind::Highlight => percent(ui, "Dimming", &mut m.amount, 0.1..=0.95),
        };
        slider(ui, "Roundness", &mut m.radius, 0.0..=60.0, " px");
        divided_section(ui, "Position and size", |ui| {
            widgets::description(ui, "Drag to draw a mask. Drag inside it to move it.");
            widgets::position_and_size_editor(
                ui,
                &mut m.rect.x,
                &mut m.rect.y,
                &mut m.rect.w,
                &mut m.rect.h,
                0.005,
            );
        });
        selection_timing(ui, &format!("{} – {}", widgets::fmt_time(m.start), widgets::fmt_time(m.end)));
    });
}
