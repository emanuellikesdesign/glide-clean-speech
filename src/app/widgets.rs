//! Small UI building blocks in the macOS/paper-rs style.

use egui::{Color32, CornerRadius, Response, RichText, Sense, Stroke, Ui, vec2};

use super::theme::{self, pal};
pub use super::icons::Icon;

pub const SCROLL_GUTTER: i8 = 12;

/// Keep a fixed gap inside the scroll area so the handle stays draggable.
pub fn inspector_content(ui: &mut Ui) {
    ui.set_max_width((ui.available_width() - f32::from(SCROLL_GUTTER)).max(0.0));
}

pub fn inspector_scroll_style(ui: &mut Ui) {
    ui.spacing_mut().scroll = egui::style::ScrollStyle {
        bar_width: 7.0,
        handle_min_length: 24.0,
        bar_inner_margin: 4.0,
        bar_outer_margin: 0.0,
        floating_allocated_width: 0.0,
        ..egui::style::ScrollStyle::floating()
    };
}

pub fn left_tooltip(ui: &Ui, response: &Response, gap: f32, label: &str) {
    let frame = egui::Frame::popup(ui.style())
        .stroke(ui.visuals().widgets.noninteractive.bg_stroke)
        .inner_margin(egui::Margin::symmetric(12, 8))
        .shadow(egui::epaint::Shadow::NONE);
    egui::Popup::from_response(response)
        .kind(egui::PopupKind::Tooltip)
        .frame(frame)
        .align(egui::RectAlign::LEFT)
        .gap(gap)
        .interactable(false)
        .show(|ui| {
            ui.set_max_width(240.);
            ui.label(label);
        });
}

/// egui already advances by item_spacing after each widget.
pub fn gap(ui: &mut Ui, points: f32) {
    ui.add_space((points - ui.spacing().item_spacing.y).max(0.0));
}

/// Horizontal counterpart to `gap`: the resulting distance includes egui's
/// automatic item spacing rather than adding to it a second time.
pub fn gap_x(ui: &mut Ui, points: f32) {
    ui.add_space((points - ui.spacing().item_spacing.x).max(0.0));
}

pub fn heading(ui: &mut Ui, title: &str) {
    gap(ui, theme::SECTION_GAP);
    heading_text(ui, title);
}

pub fn heading_text(ui: &mut Ui, title: &str) {
    ui.heading(RichText::new(title).font(theme::semibold(theme::BODY)).color(pal(ui).text));
    gap(ui, theme::HEADING_GAP);
}

/// A titled inspector section.
pub fn section(ui: &mut Ui, title: &str, add: impl FnOnce(&mut Ui)) {
    if ui.min_rect().height() > 0.0 {
        gap(ui, theme::SECTION_GAP);
    }
    heading_text(ui, title);
    add(ui);
}

/// Center the line between widget bounds, accounting for egui's automatic row spacing.
pub fn panel_divider(ui: &mut Ui) {
    let inset = theme::TASK_GAP / 2.0;
    gap(ui, inset);
    let y = ui.cursor().top();
    ui.painter().hline(ui.available_rect_before_wrap().x_range(), y, Stroke::new(1.0, pal(ui).separator));
    ui.add_space(inset);
}

pub fn divided_section(ui: &mut Ui, title: &str, add: impl FnOnce(&mut Ui)) {
    panel_divider(ui);
    heading_text(ui, title);
    add(ui);
}

pub fn disclosure(title: impl Into<egui::WidgetText>) -> egui::CollapsingHeader {
    egui::CollapsingHeader::new(title).icon(|ui, openness, response| {
        let color = if response.hovered() || response.has_focus() { pal(ui).text } else { pal(ui).secondary };
        Icon::AngleRight.paint_rotated(
            ui,
            response.rect.center(),
            12.0,
            color,
            openness * std::f32::consts::FRAC_PI_2,
        );
    })
}

/// Headless snapshot requests, set only by `snapshot::render`.
fn snapshot_request(ui: &Ui) -> Option<String> {
    ui.ctx().data(|d| d.get_temp::<String>(egui::Id::new("snapshot-menu-request")))
}

fn snapshot_claim(ui: &Ui, name: &str) -> bool {
    if ui.ctx().data(|d| d.get_temp::<bool>(egui::Id::new("snapshot-menu-used")).unwrap_or(false)) {
        return false;
    }
    let claimed = snapshot_request(ui).as_deref() == Some(name);
    if claimed {
        ui.ctx().data_mut(|d| d.insert_temp(egui::Id::new("snapshot-menu-used"), true));
    }
    claimed
}

/// Shared geometry for every dropdown menu, popup and combo-box list.
pub const MENU_W: f32 = 280.0;
pub const MENU_SUB_W: f32 = 220.0;
pub const CONTEXT_MENU_W: f32 = 220.0;
pub const MENU_INSET: i8 = theme::GROUP_GAP as i8;

pub fn menu_frame(ui: &Ui) -> egui::Frame {
    egui::Frame::popup(ui.style()).inner_margin(egui::Margin::same(MENU_INSET))
}

/// Give a menu's contents the same padded width and 4/8 pt rhythm everywhere.
/// The area bounds include the popup frame's 1 pt stroke per side.
pub fn menu_contents(ui: &mut Ui, outer_width: f32) {
    ui.set_width((outer_width - 2.0 * f32::from(MENU_INSET) - 2.0).max(0.0));
    ui.spacing_mut().menu_margin = egui::Margin::same(MENU_INSET);
    ui.spacing_mut().item_spacing = vec2(theme::ROW_GAP, theme::DETAIL_GAP);
}

pub fn menu_popup<'a>(ui: &Ui, response: &'a Response) -> egui::Popup<'a> {
    egui::Popup::menu(response)
        .style(egui::style::StyleModifier::default())
        .frame(menu_frame(ui))
        .gap(theme::ROW_GAP)
}

/// A click-opened menu with an explicit outer width, matching `menu_contents`.
pub fn menu_popup_sized<'a>(ui: &Ui, response: &'a Response, outer_width: f32) -> egui::Popup<'a> {
    menu_popup(ui, response).width(outer_width - 2.0)
}

pub fn context_menu<'a>(ui: &Ui, response: &'a Response) -> egui::Popup<'a> {
    egui::Popup::context_menu(response)
        .style(egui::style::StyleModifier::default())
        .frame(menu_frame(ui))
        .gap(0.0)
        .width(CONTEXT_MENU_W - 2.0)
}

pub fn context_menu_with_id<'a>(ui: &Ui, response: &'a Response, id: egui::Id) -> egui::Popup<'a> {
    context_menu(ui, response).id(id)
}

/// Right-click menu for a row inside another popup. It keeps its own open
/// state instead of using egui's single popup slot, so opening it does not
/// replace the surrounding dropdown.
pub fn nested_context_menu(ui: &Ui, response: &Response, id: egui::Id, add: impl FnOnce(&mut Ui)) {
    let ctx = ui.ctx().clone();
    let pass = ctx.cumulative_pass_nr();
    let pos = if response.secondary_clicked() {
        ctx.pointer_hover_pos().unwrap_or(response.rect.left_top())
    } else {
        // A closed parent must not restore a stale context menu when reopened.
        let Some((last, pos)) = ctx.data(|d| d.get_temp::<(u64, egui::Pos2)>(id)) else { return };
        if last + 1 < pass { return; }
        pos
    };
    let mut is_open = true;
    let out = egui::Popup::new(id, ctx.clone(), egui::PopupAnchor::Position(pos), ui.layer_id())
        .kind(egui::PopupKind::Menu)
        .layout(egui::Layout::top_down_justified(egui::Align::Min))
        .align(egui::RectAlign::TOP_START)
        .style(egui::style::StyleModifier::default())
        .frame(menu_frame(ui))
        .gap(0.0)
        .width(CONTEXT_MENU_W - 2.0)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .open_bool(&mut is_open)
        .show(|ui| {
            menu_contents(ui, CONTEXT_MENU_W);
            add(ui);
        });
    if out.is_none() || !is_open {
        ctx.data_mut(|d| d.remove::<(u64, egui::Pos2)>(id));
    } else {
        ctx.data_mut(|d| d.insert_temp(id, (pass, pos)));
    }
}

pub fn menu_heading(ui: &mut Ui, title: &str) {
    let p = pal(ui);
    ui.label(RichText::new(title).font(theme::semibold(theme::BODY)).color(p.text));
    gap(ui, theme::GROUP_GAP);
}

pub fn menu_section(ui: &mut Ui, title: &str) -> Response {
    let p = pal(ui);
    let label = ui.label(
        RichText::new(title)
            .font(theme::semibold(theme::CAPTION))
            .line_height(Some(theme::CAPTION_LINE_H))
            .color(p.secondary),
    );
    gap(ui, theme::ROW_GAP);
    label
}

fn menu_popup_style() -> egui::style::StyleModifier {
    egui::style::StyleModifier::new(|style| {
        style.spacing.menu_margin = egui::Margin::same(MENU_INSET);
        style.spacing.item_spacing = vec2(theme::ROW_GAP, theme::DETAIL_GAP);
    })
}

/// Combo boxes use the same Chunk chevron as every other disclosure.
pub fn combo_box(
    ui: &Ui,
    id: &'static str,
    width: f32,
    selected: impl Into<egui::WidgetText>,
) -> egui::ComboBox {
    if snapshot_claim(ui, &format!("combo:{id}")) {
        let button_id = ui.make_persistent_id(egui::IdSalt::new(id));
        egui::Popup::open_id(ui.ctx(), button_id.with("popup"));
    }
    egui::ComboBox::from_id_salt(id)
        .width(width)
        .selected_text(selected)
        .popup_style(menu_popup_style())
        .icon(|ui, rect, visuals, _| Icon::AngleDown.paint(ui, rect.center(), 12.0, visuals.fg_stroke.color))
}

/// Label on the left, control on the right.
pub fn row(ui: &mut Ui, label: &str, add: impl FnOnce(&mut Ui)) {
    control_row(ui, label, theme::CONTROL_H, |ui| {
        ui.spacing_mut().interact_size.y = theme::CONTROL_H;
        add(ui);
    });
}

pub fn control_row(ui: &mut Ui, label: &str, height: f32, add: impl FnOnce(&mut Ui)) {
    ui.allocate_ui_with_layout(vec2(ui.available_width(), height), egui::Layout::left_to_right(egui::Align::Center), |ui| {
        ui.label(label);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), add);
    });
}

#[derive(Clone, Copy, PartialEq)]
enum TextButtonKind {
    Flat,
    Quiet,
    Menu,
    MenuControl,
    MenuIcon,
    IconText,
    Toggle,
}

/// Flat toolbar and toggle buttons keep exactly the same bounds in every state.
/// Unlike `Button::selectable` or `frame_when_inactive(false)`, hover only
/// changes paint, never the frame geometry.
fn text_button(
    ui: &mut Ui,
    label: &str,
    icon: Option<Icon>,
    selected: bool,
    enabled: bool,
    width: f32,
    height: f32,
    kind: TextButtonKind,
) -> Response {
    let enabled = enabled && ui.is_enabled();
    let (rect, response) = ui.allocate_exact_size(
        vec2(width, height),
        if enabled { Sense::click() } else { Sense::hover() },
    );
    if kind != TextButtonKind::MenuControl {
        response.widget_info(|| match kind {
            TextButtonKind::Toggle => egui::WidgetInfo::selected(egui::WidgetType::Checkbox, enabled, selected, label),
            TextButtonKind::IconText | TextButtonKind::Quiet | TextButtonKind::MenuIcon => {
                egui::WidgetInfo::labeled(egui::WidgetType::Button, enabled, label)
            }
            TextButtonKind::MenuControl => unreachable!(),
            _ => egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, enabled, selected, label),
        });
    }
    let p = pal(ui);
    let menu = matches!(kind, TextButtonKind::Menu | TextButtonKind::MenuControl | TextButtonKind::MenuIcon);
    let leading_icon = matches!(kind, TextButtonKind::IconText | TextButtonKind::Toggle | TextButtonKind::MenuIcon);
    let fill = if !enabled {
        Color32::TRANSPARENT
    } else if selected && (menu || kind == TextButtonKind::Toggle) {
        p.pressed
    } else if selected {
        theme::accent()
    } else if response.is_pointer_button_down_on() {
        p.pressed
    } else if response.hovered() {
        p.hover
    } else {
        Color32::TRANSPARENT
    };
    if fill != Color32::TRANSPARENT {
        ui.painter().rect_filled(rect, CornerRadius::same(6), fill);
    }
    if response.has_focus() {
        ui.painter().rect_stroke(rect, 6, Stroke::new(1.5, p.text), egui::StrokeKind::Inside);
    }
    let color = if !enabled && menu {
        p.secondary
    } else if !enabled {
        p.tertiary
    } else if selected && kind == TextButtonKind::Toggle {
        p.text
    } else if selected && !menu {
        theme::ON_YELLOW
    } else if kind == TextButtonKind::Quiet || (leading_icon && kind != TextButtonKind::MenuIcon) {
        if response.hovered() { p.text } else { p.secondary }
    } else {
        p.text
    };
    let font = egui::FontId::proportional(theme::BODY);
    let icon_room = if leading_icon {
        0.0
    } else if icon.is_some() || (menu && selected) || kind == TextButtonKind::MenuControl {
        20.0
    } else {
        0.0
    };
    let left = rect.left() + 8.0 + if leading_icon { 20.0 } else { 0.0 };
    let max_width = (rect.right() - 8.0 - icon_room - left).max(0.0);
    let mut job = egui::text::LayoutJob::simple_singleline(label.to_owned(), font, color);
    job.wrap.max_width = max_width;
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    let galley = ui.painter().layout_job(job);
    let at = egui::pos2(left, rect.center().y - galley.size().y / 2.0);
    ui.painter().galley(at, galley, color);
    if let Some(icon) = icon {
        let center = if leading_icon {
            egui::pos2(rect.left() + 16.0, rect.center().y)
        } else {
            egui::pos2(rect.right() - 16.0, rect.center().y)
        };
        let size = if matches!(icon, Icon::AngleDown | Icon::AngleRight) { 12.0 } else { 16.0 };
        icon.paint(ui, center, size, color);
    } else if menu && selected {
        Icon::Checkmark.paint(ui, egui::pos2(rect.right() - 16.0, rect.center().y), 16.0, p.accent_text);
    }
    response
}

fn label_width(ui: &Ui, label: &str) -> f32 {
    ui.painter()
        .layout_no_wrap(label.to_owned(), egui::FontId::proportional(theme::BODY), pal(ui).text)
        .size()
        .x
}

pub(super) fn button_width(ui: &Ui, label: &str, has_icon: bool) -> f32 {
    label_width(ui, label) + 16.0 + if has_icon { 20.0 } else { 0.0 }
}

/// A borderless button with an optional trailing Chunk icon.
pub fn flat_button(ui: &mut Ui, label: &str, icon: Option<Icon>, selected: bool) -> Response {
    let width = button_width(ui, label, icon.is_some());
    text_button(ui, label, icon, selected, true, width, theme::CONTROL_H, TextButtonKind::Flat)
}

/// Tertiary action: discoverable, but quieter than the document and primary action.
pub fn flat_button_quiet(ui: &mut Ui, label: &str, icon: Option<Icon>, selected: bool) -> Response {
    let width = button_width(ui, label, icon.is_some());
    text_button(ui, label, icon, selected, true, width, theme::CONTROL_H, TextButtonKind::Quiet)
}

/// Flat button with fixed bounds, for the precisely laid out recording strip.
pub fn flat_button_sized(ui: &mut Ui, label: &str, icon: Option<Icon>, selected: bool, size: egui::Vec2) -> Response {
    text_button(ui, label, icon, selected, true, size.x, size.y, TextButtonKind::Flat)
}

/// A full-width menu row with a stable hover frame and a Chunk checkmark.
pub fn menu_item(ui: &mut Ui, label: &str, selected: bool) -> Response {
    menu_item_enabled(ui, label, selected, true)
}

pub fn menu_item_enabled(ui: &mut Ui, label: &str, selected: bool, enabled: bool) -> Response {
    let available = ui.available_width();
    let width = if available.is_finite() { available.max(140.0) } else { 140.0 };
    text_button(ui, label, None, selected, enabled, width, theme::PROPERTY_H, TextButtonKind::Menu)
}

/// A full-width menu action with a leading Chunk icon.
pub fn menu_icon_item(ui: &mut Ui, label: &str, icon: Icon) -> Response {
    menu_icon_item_enabled(ui, label, icon, true)
}

pub fn menu_icon_item_enabled(ui: &mut Ui, label: &str, icon: Icon, enabled: bool) -> Response {
    let available = ui.available_width();
    let width = if available.is_finite() { available.max(140.0) } else { 140.0 };
    text_button(ui, label, Some(icon), false, enabled, width, theme::PROPERTY_H, TextButtonKind::MenuIcon)
}

/// A menu row which opens another menu, with a Chunk trailing chevron.
pub fn menu_button(ui: &mut Ui, label: &str, add: impl FnOnce(&mut Ui)) -> Response {
    menu_button_sized(ui, label, MENU_SUB_W, add)
}

pub fn menu_button_sized(ui: &mut Ui, label: &str, outer_width: f32, add: impl FnOnce(&mut Ui)) -> Response {
    let available = ui.available_width();
    let width = if available.is_finite() { available.max(140.0) } else { 140.0 };
    let response = text_button(
        ui,
        label,
        Some(Icon::AngleRight),
        false,
        true,
        width,
        theme::PROPERTY_H,
        TextButtonKind::Menu,
    );
    use egui::containers::menu::{MenuConfig, MenuState, SubMenu};
    let submenu_id = SubMenu::id_from_widget_id(response.id);
    if snapshot_claim(ui, &format!("submenu:{label}")) {
        // MenuState drops an open item that wasn't shown last pass; mark it
        // shown this pass so the snapshot can open it before it has ever been drawn.
        MenuState::mark_shown(ui.ctx(), submenu_id);
        MenuState::from_ui(ui, |state, _| state.open_item = Some(submenu_id));
    }
    SubMenu::new()
        .config(MenuConfig::new().style(menu_popup_style()))
        .show(ui, &response, |ui| {
            menu_contents(ui, outer_width);
            add(ui);
        });
    response
}

/// Select a menu value without egui's state-dependent selectable-label frame.
pub fn selectable_value<T: PartialEq>(ui: &mut Ui, current: &mut T, value: T, label: &str) -> Response {
    let selected = *current == value;
    let mut response = menu_item(ui, label, selected);
    if response.clicked() {
        *current = value;
        response.mark_changed();
    }
    response
}

fn menu_control_row(ui: &mut Ui, label: &str) -> Response {
    let available = ui.available_width();
    let width = if available.is_finite() { available.max(140.0) } else { 140.0 };
    text_button(ui, label, None, false, true, width, theme::PROPERTY_H, TextButtonKind::MenuControl)
}

/// Mutually exclusive menu choice with a radio affordance, not a checkmark.
pub fn menu_radio<T: PartialEq + Copy>(ui: &mut Ui, label: &str, current: &mut T, value: T) -> Response {
    let selected = *current == value;
    let mut response = menu_control_row(ui, label);
    let p = pal(ui);
    let center = response.rect.right_center() - vec2(16.0, 0.0);
    let color = if selected { p.accent_line } else { p.tertiary };
    ui.painter().circle_stroke(center, 6.0, Stroke::new(1.5, color));
    if selected {
        ui.painter().circle_filled(center, 3.0, color);
    }
    if response.clicked() && !selected {
        *current = value;
        response.mark_changed();
    }
    response.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::RadioButton, ui.is_enabled(), *current == value, label));
    response
}

/// Independent menu setting with a stable checkbox in the same trailing column.
pub fn menu_checkbox(ui: &mut Ui, label: &str, on: &mut bool) -> Response {
    let mut response = menu_control_row(ui, label);
    let p = pal(ui);
    let center = response.rect.right_center() - vec2(16.0, 0.0);
    let rect = egui::Rect::from_center_size(center, vec2(16.0, 16.0));
    if *on {
        ui.painter().rect_filled(rect, 4, theme::accent());
    }
    let color = if *on { p.accent_line } else { p.tertiary };
    ui.painter().rect_stroke(rect, 4, Stroke::new(1.5, color), egui::StrokeKind::Inside);
    if *on {
        Icon::Checkmark.paint(ui, center, 12.0, theme::ON_YELLOW);
    }
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }
    response.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Checkbox, ui.is_enabled(), *on, label));
    response
}

/// A checked toggle keeps the same label and footprint as its unchecked state.
pub(super) fn icon_text_button(ui: &mut Ui, icon: Icon, label: &str, checked: Option<bool>) -> Response {
    let width = button_width(ui, label, true);
    let kind = if checked.is_some() { TextButtonKind::Toggle } else { TextButtonKind::IconText };
    let selected = checked.unwrap_or(false);
    let icon = if selected { Icon::Checkmark } else { icon };
    text_button(ui, label, Some(icon), selected, true, width, theme::CONTROL_H, kind)
}

fn slider_background_id() -> egui::Id {
    egui::Id::new("compact-slider-background")
}

/// Set the exact panel color used when repainting a compact slider track.
pub fn set_slider_background(ui: &Ui, color: Color32) {
    ui.data_mut(|data| data.insert_temp(slider_background_id(), color));
}

fn slider_background(ui: &Ui) -> Color32 {
    ui.data(|data| data.get_temp::<Color32>(slider_background_id()))
        .unwrap_or_else(|| pal(ui).inspector)
}

/// Repaint only the track with AppKit mini-slider proportions. egui retains
/// value editing, keyboard handling and the full 30 pt interaction rectangle.
pub fn repaint_compact_slider(
    ui: &Ui,
    response: &egui::Response,
    value: f64,
    range: std::ops::RangeInclusive<f64>,
    logarithmic: bool,
    track_width: f32,
    dotted: bool,
) {
    let track_width = track_width.min(response.rect.width());
    let track = egui::Rect::from_min_size(
        response.rect.min,
        vec2(track_width, response.rect.height()),
    );
    let painter = ui.painter();
    painter.rect_filled(track, 0.0, slider_background(ui));
    let center_y = track.center().y;
    let rail = egui::Rect::from_min_size(
        egui::pos2(track.left(), center_y - theme::SLIDER_RAIL_H / 2.0),
        vec2(track.width(), theme::SLIDER_RAIL_H),
    );
    painter.rect_filled(rail, theme::SLIDER_RAIL_H / 2.0, ui.visuals().widgets.inactive.bg_fill);

    let (min, max) = (*range.start(), *range.end());
    let fraction = if min == max {
        0.5
    } else if value <= min {
        0.0
    } else if value >= max {
        1.0
    } else if logarithmic && min > 0.0 {
        (value.log10() - min.log10()) / (max.log10() - min.log10())
    } else {
        (value - min) / (max - min)
    };
    let fraction = fraction.clamp(0.0, 1.0) as f32;
    let position_rx = response.rect.height() / 2.5 * theme::SLIDER_KNOB_ASPECT;
    let usable = (track.width() - 2.0 * position_rx).max(0.0);
    let x = track.left() + position_rx + usable * fraction;
    if fraction > 0.0 && min != max {
        let active = egui::Rect::from_min_max(
            egui::pos2(track.left(), rail.top()),
            egui::pos2((x + 6.0).min(track.right()), rail.bottom()),
        );
        painter.rect_filled(active, theme::SLIDER_RAIL_H / 2.0, ui.visuals().selection.bg_fill);
    }

    if dotted && min != max {
        let count = ((max - min).round() as usize + 1).clamp(2, 13);
        for index in 0..count {
            let dot_fraction = index as f32 / (count - 1) as f32;
            let dot_x = track.left() + position_rx + usable * dot_fraction;
            let color = if dot_fraction <= fraction { slider_background(ui) } else { pal(ui).tertiary };
            painter.circle_filled(egui::pos2(dot_x, center_y), 1.5, color);
        }
    }

    let knob = egui::Rect::from_center_size(egui::pos2(x, center_y), vec2(theme::SLIDER_KNOB_W, theme::SLIDER_KNOB_H));
    if ui.is_enabled() {
        painter.add(
            egui::epaint::Shadow {
                offset: [0, 1],
                blur: 3,
                spread: 0,
                color: Color32::from_black_alpha(45),
            }
            .as_shape(knob, CornerRadius::same(6)),
        );
    }
    let color = if !ui.is_enabled() {
        pal(ui).tertiary
    } else if ui.visuals().dark_mode {
        Color32::from_rgb(0xf2, 0xf2, 0xf4)
    } else {
        Color32::WHITE
    };
    painter.rect_filled(knob, CornerRadius::same(6), color);
    if response.has_focus() {
        painter.rect_stroke(track.expand(2.0), CornerRadius::same(4), Stroke::new(1.0, pal(ui).accent_line), egui::StrokeKind::Outside);
    }
}

/// A labelled slider; returns true when changed.
pub fn slider(ui: &mut Ui, label: &str, v: &mut f64, range: std::ops::RangeInclusive<f64>, suffix: &str) -> bool {
    slider_impl(ui, label, v, range, suffix, 0., true)
}

pub fn stepped_slider(ui: &mut Ui, label: &str, v: &mut f64, range: std::ops::RangeInclusive<f64>, suffix: &str, step: f64) -> bool {
    slider_impl(ui, label, v, range, suffix, step, true)
}

/// A labelled slider without a numeric value field.
pub fn compact_slider(ui: &mut Ui, label: &str, v: &mut f64, range: std::ops::RangeInclusive<f64>, step: f64) -> bool {
    slider_impl(ui, label, v, range, "", step, false)
}

fn slider_impl(ui: &mut Ui, label: &str, v: &mut f64, range: std::ops::RangeInclusive<f64>, suffix: &str, step: f64, show_value: bool) -> bool {
    let mut changed = false;
    let label_width = ui.painter().layout_no_wrap(label.to_owned(), egui::FontId::proportional(theme::BODY), pal(ui).text).size().x;
    let available = ui.available_width() - label_width - theme::ROW_GAP;
    let width = available.clamp(126.0, theme::PROPERTY_W);
    control_row(ui, label, theme::PROPERTY_H, |ui| {
        let spacing = ui.spacing_mut();
        spacing.interact_size = vec2(if show_value { theme::VALUE_W } else { 0.0 }, theme::PROPERTY_H);
        spacing.item_spacing.x = theme::ROW_GAP;
        spacing.slider_width = if show_value { width - theme::VALUE_W - theme::ROW_GAP } else { width };
        spacing.slider_rail_height = theme::SLIDER_RAIL_H;
        spacing.button_padding.x = theme::DETAIL_GAP;
        let track_width = spacing.slider_width;
        // Opening a panel must preserve values between slider increments.
        let line = pal(ui).accent_line;
        let selection = &mut ui.visuals_mut().selection;
        selection.bg_fill = line;
        if line != theme::YELLOW {
            selection.stroke.color = Color32::WHITE;
        }
        let value_range = range.clone();
        let slider = egui::Slider::new(v, range)
            .clamping(egui::SliderClamping::Edits)
            .handle_shape(egui::style::HandleShape::Rect { aspect_ratio: theme::SLIDER_KNOB_ASPECT });
        let slider = if show_value { slider } else { slider.show_value(false) };
        // Anchor the pair on the right, with the track before the editable value.
        let r = ui.allocate_ui_with_layout(vec2(width, theme::PROPERTY_H), egui::Layout::left_to_right(egui::Align::Center), |ui| {
            ui.add(
                (if step > 0. { slider.step_by(step) } else { slider })
                    .suffix(suffix)
                    .max_decimals(2)
                    .custom_formatter(|n, _| format!("{n:.2}").trim_end_matches('0').trim_end_matches('.').to_owned())
                    .trailing_fill(true),
            )
        }).inner;
        repaint_compact_slider(ui, &r, *v, value_range, false, track_width, !show_value);
        changed = r.changed();
    });
    changed
}

/// Keep the track compact while giving the switch a full-height target.
pub fn switch(ui: &mut Ui, label: &str, on: &mut bool) -> Response {
    let (target, mut resp) = ui.allocate_exact_size(vec2(36.0, theme::CONTROL_H), Sense::click());
    let rect = egui::Rect::from_center_size(target.center(), vec2(34.0, 20.0));
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    resp.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Checkbox, ui.is_enabled(), *on, label));
    let t = ui.ctx().animate_bool(resp.id, *on);
    let p = pal(ui);
    let off = if ui.visuals().dark_mode { Color32::from_rgb(0x4a, 0x4a, 0x4d) } else { Color32::from_rgb(0xd9, 0xd9, 0xdc) };
    let bg = lerp_color(off, theme::accent(), t);
    ui.painter().rect_filled(rect, 10, bg);
    let edge = if *on && !ui.visuals().dark_mode { p.accent_line } else { p.control_border };
    ui.painter().rect_stroke(rect, 10, Stroke::new(1.0, edge), egui::StrokeKind::Inside);
    if resp.has_focus() {
        ui.painter().rect_stroke(rect.expand(2.0), 12, Stroke::new(1.5, p.text), egui::StrokeKind::Outside);
    }
    let x = egui::lerp(rect.left() + 10.0..=rect.right() - 10.0, t);
    ui.painter().circle(egui::pos2(x, rect.center().y), 8.0, lerp_color(Color32::WHITE, theme::ON_YELLOW, t), Stroke::new(0.5, p.control_border));
    resp
}

/// Label + switch on one row.
pub fn toggle_row(ui: &mut Ui, label: &str, on: &mut bool) -> bool {
    let mut changed = false;
    control_row(ui, label, theme::CONTROL_H, |ui| changed = switch(ui, label, on).changed());
    changed
}

pub fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgba_unmultiplied(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()), l(a.a(), b.a()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn render_compact_slider(ctx: &egui::Context, value: &mut f64, track_rect: &mut egui::Rect, events: Vec<egui::Event>) -> egui::FullOutput {
        crate::app::test_frame(ctx,
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(120.0, 40.0))),
                events,
                ..Default::default()
            },
            |ui| {
                ui.spacing_mut().slider_width = 96.0;
                ui.spacing_mut().slider_rail_height = theme::SLIDER_RAIL_H;
                let response = ui.add(
                    egui::Slider::new(value, 0.0..=1.0)
                        .show_value(false)
                        .trailing_fill(false)
                        .handle_shape(egui::style::HandleShape::Rect { aspect_ratio: theme::SLIDER_KNOB_ASPECT }),
                );
                *track_rect = response.rect;
                repaint_compact_slider(ui, &response, *value, 0.0..=1.0, false, 96.0, false);
                assert!(response.interact_rect.height() >= theme::CONTROL_H);
            },
        )
    }

    #[test]
    fn inspector_scrollbars_float_without_allocating_width() {
        let ctx = egui::Context::default();
        let _ = crate::app::test_frame(&ctx, Default::default(), |ui| {
            inspector_scroll_style(ui);
            let scroll = ui.spacing().scroll;
            assert!(scroll.floating);
            assert_eq!(scroll.allocated_width(), 0.0);
            assert_eq!(scroll.bar_width, 7.0);
            assert_eq!(scroll.handle_min_length, 24.0);
            assert_eq!(scroll.bar_inner_margin, 4.0);
        });
    }

    #[test]
    fn position_grid_moves_within_available_space_only_on_click() {
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        let mut point = (0.37, 0.41);
        let mut render = |events| {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(280., 120.))),
                events,
                ..Default::default()
            };
            let _ = crate::app::test_frame(&ctx, input, |ui| {
                position_picker(ui, "Position", &mut point.0, &mut point.1, (0.8, 0.6));
                assert!(ui.min_rect().width() <= 280.);
            });
            point
        };
        assert_eq!(render(vec![]), (0.37, 0.41));
        for row in 0..3 {
            for col in 0..3 {
                let pos = egui::pos2(126. + 68. * col as f32, 18. + 30. * row as f32);
                let click = |pressed| egui::Event::PointerButton {
                    pos, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE,
                };
                render(vec![egui::Event::PointerMoved(pos), click(true)]);
                assert_eq!(render(vec![click(false)]), (0.4 * col as f64, 0.3 * row as f64));
            }
        }
    }

    #[test]
    fn position_editor_drags_to_arbitrary_points_and_clamps_to_the_pad() {
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        fn render(ctx: &egui::Context, point: &mut (f64, f64), events: Vec<egui::Event>) -> egui::FullOutput {
            crate::app::test_frame(ctx, egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(280., 180.))),
                events,
                ..Default::default()
            }, |ui| {
                position_editor(ui, "Position", &mut point.0, &mut point.1, (1.0, 1.0));
                assert!(ui.min_rect().width() <= 281.0);
            })
        }
        let mut point = (0.37, 0.41);
        let output = render(&ctx, &mut point, vec![]);
        for label in ["X", "Y"] {
            assert!(output.shapes.iter().any(|shape| matches!(&shape.shape,
                egui::Shape::Text(text) if text.galley.text() == label)));
        }
        let pad = output.shapes.iter().find_map(|shape| match &shape.shape {
            egui::Shape::Rect(rect) if (rect.rect.size() - vec2(96.0, 96.0)).length() < 0.01 => Some(rect.rect),
            _ => None,
        }).expect("position pad");
        let bounds = pad.shrink(18.0);
        let button = |pos, pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        let target = bounds.lerp_inside(vec2(0.23, 0.71));
        let _ = render(&ctx, &mut point, vec![egui::Event::PointerMoved(target), button(target, true)]);
        let _ = render(&ctx, &mut point, vec![button(target, false)]);
        assert!((point.0 - 0.23).abs() < 0.02, "x was {}", point.0);
        assert!((point.1 - 0.71).abs() < 0.02, "y was {}", point.1);

        let outside = egui::pos2(bounds.right() + 40.0, bounds.top() - 40.0);
        let _ = render(&ctx, &mut point, vec![egui::Event::PointerMoved(target), button(target, true)]);
        let _ = render(&ctx, &mut point, vec![egui::Event::PointerMoved(outside)]);
        let _ = render(&ctx, &mut point, vec![button(outside, false)]);
        assert_eq!(point, (1.0, 0.0));
    }

    #[test]
    fn position_widgets_share_surface_and_knob_geometry() {
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        let p = theme::palette(false);
        let mut point = (0.4, 0.6);
        let picker = crate::app::test_frame(&ctx, egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(280., 120.))),
            ..Default::default()
        }, |ui| {
            position_picker(ui, "Position", &mut point.0, &mut point.1, (0.8, 0.6));
        });
        let pad = crate::app::test_frame(&ctx, egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(280., 180.))),
            ..Default::default()
        }, |ui| position_editor(ui, "Position", &mut point.0, &mut point.1, (1.0, 1.0)));
        let surface = |output: &egui::FullOutput, size: egui::Vec2| output.shapes.iter().find_map(|shape| match &shape.shape {
            egui::Shape::Rect(rect) if (rect.rect.size() - size).length() < 0.01 && rect.stroke.width == 1.0 => {
                Some((rect.corner_radius, rect.stroke))
            }
            _ => None,
        });
        let picker_surface = surface(&picker, vec2(172., 96.)).expect("position grid surface");
        let pad_surface = surface(&pad, vec2(96., 96.)).expect("position pad surface");
        for (radius, stroke) in [picker_surface, pad_surface] {
            assert_eq!(radius, CornerRadius::same(8));
            assert_eq!(stroke.color, p.control_border);
        }
        assert!(picker.shapes.iter().any(|shape| matches!(&shape.shape, egui::Shape::Rect(rect)
            if rect.rect.size() == vec2(172., 96.) && rect.fill == p.field)));
        let pad_rect = pad.shapes.iter().find_map(|shape| match &shape.shape {
            egui::Shape::Rect(rect) if rect.rect.size() == vec2(96., 96.) && rect.fill == p.field => Some(rect.rect),
            _ => None,
        }).expect("position pad fill");
        let guide_under_knob = pad_rect.shrink(18.0).center();
        assert!(!pad.shapes.iter().any(|shape| matches!(&shape.shape, egui::Shape::Circle(circle)
            if (circle.center - guide_under_knob).length() < 0.01 && circle.radius == 9.0)), "guide dot shows through the drag handle");
        for output in [&picker, &pad] {
            assert!(output.shapes.iter().any(|shape| matches!(&shape.shape, egui::Shape::Circle(circle)
                if circle.radius == 9.0 && circle.fill == theme::accent())));
            assert!(output.shapes.iter().any(|shape| matches!(&shape.shape, egui::Shape::Circle(circle)
                if circle.radius == 2.5 && circle.fill == theme::ON_YELLOW)));
            assert!(output.shapes.iter().any(|shape| matches!(&shape.shape, egui::Shape::Circle(circle)
                if circle.radius == 9.0 && circle.fill == p.pressed)));
        }
    }

    #[test]
    fn position_pad_hover_and_focus_use_shared_rings_and_keyboard_nudging() {
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        let p = theme::palette(false);
        let mut point = (0.5, 0.5);
        fn render(ctx: &egui::Context, point: &mut (f64, f64), events: Vec<egui::Event>) -> egui::FullOutput {
            crate::app::test_frame(ctx, egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(280., 180.))),
                events,
                ..Default::default()
            }, |ui| position_editor(ui, "Position", &mut point.0, &mut point.1, (1.0, 1.0)))
        }
        let idle = render(&ctx, &mut point, vec![]);
        let pad = idle.shapes.iter().find_map(|shape| match &shape.shape {
            egui::Shape::Rect(rect) if (rect.rect.size() - vec2(96.0, 96.0)).length() < 0.01 => Some(rect.rect),
            _ => None,
        }).expect("position pad");
        let hovered = render(&ctx, &mut point, vec![egui::Event::PointerMoved(pad.center())]);
        assert!(hovered.shapes.iter().any(|shape| matches!(&shape.shape, egui::Shape::Circle(circle)
            if circle.radius == 11.0 && circle.stroke.width == 1.5 && circle.stroke.color == p.text)));
        let button = |pressed| egui::Event::PointerButton {
            pos: pad.center(),
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        let _ = render(&ctx, &mut point, vec![button(true)]);
        let _ = render(&ctx, &mut point, vec![button(false)]);
        let key = |pressed| egui::Event::Key {
            key: egui::Key::ArrowLeft,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        };
        let before = point.0;
        let held = render(&ctx, &mut point, vec![key(true)]);
        let _ = render(&ctx, &mut point, vec![key(false)]);
        assert!(point.0 < before, "left arrow did not nudge the position");
        assert!(held.shapes.iter().any(|shape| matches!(&shape.shape, egui::Shape::Rect(rect)
            if (rect.rect.size() - vec2(100.0, 100.0)).length() < 0.01
                && rect.stroke.width == 1.5
                && rect.stroke.color == p.accent_line)));
    }

    #[test]
    fn camera_shapes_fit_without_changing_project_values() {
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        for shape in crate::project::model::CameraShape::ALL {
            let mut c = crate::project::model::CameraStyle { shape, size: 0.333, border: 2.5, ..Default::default() };
            let _ = crate::app::test_frame(&ctx, egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(280., 800.))),
                ..Default::default()
            }, |ui| {
                assert!(!camera_look(ui, &mut c));
                assert!(ui.min_rect().width() <= 281.);
            });
        }
    }

    #[test]
    fn divider_keeps_sixteen_points_on_both_sides() {
        let ctx = egui::Context::default();
        for spacing in [4., 8.] {
            let mut bounds = (0., 0.);
            let output = crate::app::test_frame(&ctx, Default::default(), |ui| {
                ui.spacing_mut().item_spacing.y = spacing;
                bounds.0 = ui.label("Above").rect.bottom();
                panel_divider(ui);
                bounds.1 = ui.label("Below").rect.top();
            });
            let y = output.shapes.iter().find_map(|shape| match &shape.shape {
                egui::Shape::LineSegment { points, .. } => Some(points[0].y),
                _ => None,
            }).expect("panel divider");
            assert_eq!((y - bounds.0, bounds.1 - y), (16., 16.));
        }
    }

    #[test]
    fn horizontal_gap_includes_automatic_item_spacing() {
        let ctx = egui::Context::default();
        for spacing in [4.0, 8.0] {
            let _ = crate::app::test_frame(&ctx, egui::RawInput::default(), |ui| {
                ui.spacing_mut().item_spacing.x = spacing;
                ui.horizontal(|ui| {
                    let left = ui.label("Before").rect.right();
                    gap_x(ui, theme::SECTION_GAP);
                    let right = ui.label("After").rect.left();
                    assert_eq!(right - left, theme::SECTION_GAP);
                });
            });
        }
    }

    #[test]
    fn controls_keep_their_bounds_on_hover_press_and_selection() {
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        let render_flat = |events, selected| {
            let mut bounds = None;
            let _ = crate::app::test_frame(&ctx,
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(320.0, 100.0))),
                    events,
                    ..Default::default()
                },
                |ui| {
                    bounds = Some(flat_button(ui, "Recordings", Some(Icon::AngleDown), selected).rect);
                },
            );
            bounds.unwrap()
        };
        let idle = render_flat(vec![], false);
        let pos = idle.center();
        let button = |pressed| egui::Event::PointerButton {
            pos,
            pressed,
            button: egui::PointerButton::Primary,
            modifiers: egui::Modifiers::NONE,
        };
        let hovered = render_flat(vec![egui::Event::PointerMoved(pos)], false);
        let pressed = render_flat(vec![egui::Event::PointerMoved(pos), button(true)], false);
        let selected = render_flat(vec![button(false)], true);
        assert_eq!((hovered.min, hovered.max), (idle.min, idle.max));
        assert_eq!((pressed.min, pressed.max), (idle.min, idle.max));
        assert_eq!((selected.min, selected.max), (idle.min, idle.max));

        let render_menu = |selected| {
            let mut bounds = None;
            let _ = crate::app::test_frame(&ctx, egui::RawInput::default(), |ui| {
                ui.allocate_ui(vec2(240.0, 100.0), |ui| {
                    bounds = Some(menu_item(ui, "Window", selected).rect);
                });
            });
            bounds.unwrap()
        };
        let menu_idle = render_menu(false);
        let menu_selected = render_menu(true);
        assert_eq!((menu_selected.min, menu_selected.max), (menu_idle.min, menu_idle.max));
    }

    #[test]
    fn loop_toggle_keeps_its_bounds() {
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        let render = |events, selected| {
            let mut bounds = None;
            let _ = crate::app::test_frame(&ctx,
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(80.0, 60.0))),
                    events,
                    ..Default::default()
                },
                |ui| {
                    bounds = Some(icon_text_button(ui, Icon::ArrowsRotateClockwise, "Loop", Some(selected)).rect);
                },
            );
            bounds.unwrap()
        };
        let idle = render(vec![], false);
        let pos = idle.center();
        let button = |pressed| egui::Event::PointerButton {
            pos,
            pressed,
            button: egui::PointerButton::Primary,
            modifiers: egui::Modifiers::NONE,
        };
        let hovered = render(vec![egui::Event::PointerMoved(pos)], false);
        let pressed = render(vec![egui::Event::PointerMoved(pos), button(true)], false);
        let selected = render(vec![button(false)], true);
        assert_eq!((hovered.min, hovered.max), (idle.min, idle.max));
        assert_eq!((pressed.min, pressed.max), (idle.min, idle.max));
        assert_eq!((selected.min, selected.max), (idle.min, idle.max));
    }

    #[test]
    fn auto_sized_controls_fit_their_labels() {
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        let output = crate::app::test_frame(&ctx, egui::RawInput::default(), |ui| {
            let response = icon_text_button(ui, Icon::Scissors, "Split", None);
            assert!(response.rect.width() >= label_width(ui, "Split") + 36.0);
        });
        assert!(output.shapes.iter().any(|shape| matches!(
            &shape.shape,
            egui::Shape::Text(text) if text.galley.text() == "Split" && !text.galley.elided
        )));

        let output = crate::app::test_frame(&ctx, egui::RawInput::default(), |ui| {
            let mut format = 0;
            segmented(ui, &mut format, &[(0, "GIF"), (1, "MP4")]);
            assert!(ui.min_rect().width() >= 70.0, "segments collapsed: {:?}", ui.min_rect());
        });
        for label in ["GIF", "MP4"] {
            assert!(output.shapes.iter().any(|shape| matches!(
                &shape.shape,
                egui::Shape::Text(text) if text.galley.text() == label
            )));
        }
    }

    #[test]
    fn inputs_and_dropdowns_have_exactly_the_same_height() {
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        let _ = crate::app::test_frame(&ctx,
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(500.0, 100.0))),
                ..Default::default()
            },
            |ui| {
                ui.horizontal(|ui| {
                    let combo = combo_box(ui, "height-check", theme::PROPERTY_W, "Auto").show_ui(ui, |_| {}).response;
                    let mut number = 1.0;
                    let input = ui.add(egui::DragValue::new(&mut number));
                    let mut text = String::new();
                    let edit = ui.add(singleline_text_edit(&mut text));
                    for (name, height) in [("dropdown", combo.rect.height()), ("input", input.rect.height()), ("text", edit.rect.height())] {
                        assert!((height - theme::CONTROL_H).abs() < 0.01, "{name} height was {height}");
                    }
                });
            },
        );
        let _ = crate::app::test_frame(&ctx, egui::RawInput::default(), |ui| {
            let mut value = 0.5;
            stepped_slider(ui, "Amount", &mut value, 0.0..=1.0, "%", 0.01);
            assert!((ui.min_rect().height() - theme::CONTROL_H).abs() < 0.01, "slider row was {:?}", ui.min_rect());
        });
    }

    #[test]
    fn compact_slider_uses_appkit_proportions_and_preserves_dragging() {
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        let mut value = 0.25f64;
        let mut track_rect = egui::Rect::NOTHING;
        let output = render_compact_slider(&ctx, &mut value, &mut track_rect, vec![]);
        assert!(output.shapes.iter().any(|shape| matches!(
            &shape.shape,
            egui::Shape::Rect(rect) if rect.rect.width() == theme::SLIDER_KNOB_W && rect.rect.height() == theme::SLIDER_KNOB_H
        )));
        assert!(output.shapes.iter().any(|shape| matches!(
            &shape.shape,
            egui::Shape::Rect(rect) if rect.rect.height() == theme::SLIDER_RAIL_H
        )));

        let pos = egui::pos2(track_rect.right() - 2.0, track_rect.center().y);
        let button = |pressed| egui::Event::PointerButton {
            pos,
            pressed,
            button: egui::PointerButton::Primary,
            modifiers: egui::Modifiers::NONE,
        };
        render_compact_slider(&ctx, &mut value, &mut track_rect, vec![egui::Event::PointerMoved(pos), button(true)]);
        render_compact_slider(&ctx, &mut value, &mut track_rect, vec![button(false)]);
        assert!(value > 0.9, "slider drag no longer updates the value: {value}");
    }

    #[test]
    fn compact_slider_paints_no_active_fill_at_zero() {
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        let mut value = 0.0;
        let mut track_rect = egui::Rect::NOTHING;
        let has_active_fill = |output: &egui::FullOutput| {
            output.shapes.iter().any(|shape| matches!(&shape.shape,
                egui::Shape::Rect(rect) if rect.fill == theme::YELLOW && rect.rect.height() == theme::SLIDER_RAIL_H
            ))
        };

        let output = render_compact_slider(&ctx, &mut value, &mut track_rect, vec![]);
        assert!(!has_active_fill(&output), "zero-valued slider painted an active fill");

        value = 0.5;
        let output = render_compact_slider(&ctx, &mut value, &mut track_rect, vec![]);
        assert!(has_active_fill(&output), "positive-valued slider lost its active fill");
    }

    #[test]
    fn color_field_matches_property_size_and_opens_the_full_picker() {
        fn frame(ctx: &egui::Context, color: &mut crate::project::model::Color, events: Vec<egui::Event>) -> egui::FullOutput {
            crate::app::test_frame(ctx, egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(400.0, 400.0))),
                events,
                ..Default::default()
            }, |ui| {
                ui.set_width(280.);
                color_row(ui, "Color", color);
            })
        }
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        let mut color = crate::project::model::Color::rgb(255, 120, 80);
        let before = frame(&ctx, &mut color, vec![]);
        let field = before.shapes.iter().find_map(|shape| match &shape.shape {
            egui::Shape::Rect(r) if r.rect.size() == vec2(theme::PROPERTY_W, theme::CONTROL_H) => Some(r.rect),
            _ => None,
        }).expect("standard property field");
        let side = 16.0;
        let wells: Vec<_> = before.shapes.iter().filter_map(|shape| match &shape.shape {
            egui::Shape::Rect(rect) if (rect.rect.size() - vec2(side, side)).length() < 0.1 => Some(rect),
            _ => None,
        }).collect();
        assert!(wells.len() >= 2, "missing color well fill or border");
        assert!(wells.iter().all(|rect| rect.corner_radius == CornerRadius::same(4)));
        let pos = wells[0].rect.center();
        assert_eq!(pos, field.left_center() + vec2(theme::CONTROL_H / 2.0, 0.0));
        assert!(before.shapes.iter().any(|shape| matches!(&shape.shape,
            egui::Shape::Text(t) if t.galley.text() == "#ff7850" && t.pos.x > wells[0].rect.right()
                && field.contains_rect(egui::Rect::from_min_size(t.pos, t.galley.size())))));
        let button = |pressed| egui::Event::PointerButton {
            pos, pressed, button: egui::PointerButton::Primary, modifiers: egui::Modifiers::NONE,
        };
        frame(&ctx, &mut color, vec![egui::Event::PointerMoved(pos), button(true)]);
        frame(&ctx, &mut color, vec![button(false)]);
        let open = frame(&ctx, &mut color, vec![]);
        assert!(open.shapes.iter().any(|shape| matches!(&shape.shape,
            egui::Shape::Text(text) if text.galley.text().starts_with("R "))), "color picker did not open");
    }

    #[test]
    fn color_hex_edits_rgb_and_alpha_and_preserves_invalid_drafts() {
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        let mut color = crate::project::model::Color::rgb(255, 120, 80);
        let render = |color: &mut crate::project::model::Color, events| crate::app::test_frame(&ctx, egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(400.0, 200.0))),
            events,
            ..Default::default()
        }, |ui| {
            ui.set_width(280.0);
            color_row(ui, "Color", color);
        });
        let key = |key, pressed, modifiers| egui::Event::Key {
            key,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers,
        };
        let output = render(&mut color, vec![]);
        let pos = output.shapes.iter().find_map(|shape| match &shape.shape {
            egui::Shape::Text(text) if text.galley.text() == "#ff7850" => Some(text.pos + text.galley.size() / 2.0),
            _ => None,
        }).expect("hex field");
        let button = |pressed| egui::Event::PointerButton {
            pos,
            pressed,
            button: egui::PointerButton::Primary,
            modifiers: egui::Modifiers::NONE,
        };
        render(&mut color, vec![egui::Event::PointerMoved(pos), button(true)]);
        render(&mut color, vec![button(false)]);
        let replace = |text: &str| vec![
            key(egui::Key::A, true, egui::Modifiers::COMMAND),
            key(egui::Key::A, false, egui::Modifiers::COMMAND),
            egui::Event::Text(text.to_owned()),
        ];
        render(&mut color, replace("#00ff88"));
        assert_eq!(color, crate::project::model::Color::rgb(0, 255, 136));
        render(&mut color, replace("#11223344"));
        assert_eq!(color.0, [0x11, 0x22, 0x33, 0x44]);
        render(&mut color, replace("#12"));
        assert_eq!(color.0, [0x11, 0x22, 0x33, 0x44]);
        let invalid = render(&mut color, vec![]);
        assert!(invalid.shapes.iter().any(|shape| matches!(
            &shape.shape,
            egui::Shape::Text(text) if text.galley.text() == "#12"
        )), "invalid draft was erased while editing");
        render(&mut color, vec![
            key(egui::Key::Enter, true, egui::Modifiers::NONE),
            key(egui::Key::Enter, false, egui::Modifiers::NONE),
        ]);
        let restored = render(&mut color, vec![]);
        assert!(restored.shapes.iter().any(|shape| matches!(
            &shape.shape,
            egui::Shape::Text(text) if text.galley.text() == "#11223344"
        )), "canonical hex was not restored on focus loss");
    }

    #[test]
    fn panel_text_contrast() {
        fn luminance(c: Color32) -> f32 {
            let [r, g, b, _] = egui::Rgba::from(c).to_array();
            0.2126 * r + 0.7152 * g + 0.0722 * b
        }
        for dark in [false, true] {
            let p = theme::palette(dark);
            if !dark {
                assert!(1.05 / (luminance(p.accent_line) + 0.05) >= 4.5);
            }
            for background in [p.sidebar, p.inspector, p.popover, p.window, p.field] {
                for text in [p.text, p.secondary, p.accent_text] {
                    let a = luminance(text);
                    let b = luminance(background);
                    assert!((a.max(b) + 0.05) / (a.min(b) + 0.05) >= 4.5);
                }
                let (a, b) = (luminance(p.accent_line), luminance(background));
                assert!((a.max(b) + 0.05) / (a.min(b) + 0.05) >= 3.);
            }
        }
        assert!((luminance(theme::YELLOW) + 0.05) / (luminance(theme::ON_YELLOW) + 0.05) >= 7.);
    }

    #[test]
    fn focused_switch_responds_to_space() {
        let ctx = egui::Context::default();
        let mut on = false;
        for pressed in [false, true] {
            let mut input = egui::RawInput::default();
            if pressed {
                input.events.push(egui::Event::Key {
                    key: egui::Key::Space,
                    physical_key: None,
                    pressed,
                    repeat: false,
                    modifiers: egui::Modifiers::NONE,
                });
            }
            let _ = crate::app::test_frame(&ctx, input, |ui| {
                let response = switch(ui, "Camera", &mut on);
                assert!(response.rect.height() >= theme::CONTROL_H);
                response.request_focus();
            });
            assert_eq!(on, pressed);
        }
    }
}

/// Segmented control. Returns true when the selection changed.
pub fn segmented<T: PartialEq + Copy>(ui: &mut Ui, value: &mut T, options: &[(T, &str)]) -> bool {
    segments(ui, value, options, false)
}

pub fn choice<T: PartialEq + Copy>(ui: &mut Ui, value: &mut T, options: &[(T, &str)]) -> bool {
    segments(ui, value, options, true)
}

fn segments<T: PartialEq + Copy>(ui: &mut Ui, value: &mut T, options: &[(T, &str)], fill: bool) -> bool {
    let mut changed = false;
    let p = pal(ui);
    egui::Frame::new()
        .fill(if ui.visuals().dark_mode { Color32::from_rgb(0x1f, 0x1f, 0x21) } else { Color32::from_rgb(0xe3, 0xe3, 0xe6) })
        .corner_radius(CornerRadius::same(7))
        .inner_margin(egui::Margin::same(2))
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            ui.spacing_mut().interact_size.y = theme::CONTROL_H - 4.0;
            // Inside right-aligned rows items flow right to left; add them in
            // reverse so they still read left to right.
            let rtl = ui.layout().main_dir() == egui::Direction::RightToLeft;
            ui.horizontal(|ui| {
                let count = options.len().max(1) as f32;
                let width = if fill { (ui.available_width() - 2.0 * (count - 1.0)) / count } else { 0.0 };
                let compact = fill && (count >= 4.0 || width < 60.0);
                // Share the spare room evenly around labels of different lengths.
                // Auto-sized segments still need their text and padding measured
                // explicitly now that their frames are painted without egui::Button.
                let mut widths = options
                    .iter()
                    .map(|(_, label)| {
                        if fill {
                            width
                        } else {
                            ui.painter()
                                .layout_no_wrap((*label).to_owned(), egui::FontId::proportional(theme::CAPTION), p.text)
                                .size()
                                .x
                                + 12.0
                        }
                    })
                    .collect::<Vec<_>>();
                if compact {
                    for (w, (_, label)) in widths.iter_mut().zip(options) {
                        *w = ui.painter().layout_no_wrap((*label).to_owned(), egui::FontId::proportional(theme::CAPTION), p.text).size().x;
                    }
                    let padding = width - widths.iter().sum::<f32>() / count;
                    for w in &mut widths {
                        *w += padding;
                    }
                }
                ui.spacing_mut().button_padding.x = if compact { 4.0 } else { 6.0 };
                for i in 0..options.len() {
                    let index = if rtl { options.len() - 1 - i } else { i };
                    let (v, label) = &options[index];
                    let width = widths[index];
                    let sel = *value == *v;
                    let (rect, response) = ui.allocate_exact_size(vec2(width, theme::CONTROL_H - 4.0), Sense::click());
                    response.widget_info(|| {
                        egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, ui.is_enabled(), sel, *label)
                    });
                    let fill_color = if sel {
                        if ui.visuals().dark_mode { Color32::from_rgb(0x5c, 0x5c, 0x60) } else { Color32::WHITE }
                    } else if response.is_pointer_button_down_on() {
                        p.pressed
                    } else if response.hovered() {
                        p.hover
                    } else {
                        Color32::TRANSPARENT
                    };
                    if fill_color != Color32::TRANSPARENT {
                        ui.painter().rect_filled(rect, CornerRadius::same(5), fill_color);
                    }
                    // Stroke is painted inside in every state, so selection and
                    // hover cannot change the segment's layout size.
                    ui.painter().rect_stroke(
                        rect,
                        CornerRadius::same(5),
                        Stroke::new(0.5, if sel { p.control_border } else { Color32::TRANSPARENT }),
                        egui::StrokeKind::Inside,
                    );
                    if response.has_focus() {
                        ui.painter().rect_stroke(rect, 5, Stroke::new(1.5, p.text), egui::StrokeKind::Inside);
                    }
                    ui.painter().text(
                        rect.center(),
                        egui::Align2::CENTER_CENTER,
                        *label,
                        egui::FontId::proportional(if fill && !compact { theme::BODY } else { theme::CAPTION }),
                        p.text,
                    );
                    if response.clicked() && !sel {
                        *value = *v;
                        changed = true;
                    }
                }
            });
        });
    changed
}

/// Primary (accent) button.
pub fn primary(ui: &mut Ui, text: &str) -> Response {
    primary_sized(ui, text, vec2(0., theme::CONTROL_H))
}

pub fn primary_sized(ui: &mut Ui, text: &str, size: egui::Vec2) -> Response {
    ui.add(
        egui::Button::new(RichText::new(text).color(theme::ON_YELLOW).font(theme::semibold(theme::BODY)))
            .fill(theme::accent())
            .stroke(Stroke::new(1., pal(ui).accent_line))
            .corner_radius(CornerRadius::same(7))
            .min_size(size),
    )
}

/// Fit the gradient presets in one row.
pub fn color_tile_side(ui: &Ui) -> f32 {
    let columns = crate::project::model::GRADIENTS.len() as f32;
    (ui.available_width() - (columns - 1.0) * theme::ROW_GAP) / columns
}

pub fn color_row(ui: &mut Ui, label: &str, c: &mut crate::project::model::Color) {
    row(ui, label, |ui| {
        let size = vec2(theme::PROPERTY_W.min(ui.available_width()), theme::CONTROL_H);
        ui.allocate_ui_with_layout(size, egui::Layout::left_to_right(egui::Align::Center), |ui| {
            let rect = ui.max_rect();
            let p = pal(ui);
            ui.painter().rect_filled(rect, 6, p.control);
            ui.spacing_mut().item_spacing.x = 0.0;
            color_edit(ui, c);
            let focused = color_hex(ui, c);
            let stroke = if focused { Stroke::new(1.5, p.accent_line) } else { Stroke::new(1.0, p.control_border) };
            ui.painter().rect_stroke(rect, 6, stroke, egui::StrokeKind::Inside);
        });
    });
}

fn color_hex(ui: &mut Ui, c: &mut crate::project::model::Color) -> bool {
    let id = ui.auto_id_with("color-hex");
    let mut hex = ui.data_mut(|d| d.get_temp::<String>(id)).unwrap_or_else(|| c.hex());
    let edit = singleline_text_edit(&mut hex)
        .frame(egui::Frame::NONE)
        .margin(egui::Margin { right: 7, ..Default::default() });
    let response = ui.add_sized([ui.available_width(), theme::CONTROL_H], edit);
    if response.changed() {
        ui.data_mut(|d| d.insert_temp(id, hex.clone()));
        if let Some(parsed) = crate::project::model::Color::parse(&hex) {
            *c = parsed;
        }
    }
    if response.lost_focus() {
        ui.data_mut(|d| d.remove::<String>(id));
    }
    let valid = crate::project::model::Color::parse(&hex).is_some();
    response.on_hover_text(if valid {
        "Hex color · #RRGGBB or #RRGGBBAA"
    } else {
        "Enter 6 or 8 hexadecimal digits"
    }).has_focus()
}

fn color_edit(ui: &mut Ui, c: &mut crate::project::model::Color) {
    let mut col = Color32::from_rgba_unmultiplied(c.0[0], c.0[1], c.0[2], c.0[3]);
    let mut hsva = egui::ecolor::Hsva::from_srgba_unmultiplied(col.to_srgba_unmultiplied());
    let popup_id = ui.auto_id_with("color-picker");
    if snapshot_claim(ui, "color") {
        egui::Popup::open_id(ui.ctx(), popup_id);
    }
    let open = egui::Popup::is_id_open(ui.ctx(), popup_id);
    let side = egui::Vec2::splat(theme::CONTROL_H);
    let mut response = symbol_button(ui, "Edit color", true, side, false, |ui, center, _color| {
        let rect = egui::Rect::from_center_size(center, vec2(16.0, 16.0));
        ui.painter().rect_filled(rect, 4, col);
        let p = pal(ui);
        let stroke = if open { Stroke::new(2.0, p.accent_line) } else { Stroke::new(1.0, p.control_border) };
        ui.painter().rect_stroke(rect, 4, stroke, egui::StrokeKind::Inside);
    }).on_hover_text("Click to edit color");
    const PICKER: f32 = 275.0;
    const PICKER_OUTER: f32 = PICKER + 2.0 * MENU_INSET as f32 + 2.0;
    let mut picked = false;
    menu_popup_sized(ui, &response, PICKER_OUTER)
        .id(popup_id)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| {
            menu_contents(ui, PICKER_OUTER);
            ui.spacing_mut().slider_width = PICKER;
            if egui::color_picker::color_picker_hsva_2d(ui, &mut hsva, egui::color_picker::Alpha::Opaque) {
                picked = true;
            }
        });
    if picked {
        response.mark_changed();
    }
    col = Color32::from(hsva);
    let changed = response.changed();
    if changed {
        let [r, g, b, a] = col.to_srgba_unmultiplied();
        c.0 = [r, g, b, a];
    }
}

/// Single-line input with the same height, font and padding as every dropdown.
pub fn singleline_text_edit<'t>(text: &'t mut dyn egui::TextBuffer) -> egui::TextEdit<'t> {
    egui::TextEdit::singleline(text)
        .min_size(vec2(0.0, theme::CONTROL_H))
        .margin(egui::Margin::symmetric(8, theme::DETAIL_GAP as i8))
        .vertical_align(egui::Align::Center)
        .font(egui::FontId::proportional(theme::BODY))
}

/// Small secondary caption text.
pub fn caption(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).size(theme::CAPTION).line_height(Some(theme::CAPTION_LINE_H)).color(pal(ui).secondary));
}

/// Format milliseconds as m:ss.t
pub fn fmt_time(ms: f64) -> String {
    let s = (ms / 1000.0).max(0.0);
    format!("{}:{:04.1}", (s / 60.0) as u64, s % 60.0)
}

/// Small borderless button painted with a Chunk interface icon.
pub fn icon_button(ui: &mut Ui, icon: Icon, enabled: bool) -> Response {
    let toolbar = matches!(
        icon,
        Icon::AngleLeft | Icon::Layers | Icon::Cog | Icon::ArrowRotateLeft | Icon::ArrowRotateRight | Icon::ArrowULeftUp | Icon::ArrowURightUp
    );
    let size = if toolbar { vec2(theme::CONTROL_H, theme::CONTROL_H) } else { vec2(26.0, 22.0) };
    if toolbar {
        icon_button_quiet_sized(ui, icon, enabled, size)
    } else {
        icon_button_sized(ui, icon, enabled, size)
    }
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

pub(super) fn symbol_button(ui: &mut Ui, name: &str, enabled: bool, size: egui::Vec2, quiet: bool,
    paint: impl FnOnce(&Ui, egui::Pos2, Color32)) -> Response {
    let enabled = enabled && ui.is_enabled();
    let (rect, response) = ui.allocate_exact_size(size, if enabled { Sense::click() } else { Sense::hover() });
    let p = pal(ui);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, enabled, name));
    if enabled && response.hovered() {
        let fill = if response.is_pointer_button_down_on() { p.pressed } else { p.hover };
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

/// A small icon of a camera shape (with the current roundness).
fn shape_icon(ui: &Ui, rect: egui::Rect, c: &crate::project::model::CameraStyle, color: Color32) {
    let (w, h) = if c.shape.is_square() { (16.0, 16.0) } else { (22.0, 13.0) };
    let r = egui::Rect::from_center_size(rect.center(), vec2(w, h));
    let pts = bubble_outline(r, c.radius(w as f64, h as f64) as f32, c.squircle_exponent() as f32);
    ui.painter().add(egui::Shape::closed_line(pts, Stroke::new(1.5, color)));
}

/// Show a normalized value as a percentage without rounding untouched values.
pub fn percent(ui: &mut Ui, label: &str, value: &mut f64, limits: std::ops::RangeInclusive<f64>) -> bool {
    let mut pct = *value * 100.;
    if stepped_slider(ui, label, &mut pct, *limits.start() * 100.0..=*limits.end() * 100.0, "%", 1.) {
        *value = pct / 100.;
        return true;
    }
    false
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

/// Row-major anchors, with the origin in the upper left. Custom values leave all dots unselected.
pub fn position_grid(ui: &mut Ui, label: &str, selected: Option<usize>) -> Option<usize> {
    const NAMES: [&str; 9] = [
        "Top left", "Top center", "Top right",
        "Middle left", "Center", "Middle right",
        "Bottom left", "Bottom center", "Bottom right",
    ];
    let mut choice = None;
    control_row(ui, label, 96., |ui| {
        let p = pal(ui);
        let (rect, _) = ui.allocate_exact_size(vec2(theme::PROPERTY_W.min(ui.available_width()), 96.), Sense::hover());
        let canvas = ControlCanvas::new(rect);
        canvas.surface(ui.painter(), p);
        let bounds = canvas.interior();
        for (i, name) in NAMES.iter().enumerate() {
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
    label: &str,
    x: &mut f64,
    y: &mut f64,
    width: &mut f64,
    height: &mut f64,
    min_size: f64,
) {
    let room = ((1.0 - *width).max(0.0), (1.0 - *height).max(0.0));
    position_editor(ui, label, x, y, room);
    let mut resized = percent(ui, "Width", width, min_size..=1.0);
    resized |= percent(ui, "Height", height, min_size..=1.0);
    if resized {
        *x = (*x).clamp(0.0, (1.0 - *width).max(0.0));
        *y = (*y).clamp(0.0, (1.0 - *height).max(0.0));
    }
}

fn position_controls(ui: &mut Ui, label: &str, x: &mut f64, y: &mut f64, room: (f64, f64), show_label: bool) {
    const PAD: f32 = 96.0;
    const GAP: f32 = 12.0;
    let p = pal(ui);
    let controls_width = (ui.available_width() - PAD - GAP).max(140.0);
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = theme::DETAIL_GAP;
        if show_label {
            ui.label(RichText::new(label).font(theme::semibold(theme::CAPTION)).color(p.secondary));
        }
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = GAP;
            let (rect, _) = ui.allocate_exact_size(vec2(PAD, PAD), Sense::hover());
            draggable_position_pad(ui, rect, label, x, y, room);
            ui.allocate_ui_with_layout(
                vec2(controls_width, PAD),
                egui::Layout::top_down(egui::Align::LEFT),
                |ui| {
                    ui.spacing_mut().item_spacing.y = theme::ROW_GAP;
                    ui.add_space((PAD - 68.0) / 2.0);
                    percent(ui, "X", x, 0.0..=room.0.max(0.0));
                    percent(ui, "Y", y, 0.0..=room.1.max(0.0));
                },
            );
        });
    });
}

fn draggable_position_pad(ui: &mut Ui, rect: egui::Rect, label: &str, x: &mut f64, y: &mut f64, room: (f64, f64)) {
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

    let pointer = ui.input(|i| i.pointer.interact_pos());
    if (response.clicked() || response.dragged()) && let Some(pos) = pointer {
        let nx = ((pos.x - bounds.left()) / bounds.width().max(1.0)).clamp(0.0, 1.0) as f64;
        let ny = ((pos.y - bounds.top()) / bounds.height().max(1.0)).clamp(0.0, 1.0) as f64;
        let next = (nx * room.0.max(0.0), ny * room.1.max(0.0));
        if next != (*x, *y) {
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
    let normalized = |value: f64, room: f64| {
        if room > 0.0 { (value / room).clamp(0.0, 1.0) as f32 } else { 0.0 }
    };
    let center = bounds.lerp_inside(vec2(normalized(*x, room.0), normalized(*y, room.1)));
    for row in 0..3 {
        for col in 0..3 {
            let guide = bounds.lerp_inside(vec2(col as f32 / 2.0, row as f32 / 2.0));
            if (guide - center).length() < Knob::RADIUS * 2.0 {
                continue;
            }
            Knob::new(guide, false).paint(painter, p, dark);
        }
    }
    Knob::new(center, true)
        .hovered(response.hovered())
        .pressed(response.is_pointer_button_down_on())
        .paint(painter, p, dark);
    if response.has_focus() {
        canvas.focus_ring(painter, p);
    }
    let cursor = if response.dragged() { egui::CursorIcon::Grabbing } else { egui::CursorIcon::Grab };
    let _ = response
        .on_hover_cursor(cursor)
        .on_hover_text(format!("{label} · drag anywhere to position"));
}

pub fn camera_look(ui: &mut Ui, c: &mut crate::project::model::CameraStyle) -> bool {
    use crate::project::model::{CameraShape, CameraStyle};
    let before = *c;
    let p = pal(ui);
    ui.spacing_mut().item_spacing.y = theme::ROW_GAP;
    heading_text(ui, "Shape");
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = theme::DETAIL_GAP;
        let bw = ((ui.available_width() - 16.0) / 5.0).max(30.0);
        for shape in CameraShape::ALL {
            let sel = c.shape == shape;
            let (rect, resp) = ui.allocate_exact_size(vec2(bw, 30.0), Sense::click());
            resp.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, sel, shape.label()));
            let fill = if sel { theme::accent() } else if resp.hovered() { p.hover } else { p.control };
            ui.painter().rect_filled(rect, CornerRadius::same(6), fill);
            shape_icon(ui, rect, &CameraStyle { shape, ..*c }, if sel { theme::ON_YELLOW } else { p.text });
            if resp.has_focus() {
                ui.painter().rect_stroke(rect, 6, Stroke::new(1.5, p.text), egui::StrokeKind::Inside);
            }
            if resp.on_hover_text(shape.label()).clicked() {
                c.shape = shape;
            }
        }
    });
    if c.shape == CameraShape::Rounded {
        percent(ui, "Width", &mut c.width, 0.25..=2.0);
        percent(ui, "Height", &mut c.height, 0.25..=2.0);
    }
    if c.shape.uses_roundness() {
        let mut radius = c.roundness * 2.;
        if percent(ui, "Roundness", &mut radius, 0.0..=1.0) {
            c.roundness = radius / 2.;
        }
    }
    divided_section(ui, "Size", |ui| {
        percent(ui, "Size", &mut c.size, 0.1..=0.8);
        percent(ui, "During zoom", &mut c.zoom_scale, 0.3..=1.0);
    });
    divided_section(ui, "Position", |ui| {
        position_controls(ui, "Position", &mut c.position.x, &mut c.position.y, (1., 1.), false);
    });
    divided_section(ui, "Effects", |ui| {
        stepped_slider(ui, "Border width", &mut c.border, 0.0..=20.0, " px", 1.);
        if c.border > 0. {
            color_row(ui, "Border color", &mut c.border_color);
        }
        toggle_row(ui, "Mirror camera", &mut c.mirror);
    });
    panel_divider(ui);
    ui.horizontal(|ui| {
        ui.heading(RichText::new("Shadow").font(theme::semibold(theme::BODY)).color(pal(ui).text));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            switch(ui, "Shadow", &mut c.shadow);
        });
    });
    if c.shadow {
        gap(ui, theme::HEADING_GAP);
        ui.push_id("camera-shadow", |ui| super::shadow::controls(ui, &mut c.shadow_settings));
    }
    *c != before
}
