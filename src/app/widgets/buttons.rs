use super::*;

#[derive(Clone, Copy, PartialEq)]
pub(super) enum TextButtonKind {
    Flat,
    Quiet,
    Menu,
    MenuControl,
    MenuIcon,
    IconText,
    Toggle,
    /// A flat button in the warning color for an action that can't be undone.
    Destructive,
}

pub fn dismiss(ui: &mut Ui, label: &str) -> Response {
    let (rect, response, hot) = round_target(ui, label);
    let ink = if hot { pal(ui).text } else { pal(ui).secondary };
    for y in [-4., 4.] {
        let delta = vec2(4., y);
        ui.painter().line_segment([rect.center() - delta, rect.center() + delta], Stroke::new(1.5, ink));
    }
    response.on_hover_text(label)
}

/// Show or hide a secret. While it is hidden the button shows an eye; once it
/// can be read, the same eye with a slash across it.
pub fn reveal(ui: &mut Ui, shown: bool, label: &str) -> Response {
    let (rect, response, hot) = round_target(ui, label);
    let ink = if hot { pal(ui).text } else { pal(ui).secondary };
    let c = rect.center();
    // Two lids that meet at the corners.
    for side in [-1., 1.] {
        let lid = |x: f32, y: f32| pos2(c.x + x, c.y + side * y);
        ui.painter().add(egui::Shape::CubicBezier(egui::epaint::CubicBezierShape {
            points: [lid(-7., 0.), lid(-3.5, 6.5), lid(3.5, 6.5), lid(7., 0.)],
            closed: false,
            fill: Color32::TRANSPARENT,
            stroke: egui::epaint::PathStroke::new(1.5, ink),
        }));
    }
    if shown {
        ui.painter().line_segment([c + vec2(-5.5, -5.), c + vec2(5.5, 5.)], Stroke::new(1.5, ink));
    } else {
        ui.painter().circle_filled(c, 2.25, ink);
    }
    response.on_hover_text(label)
}

/// A 20 pt round target: a quiet fill on hover, a ring on focus and a
/// pointing-hand cursor.
fn round_target(ui: &mut Ui, label: &str) -> (egui::Rect, Response, bool) {
    let (rect, response) = allocate_button(ui, vec2(20., 20.), ui.is_enabled());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), label));
    let p = pal(ui);
    let hot = response.hovered() || response.has_focus();
    if hot {
        ui.painter().circle_filled(rect.center(), 10., if response.is_pointer_button_down_on() { p.pressed } else { p.hover });
    }
    if response.has_focus() {
        ui.painter().circle_stroke(rect.center(), 9., Stroke::new(1., p.accent_line));
    }
    (rect, response, hot)
}

// Font line boxes include space for descenders, even in all-caps labels.
pub(super) fn label_top(center: f32, galley: &egui::Galley) -> f32 {
    center - if galley.mesh_bounds.is_positive() { galley.mesh_bounds.center().y } else { galley.size().y / 2. }
}

pub(super) fn allocate_button(ui: &mut Ui, size: egui::Vec2, enabled: bool) -> (egui::Rect, Response) {
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, response) = ui.allocate_exact_size(size, sense);
    (rect, hand(response, enabled))
}

pub(super) fn toolbar_fill(ui: &Ui, response: &Response, enabled: bool, selected: bool) -> Color32 {
    let p = pal(ui);
    let selection = motion::toggle(ui, response.id.with("selection"), selected && enabled);
    let hover = motion::toggle(ui, response.id.with("hover"), enabled && response.hovered() && !selected);
    let resting = lerp_color(Color32::TRANSPARENT, p.hover, hover);
    if response.is_pointer_button_down_on() { p.pressed } else { lerp_color(resting, p.pressed, selection) }
}

/// A leading glyph: a Chunk mask, or a texture such as an application icon.
pub(super) enum Leading {
    Chunk(Icon),
    Texture(egui::TextureHandle),
}

/// Hover and selection change paint without changing the hit area.
pub(super) fn text_button(
    ui: &mut Ui, label: &str, icon: Option<Icon>, selected: bool, enabled: bool,
    size: egui::Vec2, kind: TextButtonKind,
) -> Response {
    text_button_leading(ui, label, icon.map(Leading::Chunk), selected, enabled, size, kind)
}

pub(super) fn text_button_leading(
    ui: &mut Ui, label: &str, leading: Option<Leading>, selected: bool, enabled: bool,
    size: egui::Vec2, kind: TextButtonKind,
) -> Response {
    let enabled = enabled && ui.is_enabled();
    let (rect, response) = allocate_button(ui, size, enabled);
    // Popup state controls the arrow independently of the button's fill.
    let disclosure_open = selected != response.clicked();
    let selected = selected && !matches!(leading, Some(Leading::Chunk(Icon::AngleDown)));
    if kind != TextButtonKind::MenuControl {
        response.widget_info(|| match kind {
            TextButtonKind::Toggle => egui::WidgetInfo::selected(egui::WidgetType::Checkbox, enabled, selected, label),
            TextButtonKind::IconText | TextButtonKind::Quiet | TextButtonKind::MenuIcon | TextButtonKind::Destructive => {
                egui::WidgetInfo::labeled(egui::WidgetType::Button, enabled, label)
            }
            TextButtonKind::MenuControl => unreachable!(),
            _ => egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, enabled, selected, label),
        });
    }
    let p = pal(ui);
    let menu = matches!(kind, TextButtonKind::Menu | TextButtonKind::MenuControl | TextButtonKind::MenuIcon);
    let leading_icon = matches!(kind, TextButtonKind::IconText | TextButtonKind::Toggle | TextButtonKind::MenuIcon);
    let destructive = kind == TextButtonKind::Destructive;
    let selection = motion::toggle(ui, response.id.with("selection"), selected && enabled);
    let pressed = enabled && response.is_pointer_button_down_on();
    let hover = motion::toggle(ui, response.id.with("hover"), enabled && response.hovered() && !selected);
    let resting_fill = if pressed {
        if destructive { p.warning.gamma_multiply(0.26) } else { p.pressed }
    } else {
        lerp_color(Color32::TRANSPARENT, if destructive { p.warning.gamma_multiply(0.14) } else { p.hover }, hover)
    };
    let selected_fill = if menu || kind == TextButtonKind::Toggle { p.pressed } else { theme::accent() };
    let fill = if enabled { lerp_color(resting_fill, selected_fill, selection) } else { Color32::TRANSPARENT };
    if fill.a() > 0 {
        ui.painter().rect_filled(rect, CornerRadius::same(6), fill);
    }
    if response.has_focus() {
        ui.painter().rect_stroke(rect, 6, Stroke::new(1.5, p.text), egui::StrokeKind::Inside);
    }
    let resting_color = if !enabled && menu {
        p.secondary
    } else if !enabled {
        p.tertiary
    } else if destructive {
        p.warning
    } else if kind == TextButtonKind::Quiet || (leading_icon && kind != TextButtonKind::MenuIcon) {
        lerp_color(p.secondary, p.text, hover)
    } else {
        p.text
    };
    let selected_color = if !enabled {
        resting_color
    } else if selected && kind == TextButtonKind::Toggle {
        p.text
    } else if selected && !menu {
        theme::ON_YELLOW
    } else {
        resting_color
    };
    let color = lerp_color(resting_color, selected_color, selection);
    let icon_room = if leading_icon {
        // A texture row ends with a checkmark when selected.
        if matches!(leading, Some(Leading::Texture(_))) { 20.0 } else { 0.0 }
    } else if leading.is_some() || menu {
        20.0
    } else {
        0.0
    };
    let left = rect.left() + 8.0 + if leading_icon { 20.0 } else { 0.0 };
    let max_width = (rect.right() - 8.0 - icon_room - left).max(0.0);
    let mut job = theme::singleline_job(theme::TypeRole::Button, label, color);
    job.wrap.max_width = max_width;
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    let galley = ui.painter().layout_job(job);
    let at = egui::pos2(left, label_top(rect.center().y, &galley));
    ui.painter().galley(at, galley, color);
    let mut check = kind == TextButtonKind::Menu && selection > 0.0;
    if let Some(leading) = leading {
        let center = if leading_icon {
            egui::pos2(rect.left() + 16.0, rect.center().y)
        } else {
            egui::pos2(rect.right() - 16.0, rect.center().y)
        };
        match leading {
            Leading::Chunk(icon) => {
                let size = if matches!(icon, Icon::AngleDown | Icon::AngleRight) { 12.0 } else { 16.0 };
                if matches!(icon, Icon::AngleDown) {
                    chevron(ui, center, size, color, disclosure_open);
                } else {
                    icon.paint(ui, center, size, color);
                }
            }
            Leading::Texture(texture) => {
                let tint = if enabled { Color32::WHITE } else { Color32::from_white_alpha(110) };
                ui.painter().image(texture.id(), egui::Rect::from_center_size(center, egui::Vec2::splat(16.0)), egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0)), tint);
                check = selection > 0.0;
            }
        }
    }
    if check {
        Icon::Checkmark.paint(
            ui,
            egui::pos2(rect.right() - 14.0, rect.center().y),
            8.0 + 4.0 * selection,
            p.accent_text.linear_multiply(selection),
        );
    }
    response
}

fn label_width_for_role(ui: &Ui, label: &str, role: theme::TypeRole) -> f32 {
    ui.painter()
        .layout_no_wrap(label.to_owned(), role.font(), pal(ui).text)
        .size()
        .x
}

pub(super) fn label_width(ui: &Ui, label: &str) -> f32 {
    label_width_for_role(ui, label, theme::TypeRole::Button)
}

pub(in crate::app) fn button_width(ui: &Ui, label: &str, has_icon: bool) -> f32 {
    label_width(ui, label) + 16.0 + if has_icon { 20.0 } else { 0.0 }
}

pub(super) const TOOL_PAD: f32 = 8.0;
const TOOL_ICON_SIZE: f32 = 16.0;
const TOOL_LABEL_X: f32 = 32.0;
pub(super) const TOOL_CHEVRON_SIZE: f32 = 12.0;
const TOOL_MENU_LEFT: f32 = TOOL_PAD + 4.;
pub(super) const TOOL_MENU_CHROME: f32 = TOOL_MENU_LEFT + 28.;
pub(super) const TOOL_MENU_MIN_WIDTH: f32 = 2.0 * TOOL_PAD + TOOL_CHEVRON_SIZE;

/// Width of the toolbar button used by the timeline and the editor title bar.
pub(in crate::app) fn tool_button_width(ui: &Ui, label: &str) -> f32 {
    label_width(ui, label) + TOOL_LABEL_X + TOOL_PAD
}

/// Paint the shared icon-and-label content inside an existing button rect.
pub(in crate::app) fn paint_tool_button(ui: &Ui, rect: egui::Rect, icon: Icon, label: &str, icon_tint: Option<Color32>, color: Color32) {
    icon.paint(ui, pos2(rect.left() + TOOL_ICON_SIZE, rect.center().y), TOOL_ICON_SIZE, icon_tint.unwrap_or(color));
    let galley = ui.painter().layout_no_wrap(label.into(), theme::TypeRole::Button.font(), color);
    let at = pos2(rect.left() + TOOL_LABEL_X, label_top(rect.center().y, &galley));
    ui.painter().galley(at, galley, color);
}

/// The shared toolbar action: 30 pt high, 16 pt icon at 16 pt, label at 32 pt,
/// and 8 pt padding on the outside. `icon_tint` is used for the record dot.
pub(in crate::app) fn tool_button(ui: &mut Ui, icon: Icon, label: &str, icon_tint: Option<Color32>) -> Response {
    let width = tool_button_width(ui, label);
    symbol_button(ui, label, true, vec2(width, theme::CONTROL_H), true, |ui, center, color| {
        let rect = egui::Rect::from_center_size(center, vec2(width, theme::CONTROL_H));
        paint_tool_button(ui, rect, icon, label, icon_tint, color);
    })
}

/// A trailing-chevron toolbar button. Returns the response and whether the
/// label was elided to fit `max_width`. The label yields before the chevron,
/// and neither paint nor allocation exceeds the supplied width.
pub(in crate::app) fn tool_menu_button(ui: &mut Ui, label: &str, max_width: f32, selected: bool) -> (Response, bool) {
    let title = |s: &str| theme::singleline_job(theme::TypeRole::Button, s, pal(ui).text);
    let natural = ui.painter().layout_job(title(label));
    let natural_width = natural.size().x + TOOL_MENU_CHROME;
    let width = natural_width.min(max_width.max(0.0));
    let elided = !label.is_empty() && natural_width > width;
    let room = width - TOOL_MENU_CHROME;
    let galley = if !elided {
        Some(natural)
    } else if room >= ui.painter().layout_job(title("…")).size().x {
        let mut job = title(label);
        job.wrap.max_width = room;
        job.wrap.max_rows = 1;
        job.wrap.break_anywhere = true;
        Some(ui.painter().layout_job(job))
    } else {
        None
    };
    let (rect, response) = ui.allocate_exact_size(vec2(width, theme::TOOLBAR_BUTTON), Sense::click());
    let response = hand(response, true);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, label));
    // Menu popups toggle after the button is painted. Derive the next state from
    // the click so the opening and closing frames do not show stale paint.
    let open = selected != response.clicked();
    let p = pal(ui);
    let fill = toolbar_fill(ui, &response, true, open);
    // The same filled toolbar control as Record, without the split divider.
    ui.painter().rect(rect, 8, p.control, Stroke::new(1., p.control_border), egui::StrokeKind::Inside);
    if fill.a() > 0 {
        ui.painter().rect_filled(rect, 8, fill);
    }
    if response.has_focus() {
        ui.painter().rect_stroke(rect, 8, Stroke::new(1.5, p.text), egui::StrokeKind::Inside);
    }
    if let Some(galley) = galley && galley.size().x <= room + 0.01 {
        ui.painter().galley(pos2(rect.left() + TOOL_MENU_LEFT, label_top(rect.center().y, &galley)), galley, p.text);
    }
    let chevron_size = TOOL_CHEVRON_SIZE.min(width);
    let chevron_pad = if width >= TOOL_MENU_MIN_WIDTH {
        TOOL_PAD
    } else {
        ((width - chevron_size) / 2.0).max(0.0)
    };
    if chevron_size > 0.0 {
        let color = if open || response.hovered() || response.is_pointer_button_down_on() {
            p.text
        } else {
            p.secondary
        };
        chevron(
            ui,
            pos2(rect.right() - chevron_pad - chevron_size / 2.0, rect.center().y),
            chevron_size,
            color,
            open,
        );
    }
    (response, elided)
}

/// A borderless button with an optional trailing Chunk icon.
pub fn flat_button(ui: &mut Ui, label: &str, icon: Option<Icon>, selected: bool) -> Response {
    let width = button_width(ui, label, icon.is_some());
    text_button(ui, label, icon, selected, true, vec2(width, theme::CONTROL_H), TextButtonKind::Flat)
}

/// Tertiary action: discoverable, but quieter than the document and primary action.
pub fn flat_button_quiet(ui: &mut Ui, label: &str, icon: Option<Icon>, selected: bool) -> Response {
    let width = button_width(ui, label, icon.is_some());
    text_button(ui, label, icon, selected, true, vec2(width, theme::CONTROL_H), TextButtonKind::Quiet)
}

/// Flat button with fixed bounds, for the precisely laid out recording strip.
pub fn flat_button_sized(ui: &mut Ui, label: &str, icon: Option<Icon>, selected: bool, size: egui::Vec2) -> Response {
    text_button(ui, label, icon, selected, true, size, TextButtonKind::Flat)
}

/// A checked toggle keeps the same label and footprint as its unchecked state.
pub fn icon_text_button(ui: &mut Ui, icon: Icon, label: &str, checked: Option<bool>) -> Response {
    let width = button_width(ui, label, true);
    let kind = if checked.is_some() { TextButtonKind::Toggle } else { TextButtonKind::IconText };
    let selected = checked.unwrap_or(false);
    text_button(ui, label, Some(icon), selected, true, vec2(width, theme::CONTROL_H), kind)
}

/// Primary (accent) button.
pub fn primary(ui: &mut Ui, text: &str) -> Response {
    primary_sized(ui, text, vec2(0., theme::CONTROL_H))
}

pub fn primary_sized(ui: &mut Ui, text: &str, size: egui::Vec2) -> Response {
    centered_action(ui, text, size, true)
}

pub(in crate::app) fn centered_action(ui: &mut Ui, text: &str, size: egui::Vec2, primary: bool) -> Response {
    let p = pal(ui);
    let (role, ink, fill) = if primary {
        (theme::TypeRole::PrimaryButton, theme::ON_YELLOW, theme::accent())
    } else {
        (theme::TypeRole::Button, p.text, p.control)
    };
    let mut job = theme::singleline_job(role, text, ink);
    if size.x > 0. {
        job.wrap = egui::text::TextWrapping::truncate_at_width((size.x - 12.).max(1.));
    }
    let galley = ui.painter().layout_job(job);
    let width = if size.x > 0. { size.x } else { galley.size().x + 2. * theme::GROUP_GAP };
    let (rect, response) = allocate_button(ui, vec2(width, size.y), ui.is_enabled());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), text));
    let border = if response.has_focus() { Stroke::new(2., p.text) }
        else if primary { Stroke::new(1., p.accent_line) } else { Stroke::NONE };
    ui.painter().rect(rect, 7, fill, border, egui::StrokeKind::Inside);
    if response.hovered() {
        let overlay = if response.is_pointer_button_down_on() { p.pressed } else { p.hover };
        ui.painter().rect_filled(rect, 7, overlay);
    }
    let at = pos2(rect.center().x - galley.size().x / 2., label_top(rect.center().y, &galley));
    ui.painter().galley(at, galley, ink);
    response
}

pub(in crate::app) fn primary_tool_button_width(ui: &Ui, label: &str) -> f32 {
    label_width_for_role(ui, label, theme::TypeRole::PrimaryButton) + 2.0 * theme::GROUP_GAP
}

/// The title bar's primary action has 16 pt horizontal padding.
pub(in crate::app) fn primary_tool_button(ui: &mut Ui, label: &str) -> Response {
    let width = primary_tool_button_width(ui, label);
    let (rect, response) = ui.allocate_exact_size(vec2(width, theme::TOOLBAR_BUTTON), Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), label));
    let fill = if response.is_pointer_button_down_on() {
        lerp_color(theme::accent(), Color32::BLACK, 0.12)
    } else if response.hovered() {
        lerp_color(theme::accent(), Color32::WHITE, 0.12)
    } else {
        theme::accent()
    };
    let border = if response.has_focus() { Stroke::new(2., pal(ui).text) } else { Stroke::new(1., pal(ui).accent_line) };
    ui.painter().rect(rect, 8, fill, border, egui::StrokeKind::Inside);
    let galley = ui.painter().layout_no_wrap(label.into(), theme::TypeRole::PrimaryButton.font(), theme::ON_YELLOW);
    let at = pos2(rect.left() + theme::GROUP_GAP, label_top(rect.center().y, &galley));
    ui.painter().galley(at, galley, theme::ON_YELLOW);
    hand(response, ui.is_enabled())
}

/// Small borderless button painted with a Chunk interface icon.
pub fn icon_button(ui: &mut Ui, icon: Icon, enabled: bool) -> Response {
    let toolbar = matches!(
        icon,
        Icon::AngleLeft | Icon::Layers | Icon::Cog | Icon::ArrowRotateLeft | Icon::ArrowRotateRight | Icon::ArrowULeftUp | Icon::ArrowURightUp
    );
    let size = if toolbar { egui::Vec2::splat(theme::TOOLBAR_BUTTON) } else { vec2(26.0, 22.0) };
    icon_button_tone(ui, icon, enabled, size, toolbar)
}

/// Icon button with explicit stable bounds, used by the compact transport.
pub fn icon_button_sized(ui: &mut Ui, icon: Icon, enabled: bool, size: egui::Vec2) -> Response {
    icon_button_tone(ui, icon, enabled, size, false)
}

/// Tertiary icon action with a softer idle color and a clear hover color.
pub fn icon_button_quiet_sized(ui: &mut Ui, icon: Icon, enabled: bool, size: egui::Vec2) -> Response {
    icon_button_tone(ui, icon, enabled, size, true)
}

fn icon_button_tone(ui: &mut Ui, icon: Icon, enabled: bool, size: egui::Vec2, quiet: bool) -> Response {
    let name = match icon {
        Icon::AngleLeft => "Back to recording setup",
        Icon::Cog => "Settings",
        Icon::Layers => "Presets",
        Icon::ArrowRotateLeft | Icon::ArrowULeftUp => "Undo",
        Icon::ArrowRotateRight | Icon::ArrowURightUp => "Redo",
        _ => icon.slug(),
    };
    symbol_button(ui, name, enabled, size, quiet, |ui, center, color| icon.paint(ui, center, 16.0, color))
}

pub(in crate::app) fn symbol_button(ui: &mut Ui, name: &str, enabled: bool, size: egui::Vec2, quiet: bool,
    paint: impl FnOnce(&Ui, egui::Pos2, Color32)) -> Response {
    let enabled = enabled && ui.is_enabled();
    let (rect, response) = allocate_button(ui, size, enabled);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, enabled, name));
    let p = pal(ui);
    let fill = toolbar_fill(ui, &response, enabled, false);
    if enabled && fill.a() > 0 {
        ui.painter().rect_filled(rect, CornerRadius::same(5), fill);
    }
    if response.has_focus() {
        ui.painter().rect_stroke(rect, 6, Stroke::new(1.5, p.text), egui::StrokeKind::Inside);
    }
    let color = if !enabled {
        p.tertiary
    } else if quiet && !response.hovered() {
        p.secondary
    } else {
        p.text
    };
    paint(ui, rect.center(), color);
    response
}

pub(in crate::app) fn hand(response: Response, enabled: bool) -> Response {
    if enabled { response.on_hover_cursor(egui::CursorIcon::PointingHand) } else { response }
}
