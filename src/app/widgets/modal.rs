//! The one dialog design. A modal has a title row with a dismiss button, an
//! optional description, the content and one action row, on the theme's
//! window surface. The editor behind it is dimmed and can't be clicked.
//!
//! The recording pickers and the just-recorded banner are not modals: a
//! picker needs the whole display to stay interactive, and the banner must
//! not stop the editor. They take the same surface, title and action row.

use super::*;

/// Content width of a modal.
pub const CONTENT_W: f32 = 408.0;
/// Width of a picker's card.
pub const CARD_W: f32 = 340.0;
/// Shortest action button, so "Done" and "Cancel" keep a similar footprint.
pub const MIN_ACTION_W: f32 = 96.0;
/// The dim over whatever is behind a modal.
pub const BACKDROP: Color32 = Color32::from_black_alpha(96);

/// The one dialog surface: the theme's window frame.
pub fn surface(ui: &Ui) -> egui::Frame {
    egui::Frame::window(ui.style())
}

/// A dialog title.
pub fn title_text(ui: &mut Ui, text: &str) -> Response {
    ui.label(theme::text(theme::TypeRole::Title, text, pal(ui).text))
}

/// The sentence under a dialog title.
pub fn description_text(ui: &mut Ui, text: &str, centered: bool) -> Response {
    text_label(ui, theme::TypeRole::Body, text, centered)
}

/// A small note over the actions.
fn note_text(ui: &mut Ui, text: &str, centered: bool) -> Response {
    text_label(ui, theme::TypeRole::Caption, text, centered)
}

fn text_label(ui: &mut Ui, role: theme::TypeRole, text: &str, centered: bool) -> Response {
    let text = theme::text(role, text, pal(ui).secondary);
    if centered {
        centred(ui, |ui| ui.label(text)).inner
    } else {
        ui.label(text)
    }
}

/// Lay `add` out across the full width with each widget centred on the axis.
fn centred<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> egui::InnerResponse<R> {
    ui.allocate_ui_with_layout(vec2(ui.available_width(), 0.0), egui::Layout::top_down(egui::Align::Center), add)
}

/// A compact strip on the shared surface. Its buttons set the height.
pub fn strip<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> egui::InnerResponse<R> {
    surface(ui)
        .inner_margin(egui::Margin::symmetric(12, theme::DETAIL_GAP as i8))
        .show(ui, add)
}

/// A hint pill over a dimmed recording picker.
pub fn hint(ui: &Ui, center: egui::Pos2, text: &str) -> egui::Rect {
    let galley = ui.painter().layout_no_wrap(text.into(), theme::TypeRole::Body.font(), pal(ui).text);
    let rect = egui::Rect::from_center_size(center, galley.size() + vec2(24.0, 16.0));
    let v = ui.visuals();
    ui.painter().rect(rect, v.window_corner_radius, v.window_fill, v.window_stroke, egui::StrokeKind::Inside);
    ui.painter().galley(rect.center() - galley.size() / 2.0, galley, pal(ui).text);
    rect
}

/// A recording picker dims the whole display, so it is always a dark surface,
/// whatever the system appearance.
pub fn picker_style(ui: &mut Ui) {
    *ui.visuals_mut() = ui.ctx().style_of(egui::Theme::Dark).visuals.clone();
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActionKind {
    /// The one action Enter runs. It sits on the right.
    Primary,
    Secondary,
    /// An action that can't be undone: in the warning color, never the primary action.
    Destructive,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Action {
    pub label: String,
    pub kind: ActionKind,
    pub enabled: bool,
    keep_accent: bool,
    /// Shown on hover. A disabled action says why it is disabled.
    pub hint: Option<String>,
}

impl Action {
    pub fn primary(label: impl Into<String>) -> Self {
        Self::new(label, ActionKind::Primary)
    }

    pub fn secondary(label: impl Into<String>) -> Self {
        Self::new(label, ActionKind::Secondary)
    }

    pub fn destructive(label: impl Into<String>) -> Self {
        Self::new(label, ActionKind::Destructive)
    }

    /// Keep the action in sight but inert, and say why on hover.
    pub fn disabled(mut self, hint: impl Into<String>) -> Self {
        self.enabled = false;
        self.hint = Some(hint.into());
        self
    }

    pub fn keep_accent(mut self) -> Self {
        self.keep_accent = true;
        self
    }

    /// Explain the action on hover.
    pub fn hint(mut self, hint: impl Into<String>) -> Self {
        self.hint = Some(hint.into());
        self
    }

    fn new(label: impl Into<String>, kind: ActionKind) -> Self {
        Self { label: label.into(), kind, enabled: true, keep_accent: false, hint: None }
    }
}

/// How a surface draws its secondary actions. A dialog on its own window
/// keeps them flat. A surface floating over a dimmed screen, such as a
/// picker's card, borders them, so that each action reads as a button and
/// the padding around the row is the same on every side.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActionLook {
    Quiet,
    Bordered,
}

struct DrawnActions {
    clicked: Option<usize>,
    /// The action keyboard focus goes to when a modal opens.
    focus: Option<Response>,
}

/// One action row: the primary action on the right, every other action to
/// its left in the order given. Returns the action that was clicked. `id`
/// tells this surface's row apart from any other drawn in the same frame.
pub fn action_row(ui: &mut Ui, id: egui::Id, actions: &[Action], look: ActionLook) -> Option<usize> {
    draw_actions(ui, id, actions, false, look).clicked
}

fn draw_actions(ui: &mut Ui, id: egui::Id, actions: &[Action], centered: bool, look: ActionLook) -> DrawnActions {
    let mut drawn = DrawnActions { clicked: None, focus: None };
    if actions.is_empty() {
        return drawn;
    }
    let primary = actions.iter().position(|a| a.kind == ActionKind::Primary);
    // Right to left: the primary action, then the others away from it.
    let order: Vec<usize> = primary
        .into_iter()
        .chain((0..actions.len()).rev().filter(|index| Some(*index) != primary))
        .collect();
    let last = order.last().copied();
    // The row's id comes from the surface, not from its place in the frame:
    // two surfaces can share a frame, and an action keeps its focus when the
    // content above it grows or shrinks. The row is as wide as the surface
    // and only as tall as its buttons.
    let row_id = id.with("modal-actions");
    ui.scope_builder(egui::UiBuilder::new().id(row_id), |ui| {
        let mut place = |ui: &mut Ui, index: usize| {
            let response = ui.push_id(index, |ui| action_button(ui, &actions[index], look)).inner;
            if response.clicked() {
                drawn.clicked = Some(index);
            }
            if Some(index) == primary || (primary.is_none() && Some(index) == last) {
                drawn.focus = Some(response.clone());
            }
        };
        if centered {
            // The actions sit as one group on the dialog's axis.
            let group: f32 = actions.iter().map(|action| action_width(ui, action, look)).sum::<f32>()
                + theme::ROW_GAP * actions.len().saturating_sub(1) as f32;
            ui.allocate_ui_with_layout(vec2(ui.available_width(), 0.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                ui.add_space(((ui.available_width() - group) / 2.0).max(0.0));
                ui.spacing_mut().item_spacing.x = theme::ROW_GAP;
                for index in 0..actions.len() {
                    place(ui, index);
                }
            });
        } else {
            ui.allocate_ui_with_layout(vec2(ui.available_width(), 0.0), egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = theme::ROW_GAP;
                for index in order {
                    place(ui, index);
                }
            });
        }
    });
    drawn
}

/// How wide an action's button is.
fn action_width(ui: &Ui, action: &Action, look: ActionLook) -> f32 {
    let primary = action.kind == ActionKind::Primary;
    let role = if primary { theme::TypeRole::PrimaryButton } else { theme::TypeRole::Button };
    let label = ui.painter().layout_no_wrap(action.label.clone(), role.font(), pal(ui).text).size().x;
    // A filled button keeps a similar footprint whatever its label says. A
    // flat action is only as wide as its label and its padding, so the label
    // sits centred in it.
    if primary || look == ActionLook::Bordered {
        (label + 2.0 * theme::GROUP_GAP).max(MIN_ACTION_W)
    } else {
        button_width(ui, &action.label, false)
    }
}

fn action_button(ui: &mut Ui, action: &Action, look: ActionLook) -> Response {
    let size = vec2(action_width(ui, action, look), theme::CONTROL_H);
    let response = match (action.kind, look) {
        (ActionKind::Primary, _) => primary_action(ui, action, size),
        (ActionKind::Secondary, ActionLook::Bordered) => bordered_button(ui, &action.label, size, action.enabled),
        (ActionKind::Secondary, ActionLook::Quiet) => {
            text_button(ui, &action.label, None, false, action.enabled, size, TextButtonKind::Quiet)
        }
        (ActionKind::Destructive, _) => {
            text_button(ui, &action.label, None, false, action.enabled, size, TextButtonKind::Destructive)
        }
    };
    match &action.hint {
        Some(hint) => response.on_hover_text(hint),
        None => response,
    }
}

/// A secondary action drawn as a bordered button: the control fill, a
/// hairline and a label centred in it.
fn bordered_button(ui: &mut Ui, label: &str, size: egui::Vec2, enabled: bool) -> Response {
    let enabled = enabled && ui.is_enabled();
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, response) = ui.allocate_exact_size(size, sense);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, enabled, label));
    let p = pal(ui);
    let hover = motion::toggle(ui, response.id.with("hover"), enabled && response.hovered());
    let fill = if !enabled {
        Color32::TRANSPARENT
    } else if response.is_pointer_button_down_on() {
        theme::blend(p.control, p.pressed)
    } else {
        lerp_color(p.control, theme::blend(p.control, p.hover), hover)
    };
    ui.painter().rect(rect, 7, fill, Stroke::new(1., p.control_border), egui::StrokeKind::Inside);
    if response.has_focus() {
        ui.painter().rect_stroke(rect, 7, Stroke::new(1.5, p.text), egui::StrokeKind::Inside);
    }
    let color = if enabled { p.text } else { p.tertiary };
    let galley = ui.painter().layout_job(theme::singleline_job(theme::TypeRole::Button, label, color));
    let at = pos2(rect.center().x - galley.size().x / 2.0, label_top(rect.center().y, &galley));
    ui.painter().galley(at, galley, color);
    hand(response, enabled)
}

fn primary_action(ui: &mut Ui, action: &Action, size: egui::Vec2) -> Response {
    let label = action.label.as_str();
    if !action.enabled {
        let p = pal(ui);
        let (ink, fill, border) = if action.keep_accent {
            (theme::ON_YELLOW, theme::accent(), p.accent_line)
        } else {
            (p.secondary, p.control, p.control_border)
        };
        return ui
            .scope(|ui| {
                // The palette already accounts for the disabled state.
                ui.visuals_mut().disabled_alpha = 1.0;
                ui.add_enabled(
                    false,
                    egui::Button::new(theme::text(theme::TypeRole::PrimaryButton, label, ink))
                        .fill(fill)
                        .stroke(Stroke::new(1., border))
                        .corner_radius(CornerRadius::same(7))
                        .min_size(size),
                )
            })
            .inner;
    }
    let response = primary_sized(ui, label, size);
    // egui's button shows no keyboard focus of its own.
    if response.has_focus() {
        ui.painter().rect_stroke(response.rect, 7, Stroke::new(1.5, pal(ui).text), egui::StrokeKind::Inside);
    }
    response
}

/// The content, one group gap below what precedes it. `gap` counts on a widget
/// before it, so content that draws nothing takes the gap back.
fn body<T>(ui: &mut Ui, content: impl FnOnce(&mut Ui) -> T) -> T {
    gap(ui, theme::GROUP_GAP);
    let top = ui.cursor().top();
    let inner = content(ui);
    if ui.cursor().top() == top {
        ui.add_space(ui.spacing().item_spacing.y - theme::GROUP_GAP);
    }
    inner
}

/// One dialog over a dimmed editor.
pub struct Modal {
    id: egui::Id,
    title: String,
    description: Option<String>,
    status: Option<String>,
    actions: Vec<Action>,
    closable: bool,
    centered: bool,
    width: f32,
}

/// What a modal did this frame.
pub struct ModalResponse<T> {
    /// What the content returned.
    pub inner: T,
    /// The action that was clicked, or run with Enter. An index into the modal's actions.
    pub action: Option<usize>,
    /// The modal should close: Esc, the dismiss button, a click outside or `ui.close()`.
    pub closed: bool,
    /// The user tried to close a modal that must stay open.
    pub blocked: bool,
}

impl Modal {
    pub fn new(id: egui::Id, title: impl Into<String>) -> Self {
        Self {
            id,
            title: title.into(),
            description: None,
            status: None,
            actions: Vec::new(),
            closable: true,
            centered: false,
            width: CONTENT_W,
        }
    }

    pub fn description(mut self, text: impl Into<String>) -> Self {
        self.description = Some(text.into());
        self
    }

    /// A line over the actions: why the modal stays open, or why its primary action waits.
    pub fn status(mut self, text: impl Into<String>) -> Self {
        self.status = Some(text.into());
        self
    }

    pub fn actions(mut self, actions: impl IntoIterator<Item = Action>) -> Self {
        self.actions = actions.into_iter().collect();
        self
    }

    /// A modal with a job running keeps its buttons and says why it stays open.
    pub fn closable(mut self, closable: bool) -> Self {
        self.closable = closable;
        self
    }

    /// Centre the title, the description and the action row, and bring the
    /// actions up under the content with no divider between. This suits a
    /// short prompt, such as asking for a key.
    pub fn centered(mut self, centered: bool) -> Self {
        self.centered = centered;
        self
    }

    pub fn width(mut self, width: f32) -> Self {
        self.width = width;
        self
    }

    pub fn show<T>(self, ctx: &egui::Context, content: impl FnOnce(&mut Ui) -> T) -> ModalResponse<T> {
        let Self { id, title, description, status, actions, closable, centered, width } = self;
        // The layer of `egui::Modal::default_area`.
        let layer = egui::LayerId::new(egui::Order::Foreground, id);
        let first_frame = !ctx.memory(|m| m.areas().visible_last_frame(&layer));
        // egui names the previous frame's top modal, so a new one counts itself.
        let is_top = first_frame || ctx.memory(|m| m.top_modal_layer()) == Some(layer);
        let return_focus = id.with("modal-return-focus");
        if first_frame {
            // Remember keyboard focus for when the modal closes.
            let focused = ctx.memory(|m| m.focused());
            ctx.data_mut(|d| d.insert_temp(return_focus, focused));
        }
        // Enter belongs to the primary action. The modal claims it before its
        // content is drawn, so a focused button inside doesn't take it as well.
        // Key repeats are swallowed too, so holding Enter runs the action once.
        let enter = is_top
            && !egui::Popup::is_any_open(ctx)
            && ctx.input_mut(|i| {
                let first = i.events.iter().any(|event| matches!(
                    event,
                    egui::Event::Key { key: egui::Key::Enter, pressed: true, repeat: false, .. }
                ));
                i.consume_key(egui::Modifiers::NONE, egui::Key::Enter) && first
            });

        let out = egui::Modal::new(id)
            .backdrop_color(BACKDROP)
            .frame(egui::Frame::window(ctx.global_style().as_ref()))
            .show(ctx, |ui| {
                ui.set_width(width);
                ui.spacing_mut().item_spacing = vec2(theme::ROW_GAP, theme::ROW_GAP);
                let dismiss_clicked = title_row(ui, &title, Some(closable), centered);
                if let Some(text) = &description {
                    description_text(ui, text, centered);
                }
                let inner = body(ui, content);
                if !actions.is_empty() {
                    if let Some(text) = &status {
                        gap(ui, theme::GROUP_GAP);
                        note_text(ui, text, centered);
                    }
                    if centered {
                        // The actions hug the content.
                        gap(ui, theme::GROUP_GAP);
                    } else {
                        divider(ui, theme::GROUP_GAP);
                    }
                }
                (inner, draw_actions(ui, id, &actions, centered, ActionLook::Quiet), dismiss_clicked)
            });
        let wanted_out = out.should_close();
        let (inner, drawn, dismiss_clicked) = out.inner;
        let requested = dismiss_clicked || wanted_out;

        let primary = actions.iter().position(|a| a.kind == ActionKind::Primary);
        let action = if enter && primary.is_some_and(|index| actions[index].enabled) {
            primary
        } else {
            drawn.clicked
        };
        let closed = closable && requested;
        let blocked = !closable && requested;

        let previous = ctx.data(|d| d.get_temp::<Option<egui::Id>>(return_focus)).flatten();
        if closed {
            // Keyboard focus returns to whatever had it before the modal opened.
            ctx.data_mut(|d| d.remove_temp::<Option<egui::Id>>(return_focus));
            if let Some(previous) = previous {
                ctx.memory_mut(|m| m.request_focus(previous));
            }
        } else if first_frame && ctx.memory(|m| m.focused()) == previous {
            // Keyboard focus moves into the modal, unless its content already took it.
            if let Some(target) = drawn.focus {
                target.request_focus();
            }
        }
        ModalResponse { inner, action, closed, blocked }
    }
}

/// A picker's card: the modal's title, description, content and action row on
/// the shared surface, without blocking what is behind it. `id` tells this
/// card apart from any other drawn in the same frame.
pub struct Card {
    id: egui::Id,
    title: String,
    description: Option<String>,
    actions: Vec<Action>,
}

impl Card {
    pub fn new(id: egui::Id, title: impl Into<String>) -> Self {
        Self { id, title: title.into(), description: None, actions: Vec::new() }
    }

    pub fn description(mut self, text: impl Into<String>) -> Self {
        self.description = Some(text.into());
        self
    }

    pub fn actions(mut self, actions: impl IntoIterator<Item = Action>) -> Self {
        self.actions = actions.into_iter().collect();
        self
    }

    /// The card's height with content `content_h` points tall.
    pub fn height(&self, ui: &Ui, content_h: f32) -> f32 {
        let frame = surface(ui);
        f32::from(frame.inner_margin.top + frame.inner_margin.bottom)
            + 2.0 * frame.stroke.width
            + theme::TypeRole::Title.line_height()
            + if self.description.is_some() { theme::DETAIL_GAP + theme::BODY_LINE_H } else { 0. }
            // The content, with the gap that opens the room for it.
            + if content_h > 0.0 { theme::GROUP_GAP + content_h } else { 0.0 }
            + 2.0 * theme::GROUP_GAP
            + theme::CONTROL_H
    }

    /// Draw the card with its top-left corner at `rect.min`. Returns the
    /// action that was clicked. `rect.height()` should come from [`Self::height`].
    pub fn show(self, ui: &mut Ui, rect: egui::Rect, content: impl FnOnce(&mut Ui)) -> Option<usize> {
        let Self { id, title, description, actions } = self;
        ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
            surface(ui)
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing = vec2(theme::ROW_GAP, theme::ROW_GAP);
                    let p = pal(ui);
                    ui.add(egui::Label::new(theme::text(theme::TypeRole::Title, title, p.text)).truncate());
                    if let Some(text) = description {
                        ui.add_space(theme::DETAIL_GAP - theme::ROW_GAP);
                        ui.add(egui::Label::new(theme::text(theme::TypeRole::Body, text, p.secondary)).truncate());
                    }
                    body(ui, content);
                    divider(ui, theme::GROUP_GAP);
                    draw_actions(ui, id, &actions, false, ActionLook::Bordered).clicked
                })
                .inner
        })
        .inner
    }
}

/// The title row: the title on the left and, for a modal, the dismiss button
/// on the right. A centered title sits on the dialog's axis, with as much
/// room on the left as the dismiss button takes on the right. Returns whether
/// the dismiss button was clicked.
fn title_row(ui: &mut Ui, title: &str, closable: Option<bool>, centered: bool) -> bool {
    let mut clicked = false;
    ui.horizontal(|ui| {
        if centered {
            // As much room on the left as the dismiss button takes on the
            // right, so the title lands on the dialog's axis.
            ui.allocate_exact_size(vec2(20., 20.), Sense::hover());
            let room = ui.available_width() - 20.0 - theme::ROW_GAP;
            ui.allocate_ui_with_layout(vec2(room, 0.0), egui::Layout::top_down(egui::Align::Center), |ui| title_text(ui, title));
        } else {
            title_text(ui, title);
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if let Some(closable) = closable {
                let dismiss = if closable {
                    dismiss(ui, "Close")
                } else {
                    ui.add_enabled_ui(false, |ui| dismiss(ui, "Close")).inner
                };
                clicked = dismiss.clicked();
            }
        });
    });
    clicked
}

#[cfg(test)]
mod tests;
