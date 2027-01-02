use super::*;

/// Headless snapshot requests, set only by `snapshot::render`.
fn snapshot_request(ui: &Ui) -> Option<String> {
    ui.ctx().data(|d| d.get_temp::<String>(egui::Id::new("snapshot-menu-request")))
}

pub(in crate::app) fn snapshot_claim(ui: &Ui, name: &str) -> bool {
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
pub const MENU_INSET: i8 = 6;
const MENU_ROW: f32 = 26.;
pub(super) const MENU_GAP: f32 = 2.;

pub fn menu_frame(ui: &Ui) -> egui::Frame {
    egui::Frame::popup(ui.style()).inner_margin(egui::Margin::same(MENU_INSET))
}

/// Keep the popup and its list on the same inset.
/// The area bounds include the popup frame's 1 pt stroke per side.
pub fn menu_contents(ui: &mut Ui, outer_width: f32) {
    ui.set_width((outer_width - 2.0 * f32::from(MENU_INSET) - 2.0).max(0.0));
    ui.spacing_mut().menu_margin = egui::Margin::same(MENU_INSET);
    ui.spacing_mut().item_spacing = vec2(theme::ROW_GAP, MENU_GAP);
}

pub fn menu_popup<'a>(ui: &Ui, response: &'a Response) -> egui::Popup<'a> {
    egui::Popup::menu(response)
        .style(egui::style::StyleModifier::default())
        .frame(menu_frame(ui))
        .gap(theme::DETAIL_GAP)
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
    ui.label(theme::text(theme::TypeRole::Heading, title, p.text));
    gap(ui, theme::ROW_GAP);
}

pub fn menu_section(ui: &mut Ui, title: &str) -> Response {
    let p = pal(ui);
    let label = ui.label(
        theme::text(theme::TypeRole::SmallLabel, title, p.secondary),
    );
    gap(ui, theme::ROW_GAP);
    label
}

fn menu_popup_style() -> egui::style::StyleModifier {
    egui::style::StyleModifier::new(|style| {
        style.spacing.menu_margin = egui::Margin::same(MENU_INSET);
        style.spacing.item_spacing = vec2(theme::ROW_GAP, MENU_GAP);
    })
}

pub(in crate::app) fn chevron(ui: &Ui, center: egui::Pos2, size: f32, color: Color32, open: bool) {
    let id = ui.id().with(("chevron", center.x.to_bits(), center.y.to_bits()));
    let openness = motion::toggle(ui, id, open);
    Icon::AngleDown.paint_rotated(ui, center, size, color, openness * std::f32::consts::PI);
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
        .icon(|ui, rect, visuals, open| chevron(ui, rect.center(), 12.0, visuals.fg_stroke.color, open))
}

fn menu_size(ui: &Ui) -> egui::Vec2 {
    let available = ui.available_width();
    let width = if available.is_finite() { available.max(140.0) } else { 140.0 };
    vec2(width, MENU_ROW)
}

/// A full-width menu row with a stable hover frame and a Chunk checkmark.
pub fn menu_item(ui: &mut Ui, label: &str, selected: bool) -> Response {
    menu_item_enabled(ui, label, selected, true)
}

pub fn preset_item(ui: &mut Ui, name: &str, description: &str) -> Response {
    let enabled = ui.is_enabled();
    let (rect, response) = buttons::allocate_button(ui, vec2(menu_size(ui).x, 46.), enabled);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, enabled, name));
    let p = pal(ui);
    ui.painter().rect_filled(rect, 6., buttons::toolbar_fill(ui, &response, enabled, false));
    if response.has_focus() {
        ui.painter().rect_stroke(rect, 6., Stroke::new(1.5, p.text), egui::StrokeKind::Inside);
    }
    for (label, role, color, offset) in [
        (name, theme::TypeRole::Button, p.text, -8.),
        (description, theme::TypeRole::Caption, p.secondary, 9.),
    ] {
        let mut job = theme::singleline_job(role, label, color);
        job.wrap = egui::text::TextWrapping::truncate_at_width(rect.width() - 16.);
        let galley = ui.painter().layout_job(job);
        let at = egui::pos2(rect.left() + 8., buttons::label_top(rect.center().y + offset, &galley));
        ui.painter().galley(at, galley, color);
    }
    response
}

pub fn menu_item_enabled(ui: &mut Ui, label: &str, selected: bool, enabled: bool) -> Response {
    text_button(ui, label, None, selected, enabled, menu_size(ui), TextButtonKind::Menu)
}

/// A full-width menu action with a leading Chunk icon.
pub fn menu_icon_item(ui: &mut Ui, label: &str, icon: Icon) -> Response {
    menu_icon_item_enabled(ui, label, icon, true)
}

pub fn menu_icon_item_enabled(ui: &mut Ui, label: &str, icon: Icon, enabled: bool) -> Response {
    text_button(ui, label, Some(icon), false, enabled, menu_size(ui), TextButtonKind::MenuIcon)
}

/// A selectable menu row with a leading texture, such as a window's app icon.
pub fn menu_texture_item(ui: &mut Ui, label: &str, texture: &egui::TextureHandle, selected: bool) -> Response {
    text_button_leading(ui, label, Some(Leading::Texture(texture.clone())), selected, true, menu_size(ui), TextButtonKind::MenuIcon)
}

/// A menu row which opens another menu, with a Chunk trailing chevron.
pub fn menu_button(ui: &mut Ui, label: &str, add: impl FnOnce(&mut Ui)) -> Response {
    menu_button_sized(ui, label, MENU_SUB_W, add)
}

pub fn menu_button_sized(ui: &mut Ui, label: &str, outer_width: f32, add: impl FnOnce(&mut Ui)) -> Response {
    let response = text_button(ui, label, Some(Icon::AngleRight), false, true, menu_size(ui), TextButtonKind::Menu);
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

fn menu_control_row(ui: &mut Ui, label: &str, selected: bool) -> Response {
    text_button(ui, label, None, selected, true, menu_size(ui), TextButtonKind::MenuControl)
}

/// Mutually exclusive menu choice with a radio affordance, not a checkmark.
pub fn menu_radio<T: PartialEq + Copy>(ui: &mut Ui, label: &str, current: &mut T, value: T) -> Response {
    let selected = *current == value;
    let mut response = menu_control_row(ui, label, selected);
    let p = pal(ui);
    let center = response.rect.right_center() - vec2(16.0, 0.0);
    let selected_amount = motion::toggle(ui, response.id.with("radio"), selected);
    let color = lerp_color(p.tertiary, p.accent_line, selected_amount);
    ui.painter().circle_stroke(center, 6.0, Stroke::new(1.5, color));
    if selected_amount > 0.0 {
        ui.painter().circle_filled(center, 3.0 * selected_amount, color);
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
    let mut response = menu_control_row(ui, label, *on);
    let p = pal(ui);
    let center = response.rect.right_center() - vec2(16.0, 0.0);
    let rect = egui::Rect::from_center_size(center, vec2(16.0, 16.0));
    let checked = motion::toggle(ui, response.id.with("checkbox"), *on);
    if checked > 0.0 {
        ui.painter().rect_filled(rect, 4, theme::accent().linear_multiply(checked));
    }
    let color = lerp_color(p.tertiary, p.accent_line, checked);
    ui.painter().rect_stroke(rect, 4, Stroke::new(1.5, color), egui::StrokeKind::Inside);
    if checked > 0.0 {
        Icon::Checkmark.paint(ui, center, 12.0, theme::ON_YELLOW.linear_multiply(checked));
    }
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }
    response.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Checkbox, ui.is_enabled(), *on, label));
    response
}
