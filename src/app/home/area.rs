//! Recording setup's Area dimensions: the display as a box model, with the
//! area outlined in it.

use egui::{Align2, FontId, Ui, pos2, vec2};

use super::super::{theme, widgets};
use super::fit_area;

/// Sizes worth recording in one click: width, height and label.
const PRESETS: [(f64, f64, &str); 3] = [
    (1280.0, 720.0, "1280×720"),
    (1920.0, 1080.0, "1920×1080"),
    (1080.0, 1080.0, "1080×1080"),
];

/// Edit an area on a display of `display` points, drawn as a box model of
/// the display. The numbers at its top-left corner place the area and the
/// two in the middle set its size, in points. Returns whether the area
/// changed. A changed area always lies on the display.
pub(super) fn dimensions(ui: &mut Ui, area: &mut [f64; 4], display: (f64, f64)) -> bool {
    let (width, height) = display;
    widgets::box_header(ui, "Area", "Display", display);
    let kept = crate::engine::geom::Rect::new(area[0] / width, area[1] / height, area[2] / width, area[3] / height);
    let pad = widgets::box_pad(ui, &widgets::BoxModel { source: display, kept }, "");
    let outer = pad.outer;
    let mut changed = false;

    // How far the area's top-left corner is from the display's.
    let (mut left, mut top) = (area[0], area[1]);
    let moved_left = widgets::box_field(
        ui,
        pos2(outer.left() + 40.0, outer.center().y),
        64.0,
        "",
        "Left",
        &mut left,
        0.0..=width - area[2],
        1.0,
        " pt",
    );
    let moved_top = widgets::box_field(
        ui,
        pos2(outer.center().x, outer.top() + 23.0),
        64.0,
        "",
        "Top",
        &mut top,
        0.0..=height - area[3],
        1.0,
        " pt",
    );
    if moved_left || moved_top {
        area[0] = left;
        area[1] = top;
        changed = true;
    }

    // The size, in the middle: width × height.
    let (mut w, mut h) = (area[2], area[3]);
    let center = outer.center();
    let (field, gap) = (54.0, 5.0);
    let resized_width = widgets::box_field(
        ui,
        pos2(center.x - field / 2.0 - gap, center.y),
        field,
        "",
        "Width",
        &mut w,
        8.0..=width,
        1.0,
        "",
    );
    let resized_height = widgets::box_field(
        ui,
        pos2(center.x + field / 2.0 + gap, center.y),
        field,
        "",
        "Height",
        &mut h,
        8.0..=height,
        1.0,
        "",
    );
    ui.painter().text(center, Align2::CENTER_CENTER, "×", FontId::proportional(13.0), theme::pal(ui).secondary);
    if resized_width || resized_height {
        area[2] = w.max(8.0);
        area[3] = h.max(8.0);
        changed = true;
    }

    if changed {
        fit_area(area, width, height);
    }
    widgets::caption(ui, "The corner numbers place the area. The two in the middle set its size.");
    ui.horizontal(|ui| {
        ui.spacing_mut().button_padding.x = 2.0;
        let button_width = (ui.available_width() - 2.0 * theme::ROW_GAP) / 3.0;
        for (w, h, name) in PRESETS {
            let button = egui::Button::new(theme::text(theme::TypeRole::CompactButton, name, theme::pal(ui).text))
                .min_size(vec2(button_width, theme::CONTROL_H));
            if ui.add_enabled(w <= width && h <= height, button).on_disabled_hover_text("Larger than this display").clicked() {
                area[2] = w;
                area[3] = h;
                fit_area(area, width, height);
                changed = true;
            }
        }
    });
    changed
}
