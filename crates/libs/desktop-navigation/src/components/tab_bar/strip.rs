use desktop_assets::assets::Icon;
use desktop_ui_controls::glass::{
    ChromeDensity, GlassElevation, ResolvedGlassTokens, glass_container_style, specular_rim_overlay,
};
use desktop_ui_controls::icons::icon_svg;
use desktop_ui_controls::overlays::BelowOverlay;
use desktop_ui_controls::right_click_area::RightClickArea;
use desktop_ui_controls::system_settings_common::icons::icon_btn_style;
use desktop_ui_controls::tab_overflow;
use desktop_workspace::views::project::layout::work_resources::{
    NEW_TAB_SHORTCUT, NEW_TAB_SIZE, new_tab_button, resource_tooltip,
};
use iced::advanced::Renderer as _;
use iced::advanced::{Clipboard, Layout, Shell, Widget, layout, mouse, overlay, renderer, widget};
use iced::widget::{Row, Space, Stack, button, column, container, opaque, scrollable};
use iced::{
    Element, Event, Length, Point, Rectangle, Renderer, Size, Theme, Vector, keyboard, touch,
    window,
};

use super::super::top_bar::{Menu, widgets};
use super::{Message, State, TabIcon, is_closable_main_tab, tab_btn_with_glass};

const TAB_SPACING: f32 = 3.0;
const TAB_SPACING_MINIMAL: f32 = 2.0;
const DRAG_THRESHOLD: f32 = 5.0;

#[derive(Default)]
struct StripState {
    press: Option<Press>,
}

struct Press {
    id: String,
    origin: Point,
    dragging: bool,
}

#[derive(Clone)]
struct Tab {
    id: String,
    title: String,
    icon: Option<TabIcon>,
    active: bool,
}

pub(super) struct TabStrip {
    projects: Vec<Tab>,
    project_slot: Option<usize>,
    projects_open: bool,
    projects_label: &'static str,
    tabs: Vec<Tab>,
    visible: Vec<usize>,
    hovered_tab_id: Option<String>,
    add_label: &'static str,
    overflow_label: &'static str,
    add_shortcut: Option<&'static str>,
    overflow_open: bool,
    tokens: Option<ResolvedGlassTokens>,
    content: Element<'static, Message>,
}

impl TabStrip {
    pub(super) fn new_with_glass(app: &State<'_>, tokens: Option<ResolvedGlassTokens>) -> Self {
        let i18n = desktop_i18n::I18n::new(app.desktop_locale);
        let mut tabs = Vec::new();
        let mut projects = Vec::new();
        let mut project_slot = None;
        for tab in app.open_tabs.iter().filter(|tab| !tab.id.starts_with("find:")) {
            let item =
                Tab {
                    title: app.aliases.get(&tab.id).cloned().unwrap_or_else(|| {
                        desktop_i18n::other::tab_label(i18n, &tab.id, &tab.title)
                    }),
                    icon: app
                        .tab_icons
                        .iter()
                        .find_map(|&(id, icon)| (id == tab.id.as_str()).then_some(icon)),
                    active: app.active_tab_id.as_deref() == Some(tab.id.as_str()),
                    id: tab.id.clone(),
                };
            if crate::panel::project_workspace::project_path(tab).is_some() {
                project_slot.get_or_insert(tabs.len());
                projects.push(item);
            } else {
                tabs.push(item);
            }
        }
        if let Some(slot) = project_slot {
            let current = projects.iter().find(|tab| tab.active).unwrap_or(&projects[0]);
            tabs.insert(slot, current.clone());
        }
        Self {
            projects,
            project_slot,
            projects_open: app.projects_open,
            projects_label: i18n.__("项目"),
            tabs,
            visible: Vec::new(),
            hovered_tab_id: app.hovered_tab_id.clone(),
            add_label: i18n.__("新增标签页"),
            overflow_label: i18n.__("更多标签页"),
            add_shortcut: (cfg!(not(target_arch = "wasm32"))
                && (app.screen != super::Screen::Project
                    || app
                        .active_tab_id
                        .as_deref()
                        .and_then(super::parse_work_resource_tab_id)
                        .is_some()))
            .then_some(NEW_TAB_SHORTCUT),
            overflow_open: app.overflow_open,
            tokens,
            content: Space::new().into(),
        }
    }

    fn spacing(&self) -> f32 {
        if self
            .tokens
            .as_ref()
            .is_some_and(|tokens| tokens.chrome_density == ChromeDensity::Minimal)
        {
            TAB_SPACING_MINIMAL
        } else {
            TAB_SPACING
        }
    }

    fn tab_at(&self, layout: Layout<'_>, point: Point) -> Option<&str> {
        self.visible
            .iter()
            .zip(layout.children())
            .find(|(_, child)| child.bounds().contains(point))
            .map(|(&index, _)| self.tabs[index].id.as_str())
    }

    fn drag_slots(&self, layout: Layout<'_>, point: Point, id: &str) -> Option<(usize, usize)> {
        let from = self.visible.iter().position(|&index| self.tabs[index].id == id)?;
        if !layout.bounds().contains(point)
            || layout
                .children()
                .nth(self.visible.len())
                .is_some_and(|control| point.x >= control.bounds().x)
        {
            return None;
        }
        let mut to = from;
        for (index, (&slot, child)) in self.visible.iter().zip(layout.children()).enumerate() {
            if !is_closable_main_tab(&self.tabs[slot].id) {
                continue;
            }
            if index < from && point.x <= child.bounds().center_x() {
                to = index;
                break;
            }
            if index > from && point.x >= child.bounds().center_x() {
                to = index;
            }
        }
        Some((from, to))
    }
}

#[cfg(test)]
pub(super) fn visible_tab_count(widths: impl IntoIterator<Item = f32>, available: f32) -> usize {
    visible_tab_count_with_spacing(widths, available, TAB_SPACING)
}

fn visible_tab_count_with_spacing(
    widths: impl IntoIterator<Item = f32>,
    available: f32,
    spacing: f32,
) -> usize {
    tab_overflow::visible_tab_count(widths, available, spacing, Some(NEW_TAB_SIZE))
}

impl Widget<Message, Theme, Renderer> for TabStrip {
    fn tag(&self) -> widget::tree::Tag {
        widget::tree::Tag::of::<StripState>()
    }

    fn state(&self) -> widget::tree::State {
        widget::tree::State::new(StripState::default())
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }

    fn diff(&self, _tree: &mut widget::Tree) {}

    fn layout(
        &mut self,
        tree: &mut widget::Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let available = limits.max();
        let spacing = self.spacing();
        let tokens = self.tokens.as_ref();
        let measurement_limits =
            layout::Limits::new(Size::ZERO, Size::new(f32::INFINITY, available.height));
        let measure = |index: usize, tab: &Tab| {
            let picker = (self.project_slot == Some(index) && self.projects.len() > 1).then(|| {
                menu_button(
                    self.projects.iter(),
                    self.projects_open,
                    self.projects_label,
                    Menu::ProjectTabs,
                    tokens,
                )
            });
            let mut button = tab_btn_with_glass(
                tab.id.clone(),
                tab.title.clone(),
                tab.icon,
                picker,
                tab.active,
                self.hovered_tab_id.as_deref() == Some(tab.id.as_str()),
                tokens,
            );
            let mut state = widget::Tree::new(button.as_widget());
            let width = button
                .as_widget_mut()
                .layout(&mut state, renderer, &measurement_limits)
                .size()
                .width;
            (width, with_context_menu(&tab.id, button))
        };
        let mut buttons = Vec::new();
        let mut measured = Vec::new();
        let widths = self.tabs.iter().enumerate().map(|(index, tab)| {
            let (width, button) = measure(index, tab);
            measured.push(width);
            buttons.push(button);
            width
        });
        let mut prefix = visible_tab_count_with_spacing(widths, available.width, spacing);
        buttons.truncate(prefix);
        self.visible.clear();
        self.visible.extend(0..prefix);
        if let Some(selected) = self.tabs.iter().position(|tab| tab.active).filter(|&i| i >= prefix)
        {
            let (width, button) = measure(selected, &self.tabs[selected]);
            let keep = visible_tab_count_with_spacing(
                measured,
                available.width - width - spacing,
                spacing,
            );
            if keep > 0 {
                prefix = keep;
                buttons.truncate(keep);
                buttons.push(button);
                self.visible.truncate(keep);
                self.visible.push(selected);
            }
        }
        let add = new_tab_button(Message::NewTab);
        buttons.push(if self.overflow_open {
            add
        } else {
            resource_tooltip(add, self.add_label, self.add_shortcut)
        });
        if self.visible.len() < self.tabs.len() {
            let pinned = self.visible.get(prefix).copied();
            let hidden = self
                .tabs
                .iter()
                .enumerate()
                .skip(prefix)
                .filter(move |(i, _)| Some(*i) != pinned)
                .flat_map(|(i, tab)| {
                    if self.project_slot == Some(i) {
                        self.projects.iter()
                    } else {
                        std::slice::from_ref(tab).iter()
                    }
                });
            buttons.push(menu_button(
                hidden,
                self.overflow_open,
                self.overflow_label,
                Menu::TabOverflow,
                tokens,
            ));
        }
        self.content = Row::with_children(buttons)
            .width(Length::Fill)
            .height(Length::Fill)
            .spacing(spacing)
            .align_y(iced::Alignment::Center)
            .into();
        tree.diff_children(std::slice::from_ref(&self.content));
        self.content.as_widget_mut().layout(&mut tree.children[0], renderer, limits)
    }

    fn draw(
        &self,
        tree: &widget::Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let row = self.content.as_widget();
        let state = &tree.children[0];
        let press = &tree.state.downcast_ref::<StripState>().press;
        let preview = press.as_ref().filter(|p| p.dragging).and_then(|p| {
            let point = cursor.position_over(*viewport)?;
            let (from, to) = self.drag_slots(layout, point, &p.id)?;
            Some((from, to, point.x - p.origin.x))
        });
        let Some((from, to, dx)) = preview else {
            return row.draw(state, renderer, theme, style, layout, cursor, viewport);
        };
        let source = layout.child(from).bounds();
        let target = layout.child(to).bounds();
        let step = source.width + self.spacing();
        let accent = theme.extended_palette().primary.base.color;
        let first = self
            .visible
            .iter()
            .position(|&i| is_closable_main_tab(&self.tabs[i].id))
            .unwrap_or(from);
        let last = layout.child(self.visible.len() - 1).bounds();
        let dx = dx.clamp(
            layout.child(first).bounds().x - source.x,
            (last.x + last.width - source.x - source.width).max(0.0),
        );
        renderer.with_layer(layout.bounds(), |renderer| {
            let draw = |renderer: &mut Renderer, bounds: Rectangle, offset| {
                renderer.with_translation(Vector::new(offset, 0.0), |renderer| {
                    row.draw(
                        state,
                        renderer,
                        theme,
                        style,
                        layout,
                        mouse::Cursor::Unavailable,
                        &bounds,
                    );
                });
            };
            for (index, child) in layout.children().enumerate() {
                if index == from {
                    continue;
                }
                let offset = if from < index && index <= to {
                    -step
                } else if to <= index && index < from {
                    step
                } else {
                    0.0
                };
                draw(renderer, child.bounds(), offset);
            }
            let bounds = source + Vector::new(dx, 0.0);
            let drag_bg = self
                .tokens
                .as_ref()
                .map(|tokens| tokens.elevated_bg)
                .unwrap_or_else(|| theme.extended_palette().background.base.color);
            renderer.fill_quad(
                renderer::Quad {
                    bounds,
                    border: iced::Border::default().rounded(7).width(1).color(accent),
                    ..Default::default()
                },
                drag_bg,
            );
            draw(renderer, source, dx);
            if from != to {
                let x = if from < to { target.x + target.width } else { target.x };
                let marker = Rectangle { x: x - 1.0, width: 2.0, ..target };
                renderer.fill_quad(renderer::Quad { bounds: marker, ..Default::default() }, accent);
            }
        });
    }

    fn operate(
        &mut self,
        tree: &mut widget::Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn widget::Operation,
    ) {
        self.content.as_widget_mut().operate(&mut tree.children[0], layout, renderer, operation);
    }

    fn update(
        &mut self,
        tree: &mut widget::Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        let press = &mut tree.state.downcast_mut::<StripState>().press;
        match event {
            Event::Mouse(mouse::Event::CursorMoved { position }) => {
                if let Some(pressed) = press {
                    pressed.dragging |= (position.x - pressed.origin.x).abs() >= DRAG_THRESHOLD;
                    if pressed.dragging {
                        shell.request_redraw();
                        shell.capture_event();
                    }
                }
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                if let Some(pressed) = press.take() {
                    if pressed.dragging {
                        if let Some(point) = cursor.position_over(*viewport)
                            && let Some((from, to)) = self.drag_slots(layout, point, &pressed.id)
                            && from != to
                        {
                            shell.publish(Message::MoveTab(
                                pressed.id,
                                self.tabs[self.visible[to]].id.clone(),
                            ));
                        }
                    } else if cursor.position_over(*viewport).and_then(|p| self.tab_at(layout, p))
                        == Some(pressed.id.as_str())
                    {
                        shell.publish(Message::TabSelected(pressed.id));
                    }
                    shell.request_redraw();
                    shell.capture_event();
                    return;
                }
            }
            Event::Keyboard(keyboard::Event::KeyPressed {
                key: keyboard::Key::Named(keyboard::key::Named::Escape),
                ..
            }) if press.take().is_some() => {
                shell.request_redraw();
                shell.capture_event();
                return;
            }
            Event::Mouse(mouse::Event::ButtonPressed(_) | mouse::Event::CursorLeft)
            | Event::Window(window::Event::Unfocused | window::Event::Resized(_)) => {
                if press.take().is_some() {
                    shell.request_redraw();
                }
            }
            _ => {}
        }
        let hover_cursor = match event {
            _ if press.as_ref().is_some_and(|press| press.dragging) => None,
            Event::Mouse(mouse::Event::CursorLeft) => Some(mouse::Cursor::Unavailable),
            Event::Mouse(mouse::Event::CursorEntered | mouse::Event::CursorMoved { .. })
            | Event::Window(window::Event::RedrawRequested(_)) => Some(cursor),
            _ => None,
        };
        if let Some(cursor) = hover_cursor {
            let hovered_tab_id =
                cursor.position_over(*viewport).and_then(|p| self.tab_at(layout, p));
            if hovered_tab_id != self.hovered_tab_id.as_deref() {
                self.hovered_tab_id = hovered_tab_id.map(str::to_owned);
                shell.publish(Message::TabHovered(self.hovered_tab_id.clone()));
            }
        }
        if (self.overflow_open || self.projects_open)
            && matches!(event, Event::Window(window::Event::Resized(_) | window::Event::Unfocused))
        {
            shell.publish(Message::ToggleMenu(None));
        }
        self.content.as_widget_mut().update(
            &mut tree.children[0],
            event,
            layout,
            cursor,
            renderer,
            clipboard,
            shell,
            viewport,
        );
        if shell.is_event_captured() {
            return;
        }
        let point = match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => cursor.position(),
            Event::Touch(touch::Event::FingerPressed { position, .. }) => Some(*position),
            _ => None,
        };
        if let Some(origin) = point.filter(|p| viewport.contains(*p))
            && let Some(id) = self.tab_at(layout, origin)
        {
            if is_closable_main_tab(id) && matches!(event, Event::Mouse(_)) {
                *press = Some(Press { id: id.into(), origin, dragging: false });
            } else {
                shell.publish(Message::TabSelected(id.into()));
            }
            shell.capture_event();
        } else if let Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) = event
            && let Some(origin) = cursor.position_over(layout.bounds())
            && viewport.contains(origin)
            && let Some(last) = layout.children().last()
            && origin.x >= last.bounds().x + last.bounds().width
        {
            shell.publish(Message::NewTab);
            shell.capture_event();
        }
    }

    fn mouse_interaction(
        &self,
        tree: &widget::Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        if let Some(press) = tree.state.downcast_ref::<StripState>().press.as_ref()
            && press.dragging
        {
            return mouse::Interaction::Grabbing;
        }
        self.content.as_widget().mouse_interaction(
            &tree.children[0],
            layout,
            cursor,
            viewport,
            renderer,
        )
    }

    fn overlay<'a>(
        &'a mut self,
        tree: &'a mut widget::Tree,
        layout: Layout<'a>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'a, Message, Theme, Renderer>> {
        if tree.state.downcast_ref::<StripState>().press.as_ref().is_some_and(|p| p.dragging) {
            return None;
        }
        self.content.as_widget_mut().overlay(
            &mut tree.children[0],
            layout,
            renderer,
            viewport,
            translation,
        )
    }
}

pub(super) fn overflow_menu_card_glass_style(tokens: &ResolvedGlassTokens) -> container::Style {
    glass_container_style(tokens, GlassElevation::Elevated, tokens.radius_md.max(12.0))
}

pub(super) fn overflow_menu_card_style(theme: &Theme) -> container::Style {
    overflow_menu_card_glass_style(&widgets::default_glass_tokens(theme))
}

fn overflow_menu(
    items: impl Iterator<Item = Element<'static, Message>>,
    tokens: Option<&ResolvedGlassTokens>,
) -> Element<'static, Message> {
    let options = column(items).spacing(2);
    let list = scrollable(container(options).padding([0, 7]))
        .direction(scrollable::Direction::Vertical(
            scrollable::Scrollbar::new().width(4).scroller_width(4),
        ))
        .height(Length::Shrink);
    let card = container(list).padding([4, 0]).width(260).max_height(320);
    if let Some(tokens) = tokens {
        let radius = tokens.radius_md.max(12.0);
        let style = overflow_menu_card_glass_style(tokens);
        let styled = card.style(move |_| style);
        let surface: Element<'static, Message> = if tokens.specular_top.a > 0.001 {
            Stack::new()
                .push(styled)
                .push(specular_rim_overlay(tokens, GlassElevation::Elevated, radius))
                .into()
        } else {
            styled.into()
        };
        opaque(surface)
    } else {
        opaque(card.style(overflow_menu_card_style))
    }
}

fn menu_button<'a>(
    hidden: impl Iterator<Item = &'a Tab> + Clone,
    open: bool,
    label: &'static str,
    menu: Menu,
    tokens: Option<&ResolvedGlassTokens>,
) -> Element<'static, Message> {
    let (size, icon_size) = match menu {
        Menu::ProjectTabs => (21.0, 12.0),
        _ => (NEW_TAB_SIZE, 14.0),
    };
    let trigger = button(container(icon_svg(Icon::ChevronDown, icon_size)).center(Length::Fill))
        .on_press(Message::ToggleMenu(Some(menu)))
        .width(size)
        .height(size)
        .padding(0)
        .style(icon_btn_style);
    if !open {
        return resource_tooltip(trigger, label, None);
    }
    let show_checks = hidden.clone().any(|tab| tab.active);
    let align_right = matches!(menu, Menu::TabOverflow);
    let menu = overflow_menu(hidden.map(|tab| overflow_item(tab, show_checks)), tokens);
    BelowOverlay::new(trigger, menu)
        .show(true)
        .gap(4.0)
        .align_right(align_right)
        .on_close(Message::ToggleMenu(None))
        .dismiss_on_escape()
        .into()
}

fn overflow_item(tab: &Tab, show_checks: bool) -> Element<'static, Message> {
    let select = Message::MenuAction(Box::new(Message::TabSelected(tab.id.clone())));
    let close = is_closable_main_tab(&tab.id)
        .then(|| Message::MenuAction(Box::new(Message::TabClosed(tab.id.clone()))));
    let item = tab_overflow::menu_item(
        tab.title.clone(),
        tab.icon.map(|icon| icon.svg(14.0)),
        show_checks.then_some(tab.active),
        select,
        close,
    );
    with_context_menu(&tab.id, item)
}

fn with_context_menu(id: &str, content: Element<'static, Message>) -> Element<'static, Message> {
    if is_closable_main_tab(id) {
        let id = id.to_owned();
        RightClickArea::new(
            content,
            Box::new(move |position| Message::TabContextMenu(Some((id.clone(), position)))),
        )
        .use_global_position()
        .into()
    } else {
        content
    }
}
