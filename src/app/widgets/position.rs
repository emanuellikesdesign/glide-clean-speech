use super::*;

/// Outline of a camera bubble filling `rect`, clockwise: a rounded rect with
/// corner radius `radius`, or a superellipse when `n` > 0.
pub fn bubble_outline(rect: egui::Rect, radius: f32, n: f32) -> Vec<egui::Pos2> {
    let c = rect.center();
    let (hw, hh) = (rect.width() / 2.0, rect.height() / 2.0);
    if n > 0.0 {
        return (0..128)
            .map(|i| {
                let t = i as f32 / 128.0 * std::f32::consts::TAU;
                let (ct, st) = (t.cos(), t.sin());
                c + vec2(ct.signum() * ct.abs().powf(2.0 / n) * hw, st.signum() * st.abs().powf(2.0 / n) * hh)
            })
            .collect();
    }
    let r = radius.clamp(0.0, hw.min(hh));
    let mut pts = Vec::with_capacity(4 * 17);
    // Corner centres, starting top right and going clockwise (y down).
    for (k, (sx, sy)) in [(1.0, -1.0), (1.0, 1.0), (-1.0, 1.0), (-1.0, -1.0)].into_iter().enumerate() {
        let cc = c + vec2(sx * (hw - r), sy * (hh - r));
        let a0 = -std::f32::consts::FRAC_PI_2 + k as f32 * std::f32::consts::FRAC_PI_2;
        for j in 0..=16 {
            let a = a0 + j as f32 / 16.0 * std::f32::consts::FRAC_PI_2;
            pts.push(cc + vec2(a.cos(), a.sin()) * r);
        }
    }
    pts
}

fn dimensions(ui: &mut Ui, width: &mut f64, height: &mut f64, min: f64, max: f64) -> bool {
    let [left, right] = panel::pair(ui);
    let range = min * 100. ..=max * 100.;
    let step = (min * 100.).clamp(0.5, 1.);
    let w = panel::percent(ui, left, "Width", width, range.clone(), step);
    let h = panel::percent(ui, right, "Height", height, range, step);
    w || h
}

/// Shared surface for the inspector's direct-manipulation canvases: the
/// shadow stage, crop box, position grid and position pad.
#[derive(Clone, Copy)]
pub struct ControlCanvas {
    pub rect: egui::Rect,
}

impl ControlCanvas {
    pub const RADIUS: u8 = 8;
    pub const INSET: f32 = 18.0;

    pub fn new(rect: egui::Rect) -> Self {
        Self { rect }
    }

    pub fn interior(&self) -> egui::Rect {
        self.rect.shrink(Self::INSET)
    }

    pub fn fill(&self, painter: &egui::Painter, p: theme::Palette) {
        painter.rect_filled(self.rect, CornerRadius::same(Self::RADIUS), p.field);
    }

    pub fn outline(&self, painter: &egui::Painter, p: theme::Palette) {
        painter.rect_stroke(
            self.rect,
            CornerRadius::same(Self::RADIUS),
            Stroke::new(1.0, p.control_border),
            egui::StrokeKind::Inside,
        );
    }

    pub fn surface(&self, painter: &egui::Painter, p: theme::Palette) {
        self.fill(painter, p);
        self.outline(painter, p);
    }

    pub fn focus_ring(&self, painter: &egui::Painter, p: theme::Palette) {
        painter.rect_stroke(
            self.rect.expand(2.0),
            CornerRadius::same(Self::RADIUS + 2),
            Stroke::new(Knob::RING_WIDTH, p.accent_line),
            egui::StrokeKind::Outside,
        );
    }

    /// Paint the outline and focus ring above canvas contents.
    pub fn chrome(&self, painter: &egui::Painter, p: theme::Palette, focused: bool) {
        self.outline(painter, p);
        if focused {
            self.focus_ring(painter, p);
        }
    }
}

/// One circular anchor or drag handle. Selected anchors and handles use the
/// accent fill; idle anchors stay neutral. Hover and press add a text ring,
/// while keyboard focus uses the accent focus ring.
#[derive(Clone, Copy)]
pub struct Knob {
    pub center: egui::Pos2,
    pub selected: bool,
    pub hovered: bool,
    pub pressed: bool,
    pub focused: bool,
}

impl Knob {
    pub const RADIUS: f32 = 9.0;
    pub const CENTER_RADIUS: f32 = 2.5;
    pub const RING_RADIUS: f32 = 11.0;
    pub const RING_WIDTH: f32 = 1.5;

    pub fn new(center: egui::Pos2, selected: bool) -> Self {
        Self { center, selected, hovered: false, pressed: false, focused: false }
    }

    pub fn hovered(mut self, hovered: bool) -> Self {
        self.hovered = hovered;
        self
    }

    pub fn pressed(mut self, pressed: bool) -> Self {
        self.pressed = pressed;
        self
    }

    pub fn focused(mut self, focused: bool) -> Self {
        self.focused = focused;
        self
    }

    pub fn interactive(mut self, response: &Response) -> Self {
        self.hovered = response.hovered();
        self.pressed = response.is_pointer_button_down_on();
        self.focused = response.has_focus();
        self
    }

    pub fn paint(&self, painter: &egui::Painter, p: theme::Palette, dark: bool) {
        if !self.selected && !self.hovered && !self.pressed && !self.focused {
            painter.circle_filled(self.center, Self::CENTER_RADIUS, p.secondary);
            return;
        }
        let fill = if self.selected { theme::accent() } else if dark { p.control } else { p.pressed };
        painter.circle_filled(self.center, Self::RADIUS, fill);
        if self.focused {
            painter.circle_stroke(self.center, Self::RING_RADIUS, Stroke::new(Self::RING_WIDTH, p.accent_line));
        } else if self.hovered || self.pressed {
            painter.circle_stroke(self.center, Self::RING_RADIUS, Stroke::new(Self::RING_WIDTH, p.text));
        }
        painter.circle_filled(
            self.center,
            Self::CENTER_RADIUS,
            if self.selected { theme::ON_YELLOW } else { p.secondary },
        );
    }
}

/// Radio affordance shared by position grids and the shadow stage.
pub fn radio_dot(ui: &Ui, response: &Response, center: egui::Pos2, selected: bool) {
    Knob::new(center, selected)
        .interactive(response)
        .paint(ui.painter(), pal(ui), ui.visuals().dark_mode);
}

const ANCHORS: [&str; 9] = [
    "Top left", "Top center", "Top right",
    "Middle left", "Center", "Middle right",
    "Bottom left", "Bottom center", "Bottom right",
];

/// Row-major anchors, with the origin in the upper left. Custom values leave all dots unselected.
pub fn position_grid(ui: &mut Ui, label: &str, selected: Option<usize>) -> Option<usize> {
    let mut choice = None;
    control_row(ui, label, 96., |ui| {
        let p = pal(ui);
        let (rect, _) = ui.allocate_exact_size(vec2(theme::PROPERTY_W.min(ui.available_width()), 96.), Sense::hover());
        let canvas = ControlCanvas::new(rect);
        canvas.surface(ui.painter(), p);
        let bounds = canvas.interior();
        for (i, name) in ANCHORS.iter().enumerate() {
            let center = bounds.lerp_inside(vec2((i % 3) as f32 / 2., (i / 3) as f32 / 2.));
            let hit = egui::Rect::from_center_size(center, vec2(32., 30.));
            let response = ui.interact(hit, ui.next_auto_id().with(i), Sense::click());
            if ui.input(|input| input.pointer.any_pressed()) && response.is_pointer_button_down_on() {
                response.request_focus();
            }
            let active = selected == Some(i);
            response.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, ui.is_enabled(), active, format!("{label}: {name}")));
            radio_dot(ui, &response, center, active);
            if response.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(*name).clicked() {
                choice = Some(i);
            }
        }
    });
    choice
}

pub fn position_picker(ui: &mut Ui, label: &str, x: &mut f64, y: &mut f64, room: (f64, f64)) {
    let point = |i: usize| ((i % 3) as f64 * room.0 / 2., (i / 3) as f64 * room.1 / 2.);
    let selected = (0..9).find(|&i| {
        let (px, py) = point(i);
        (px - *x).abs() < 1e-6 && (py - *y).abs() < 1e-6
    });
    if let Some(i) = position_grid(ui, label, selected) {
        (*x, *y) = point(i);
    }
}

/// Continuous position editor with a draggable pad and attached X/Y controls.
/// `room` is the normalized distance available to the positioned element.
pub fn position_editor(ui: &mut Ui, label: &str, x: &mut f64, y: &mut f64, room: (f64, f64)) {
    position_controls(ui, label, x, y, room, true);
}

/// Continuous position-and-size editor for a normalized rectangle. Size changes
/// clamp the position so the rectangle stays inside the unit frame.
pub fn position_and_size_editor(
    ui: &mut Ui,
    x: &mut f64,
    y: &mut f64,
    width: &mut f64,
    height: &mut f64,
    min_size: f64,
) {
    let room = ((1.0 - *width).max(0.0), (1.0 - *height).max(0.0));
    panel::begin(ui);
    panel::bounded_coordinates(ui, x, y, false, room);
    if dimensions(ui, width, height, min_size, 1.) {
        *x = (*x).clamp(0.0, (1.0 - *width).max(0.0));
        *y = (*y).clamp(0.0, (1.0 - *height).max(0.0));
    }
}

fn position_controls(ui: &mut Ui, label: &str, x: &mut f64, y: &mut f64, room: (f64, f64), show_label: bool) {
    const PAD: f32 = 96.0;
    const FIELDS_H: f32 = 2.0 * theme::CONTROL_H + theme::ROW_GAP;
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = theme::ROW_GAP;
        if show_label {
            heading_text(ui, label);
        }
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = theme::ROW_GAP;
            let (rect, _) = ui.allocate_exact_size(vec2(PAD, PAD), Sense::hover());
            draggable_position_pad(ui, rect, label, x, y, room);
            ui.allocate_ui_with_layout(
                vec2(ui.available_width(), PAD),
                egui::Layout::top_down(egui::Align::LEFT),
                |ui| {
                    ui.spacing_mut().item_spacing.y = theme::ROW_GAP;
                    ui.add_space((PAD - FIELDS_H) / 2.0);
                    scrub_percent(ui, "X", x, 0., room.0.max(0.));
                    scrub_percent(ui, "Y", y, 0., room.1.max(0.));
                },
            );
        });
    });
}

fn draggable_position_pad(ui: &mut Ui, rect: egui::Rect, label: &str, x: &mut f64, y: &mut f64, room: (f64, f64)) {
    const GUIDE_HIT_RADIUS: f32 = 12.0;
    let enabled = ui.is_enabled();
    let mut response = ui.interact(
        rect,
        ui.next_auto_id().with("continuous-position"),
        if enabled { Sense::click_and_drag() } else { Sense::hover() },
    );
    if ui.input(|input| input.pointer.any_pressed()) && response.is_pointer_button_down_on() {
        response.request_focus();
    }
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Slider, enabled, label));
    let canvas = ControlCanvas::new(rect);
    let bounds = canvas.interior();
    let normalized = |value: f64, room: f64| {
        if room > 0.0 { (value / room).clamp(0.0, 1.0) as f32 } else { 0.0 }
    };
    let guide_at = |index: usize| {
        bounds.lerp_inside(vec2((index % 3) as f32 / 2.0, (index / 3) as f32 / 2.0))
    };
    let visible = |guide: egui::Pos2, center: egui::Pos2| {
        guide.distance(center) >= Knob::RING_RADIUS + Knob::CENTER_RADIUS + Knob::RING_WIDTH
    };
    let nearest_guide = |pos: egui::Pos2, center: egui::Pos2| {
        (0..ANCHORS.len()).find(|&index| {
            let guide = guide_at(index);
            visible(guide, center) && guide.distance(pos) <= GUIDE_HIT_RADIUS
        })
    };

    let pointer = ui.input(|i| i.pointer.interact_pos());
    let current_center = bounds.lerp_inside(vec2(normalized(*x, room.0), normalized(*y, room.1)));
    let position_at = |pos: egui::Pos2| {
        let nx = ((pos.x - bounds.left()) / bounds.width().max(1.0)).clamp(0.0, 1.0) as f64;
        let ny = ((pos.y - bounds.top()) / bounds.height().max(1.0)).clamp(0.0, 1.0) as f64;
        (nx * room.0.max(0.0), ny * room.1.max(0.0))
    };
    let current_click = position_at(current_center);
    let clicked_guide = if response.clicked() {
        pointer.and_then(|pos| nearest_guide(pos, current_center))
    } else {
        None
    };
    if (response.clicked() || response.dragged()) && let Some(pos) = pointer {
        let next = if let Some(index) = clicked_guide {
            (((index % 3) as f64 / 2.0) * room.0.max(0.0), ((index / 3) as f64 / 2.0) * room.1.max(0.0))
        } else {
            position_at(pos)
        };
        // The knob center already went through f32 layout conversion. Clicking
        // it without dragging must not write that round-trip back into the model.
        let noop_click = response.clicked() && clicked_guide.is_none() && next == current_click;
        if !noop_click && next != (*x, *y) {
            (*x, *y) = next;
            response.mark_changed();
        }
    }
    if response.has_focus() {
        ui.memory_mut(|memory| {
            memory.set_focus_lock_filter(
                response.id,
                egui::EventFilter {
                    horizontal_arrows: true,
                    vertical_arrows: true,
                    ..Default::default()
                },
            );
        });
        let (left, right, up, down) = ui.input(|input| {
            (
                input.num_presses(egui::Key::ArrowLeft),
                input.num_presses(egui::Key::ArrowRight),
                input.num_presses(egui::Key::ArrowUp),
                input.num_presses(egui::Key::ArrowDown),
            )
        });
        if left + right + up + down > 0 {
            let dx = (right as i32 - left as i32) as f64 * room.0.max(0.0) * 0.01;
            let dy = (down as i32 - up as i32) as f64 * room.1.max(0.0) * 0.01;
            *x = (*x + dx).clamp(0.0, room.0.max(0.0));
            *y = (*y + dy).clamp(0.0, room.1.max(0.0));
            response.mark_changed();
        }
    }

    let p = pal(ui);
    let dark = ui.visuals().dark_mode;
    let painter = ui.painter();
    canvas.surface(painter, p);
    let center = bounds.lerp_inside(vec2(normalized(*x, room.0), normalized(*y, room.1)));
    let hovered_guide = if response.hovered() {
        pointer.and_then(|pos| nearest_guide(pos, center))
    } else {
        None
    };
    for index in 0..ANCHORS.len() {
        let guide = guide_at(index);
        if !visible(guide, center) {
            continue;
        }
        let hovered = hovered_guide == Some(index);
        if hovered && guide.distance(center) < Knob::RING_RADIUS + Knob::RADIUS + Knob::RING_WIDTH {
            painter.circle_filled(guide, Knob::CENTER_RADIUS, p.text);
        } else {
            Knob::new(guide, false).hovered(hovered).paint(painter, p, dark);
        }
    }
    Knob::new(center, true)
        .hovered(response.hovered() && hovered_guide.is_none())
        .pressed(response.is_pointer_button_down_on() && hovered_guide.is_none())
        .paint(painter, p, dark);
    if response.has_focus() {
        canvas.focus_ring(painter, p);
    }
    let cursor = if response.dragged() {
        egui::CursorIcon::Grabbing
    } else if hovered_guide.is_some() {
        egui::CursorIcon::PointingHand
    } else {
        egui::CursorIcon::Grab
    };
    let hint = match hovered_guide {
        Some(index) => format!("{label} · {}", ANCHORS[index]),
        None => format!("{label} · drag anywhere to position"),
    };
    let _ = response.on_hover_cursor(cursor).on_hover_text(hint);
}
