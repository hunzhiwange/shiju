//! 设置选择框：值由调用方拥有，控件管理焦点和悬浮菜单。

#[cfg(test)]
mod alignment_tests;
mod label;
mod menu;
mod option;
mod styles;
#[cfg(test)]
mod tests;

pub use label::Label as SettingsSelectLabel;
pub use styles::{card as menu_card_style, option as menu_option_style};

use super::utils::SETTINGS_CONTROL_HEIGHT;
use super::utils::SETTINGS_CONTROL_TEXT_SIZE;
use super::icons::icon_svg;
use desktop_assets::assets::Icon;
use iced::advanced::widget::operation::focusable::Focusable;
use iced::advanced::{Clipboard, Layout, Shell, Widget, layout, mouse, overlay, renderer, widget};
use iced::keyboard::{Event as KeyEvent, Key, key::Named};
use iced::widget::{Space, button, container, row, text, tooltip};
use iced::{Alignment, Element, Event, Length, Rectangle, Renderer, Size, Theme, Vector};
use std::rc::Rc;

/// Keep project paths as values and use project names when they uniquely identify an option.
pub fn settings_project_select<'a, 'name, Message: Clone + 'a>(
    paths: Vec<String>,
    selected: Option<String>,
    project_name: impl Fn(&str) -> Option<&'name str>,
    on_selected: impl Fn(String) -> Message + 'a,
) -> SettingsSelect<'a, String, Message> {
    let picker = settings_select(paths.iter().cloned(), selected, on_selected);
    picker.format_labels(|path| match project_name(path) {
        Some(name) if paths.iter().filter(|path| project_name(path) == Some(name)).count() == 1 => {
            name.to_owned()
        }
        _ => path.clone(),
    })
}

/// 选项的相等性表示同一个值，显示标签不参与消息转换。
pub fn settings_select<'a, Message: Clone + 'a, T: Clone + PartialEq + ToString + 'static>(
    options: impl IntoIterator<Item = T>,
    selected: Option<T>,
    on_selected: impl Fn(T) -> Message + 'a,
) -> SettingsSelect<'a, T, Message> {
    let options: Rc<[T]> = options.into_iter().collect();
    let selected_index =
        selected.as_ref().and_then(|value| options.iter().position(|v| v == value));
    let labels = options.iter().map(ToString::to_string).collect();
    let label = selected.as_ref().map(ToString::to_string);
    let enabled = !options.is_empty();
    let trigger = trigger(label.clone().unwrap_or_default(), label.is_none(), enabled, None, None, false);
    let values = Rc::clone(&options);
    SettingsSelect {
        trigger,
        trigger_tooltip: None,
        options,
        labels,
        label,
        placeholder: String::new(),
        selected: selected_index,
        selected_value: selected,
        enabled,
        on_selected: Box::new(move |index| on_selected(values[index].clone())),
        on_option_close: None,
        on_open: None,
        width: Length::Fixed(280.0),
        toolbar_icon: None,
        icon_only: false,
        trigger_height: None,
        menu_min_width: None,
        menu_layout: menu::MenuLayout::STANDARD,
        open_on_right_click: false,
        align_menu_right: false,
        option_tooltips: OptionTooltips::None,
    }
}

enum OptionTooltips {
    None,
    Labels,
    Custom(Vec<String>),
}

pub struct SettingsSelect<'a, T, Message> {
    trigger: Element<'static, ()>,
    trigger_tooltip: Option<Element<'a, Message>>,
    options: Rc<[T]>,
    labels: Vec<String>,
    label: Option<String>,
    placeholder: String,
    selected: Option<usize>,
    selected_value: Option<T>,
    enabled: bool,
    on_selected: Box<dyn Fn(usize) -> Message + 'a>,
    on_option_close: Option<Box<dyn Fn(usize) -> Message + 'a>>,
    on_open: Option<(String, Message)>,
    width: Length,
    toolbar_icon: Option<Icon>,
    icon_only: bool,
    trigger_height: Option<f32>,
    menu_min_width: Option<f32>,
    menu_layout: menu::MenuLayout,
    open_on_right_click: bool,
    align_menu_right: bool,
    option_tooltips: OptionTooltips,
}

impl<'a, T, Message> SettingsSelect<'a, T, Message> {
    /// Add a close button to each option without selecting it first.
    pub fn on_option_close(mut self, close: impl Fn(&T) -> Message + 'a) -> Self
    where
        T: 'a,
    {
        let options = Rc::clone(&self.options);
        self.on_option_close = Some(Box::new(move |index| close(&options[index])));
        self
    }

    /// Format visible options without changing their stable values or selection events.
    pub fn format_labels(mut self, label: impl Fn(&T) -> String) -> Self {
        self.labels = self.options.iter().map(&label).collect();
        self.label = self.selected_value.as_ref().map(label);
        self.rebuild_trigger();
        self
    }

    /// Customize the selected value shown on the trigger without changing menu labels.
    pub fn trigger_label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self.rebuild_trigger();
        self
    }

    pub fn width(mut self, width: impl Into<Length>) -> Self {
        self.width = width.into();
        self
    }

    /// Set the trigger height without changing the menu row size.
    pub fn height(mut self, height: f32) -> Self {
        self.trigger_height = Some(height);
        self.rebuild_trigger();
        self
    }

    /// Use taller options and allow the menu to extend beyond its scroll area.
    pub fn roomy_menu(mut self, roomy: bool) -> Self {
        self.menu_layout = if roomy { menu::MenuLayout::ROOMY } else { menu::MenuLayout::STANDARD };
        self
    }

    /// Use tight tab rows and position the menu within the window.
    pub fn compact_tab_menu(mut self) -> Self {
        self.menu_layout = menu::MenuLayout::COMPACT_TAB;
        self
    }

    /// An icon and a compact, borderless trigger for inline toolbar filters.
    pub fn toolbar_icon(mut self, icon: Icon) -> Self {
        self.toolbar_icon = Some(icon);
        self.rebuild_trigger();
        self
    }

    /// Use an icon-only trigger while preserving room for the menu's action labels.
    pub fn menu_icon(mut self, icon: Icon, menu_min_width: f32) -> Self {
        self.toolbar_icon = Some(icon);
        self.icon_only = true;
        self.menu_min_width = Some(menu_min_width);
        self.rebuild_trigger();
        self
    }

    /// Show a hint on the trigger only while the menu is closed.
    pub fn trigger_tooltip(mut self, label: &'a str, position: tooltip::Position) -> Self
    where
        Message: Clone + 'a,
    {
        // Use the trigger's bounds for the hint without wrapping the menu overlay.
        self.trigger_tooltip = Some(
            tooltip(Space::new(), text(label).size(12), position)
                .gap(6)
                .padding(7)
                .style(crate::tooltip::tooltip_dark_style)
                .into(),
        );
        self
    }

    /// Set the menu's minimum width independently of the trigger, subject to viewport space.
    pub fn menu_min_width(mut self, width: f32) -> Self {
        self.menu_min_width = Some(width);
        self
    }

    /// Allow a right click on the trigger to open the menu.
    pub fn open_on_right_click(mut self) -> Self {
        self.open_on_right_click = true;
        self
    }

    /// Align the menu's right edge with the trigger when viewport space permits.
    pub fn align_menu_right(mut self) -> Self {
        self.align_menu_right = true;
        self
    }

    /// Show each option's full label when hovered.
    pub fn option_tooltips(mut self) -> Self {
        self.option_tooltips = OptionTooltips::Labels;
        self
    }

    /// Show custom text when an option is hovered.
    pub fn format_option_tooltips(mut self, tooltip: impl Fn(&T) -> String) -> Self {
        self.option_tooltips = OptionTooltips::Custom(self.options.iter().map(tooltip).collect());
        self
    }

    /// Only shown when no value is supplied. An unavailable saved value stays visible.
    pub fn placeholder(mut self, placeholder: impl Into<String>) -> Self {
        self.placeholder = placeholder.into();
        self.rebuild_trigger();
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.enabled = !disabled && !self.options.is_empty();
        self.rebuild_trigger();
        self
    }

    /// Reloads options when opened. The menu stays open as results arrive for the same key.
    pub fn reload_on_open(mut self, key: String, message: Message) -> Self {
        self.on_open = Some((key, message));
        self
    }

    fn rebuild_trigger(&mut self) {
        let label = self.label.as_ref().unwrap_or(&self.placeholder);
        self.trigger = trigger(
            label.clone(), self.label.is_none(), self.enabled, self.toolbar_icon, self.trigger_height, self.icon_only,
        );
    }
}

fn trigger(
    value: String,
    placeholder: bool,
    enabled: bool,
    toolbar_icon: Option<Icon>,
    trigger_height: Option<f32>,
    icon_only: bool,
) -> Element<'static, ()> {
    if let Some(icon) = toolbar_icon.filter(|_| icon_only) {
        let content = container(icon_svg(icon, 14.0).style(styles::icon))
            .center_x(Length::Fill)
            .center_y(Length::Fill);
        return button(content)
            .on_press_maybe(enabled.then_some(()))
            .padding(0)
            .width(Length::Fill)
            .height(trigger_height.unwrap_or(30.0))
            .style(super::icons::icon_btn_style)
            .into();
    }

    let mut content = row![];
    if let Some(icon) = toolbar_icon {
        content = content.push(icon_svg(icon, 14.0).style(styles::icon));
    }
    content = content.push(label::Label::new(value))
        .push(icon_svg(Icon::ChevronDown, 12.0).style(move |theme, status| {
            if enabled {
                styles::icon(theme, status)
            } else {
                iced::widget::svg::Style { color: Some(styles::label(theme, false, false)) }
            }
        }));
    let content = content.spacing(if toolbar_icon.is_some() { 6 } else { 12 })
        .height(Length::Fill)
        .align_y(Alignment::Center);
    let custom_height = trigger_height.or(toolbar_icon.map(|_| 30.0));
    let vertical_padding = if custom_height.is_some() { 0.0 } else { 9.0 };
    let horizontal_padding = if toolbar_icon.is_some() { 8.0 } else { 12.0 };
    button(content)
        .on_press_maybe(enabled.then_some(()))
        .padding([vertical_padding, horizontal_padding])
        .width(Length::Fill)
        .height(custom_height.unwrap_or(SETTINGS_CONTROL_HEIGHT))
        .style(move |theme: &Theme, _| button::Style {
            text_color: styles::label(theme, placeholder, enabled),
            ..Default::default()
        })
        .into()
}

#[derive(Default)]
struct MenuState {
    open: bool,
    keyboard_option: Option<usize>,
    scroll_to_option: bool,
}

struct State<T> {
    menu: MenuState,
    focused: bool,
    options: Rc<[T]>,
    selected: Option<usize>,
    reload_key: Option<String>,
}

impl<T> Focusable for State<T> {
    fn is_focused(&self) -> bool {
        self.focused
    }

    fn focus(&mut self) {
        self.focused = true;
    }

    fn unfocus(&mut self) {
        self.focused = false;
        self.menu.open = false;
    }
}

impl<T: PartialEq + 'static, Message: Clone> Widget<Message, Theme, Renderer> for SettingsSelect<'_, T, Message> {
    fn tag(&self) -> widget::tree::Tag {
        widget::tree::Tag::of::<State<T>>()
    }

    fn state(&self) -> widget::tree::State {
        widget::tree::State::new(State {
            menu: MenuState::default(),
            focused: false,
            options: Rc::clone(&self.options),
            selected: self.selected,
            reload_key: self.on_open.as_ref().map(|(key, _)| key.clone()),
        })
    }

    fn children(&self) -> Vec<widget::Tree> {
        vec![widget::Tree::new(self.trigger.as_widget()), widget::Tree::empty()]
    }

    fn diff(&self, tree: &mut widget::Tree) {
        let state = tree.state.downcast_mut::<State<T>>();
        let reload_key = self.on_open.as_ref().map(|(key, _)| key);
        let same_source = state.reload_key.as_ref() == reload_key;
        if !same_source
            || state.options != self.options
            || state.selected != self.selected
            || !self.enabled
        {
            // An in-flight press or keyboard index must never select a newly supplied value.
            let keep_open = self.enabled && same_source && reload_key.is_some() && state.menu.open;
            state.menu = MenuState { open: keep_open, ..MenuState::default() };
            state.options = Rc::clone(&self.options);
            state.selected = self.selected;
            state.reload_key = reload_key.cloned();
            tree.children[0] = widget::Tree::new(self.trigger.as_widget());
            tree.children[1] = widget::Tree::empty();
        } else {
            tree.children[0].diff(self.trigger.as_widget());
        }
        if !self.enabled || !same_source {
            state.unfocus();
        }
    }

    fn size(&self) -> Size<Length> {
        Size::new(self.width, Length::Shrink)
    }

    fn layout(
        &mut self,
        tree: &mut widget::Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        self.trigger.as_widget_mut().layout(
            &mut tree.children[0],
            renderer,
            &limits.width(self.width),
        )
    }

    fn operate(
        &mut self,
        tree: &mut widget::Tree,
        layout: Layout<'_>,
        _renderer: &Renderer,
        operation: &mut dyn widget::Operation,
    ) {
        if self.enabled {
            operation.focusable(None, layout.bounds(), tree.state.downcast_mut::<State<T>>());
        }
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
        let state = tree.state.downcast_mut::<State<T>>();
        let cursor = if cursor.is_over(*viewport) { cursor } else { mouse::Cursor::Unavailable };
        if !state.menu.open
            && let Some(hint) = &mut self.trigger_tooltip
        {
            // The hint and menu share the second child. Opening the menu resets it.
            let hint_tree = &mut tree.children[1];
            if hint_tree.tag != hint.as_widget().tag() {
                *hint_tree = widget::Tree::new(hint.as_widget());
            }
            hint.as_widget_mut()
                .update(hint_tree, event, layout, cursor, renderer, clipboard, shell, viewport);
        }
        let redraw_trigger = self.icon_only
            && matches!(event, Event::Window(iced::window::Event::RedrawRequested(_)));
        if !self.enabled || (state.menu.open && !redraw_trigger) {
            return;
        }

        let pointer_over = cursor.is_over(layout.bounds());
        let right_click = self.open_on_right_click
            && pointer_over
            && matches!(event, Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right)));
        if right_click
            || matches!(
                event,
                Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))
                    | Event::Touch(iced::touch::Event::FingerPressed { .. })
            )
        {
            let focused = pointer_over && !shell.is_event_captured();
            if state.focused != focused {
                state.focused = focused;
                shell.request_redraw();
            }
        } else if matches!(event, Event::Window(iced::window::Event::Unfocused)) && state.focused {
            state.unfocus();
            shell.request_redraw();
        }

        if shell.is_event_captured() {
            return;
        }
        let mut messages = Vec::new();
        let mut local = Shell::new(&mut messages);
        self.trigger.as_widget_mut().update(
            &mut tree.children[0],
            event,
            layout,
            cursor,
            renderer,
            clipboard,
            &mut local,
            viewport,
        );
        forward_shell(&local, shell);

        let keyboard_start = match event {
            Event::Keyboard(KeyEvent::KeyPressed { key, modifiers, repeat: false, .. })
                if state.focused && modifiers.is_empty() =>
            {
                match key {
                    Key::Named(Named::Enter | Named::Space | Named::ArrowDown) => {
                        self.selected.or(Some(0))
                    }
                    Key::Named(Named::ArrowUp) => self.selected.or(Some(self.options.len() - 1)),
                    _ => None,
                }
            }
            _ => None,
        };
        if right_click || !messages.is_empty() || keyboard_start.is_some() {
            state.menu = MenuState {
                open: true,
                keyboard_option: keyboard_start.or(self.selected),
                scroll_to_option: true,
            };
            // Discard an unfinished press and scroll offset from the previous menu.
            tree.children[1] = widget::Tree::empty();
            if let Some((_, message)) = &self.on_open {
                shell.publish(message.clone());
            }
            shell.capture_event();
            shell.invalidate_layout();
            shell.request_redraw();
        }
    }

    fn draw(
        &self,
        tree: &widget::Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        defaults: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        use iced::advanced::Renderer as _;
        let state = tree.state.downcast_ref::<State<T>>();
        let hovered = cursor.is_over(layout.bounds()) && cursor.is_over(*viewport);
        if !self.icon_only {
            let (border, background) = if self.toolbar_icon.is_some() {
                styles::toolbar_trigger(theme, self.enabled, state.menu.open, state.focused, hovered)
            } else {
                let style = styles::trigger(theme, self.enabled, state.menu.open, state.focused, hovered);
                (style.border, style.background)
            };
            renderer.fill_quad(
                renderer::Quad { bounds: layout.bounds(), border, ..Default::default() },
                background,
            );
        }
        self.trigger.as_widget().draw(
            &tree.children[0],
            renderer,
            theme,
            defaults,
            layout,
            cursor,
            viewport,
        );
    }

    fn mouse_interaction(
        &self,
        tree: &widget::Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        self.trigger.as_widget().mouse_interaction(
            &tree.children[0],
            layout,
            cursor,
            viewport,
            renderer,
        )
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut widget::Tree,
        layout: Layout<'b>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, Theme, Renderer>> {
        let state = tree.state.downcast_mut::<State<T>>();
        if !state.menu.open {
            let hint = self.trigger_tooltip.as_mut()?;
            let hint_tree = &mut tree.children[1];
            hint_tree.diff(hint.as_widget());
            return hint.as_widget_mut().overlay(
                hint_tree,
                layout,
                renderer,
                viewport,
                translation,
            );
        }
        let anchor = layout.bounds() + translation;
        if self.menu_layout.within_window && anchor.intersection(viewport).is_none() {
            state.menu.open = false;
            return None;
        }
        let option_tooltips = match &self.option_tooltips {
            OptionTooltips::None => None,
            OptionTooltips::Labels => Some(self.labels.as_slice()),
            OptionTooltips::Custom(tooltips) => Some(tooltips.as_slice()),
        };
        let content = menu::content(
            &self.labels,
            self.selected,
            state.menu.keyboard_option,
            self.menu_layout,
            option_tooltips,
            self.on_selected.as_ref(),
            self.on_option_close.as_deref(),
        );
        tree.children[1].diff(content.as_widget());
        Some(overlay::Element::new(Box::new(menu::SelectMenu {
            content,
            tree: &mut tree.children[1],
            state: &mut state.menu,
            focused: &mut state.focused,
            anchor,
            min_width: self.menu_min_width.unwrap_or_default(),
            viewport: *viewport,
            on_selected: self.on_selected.as_ref(),
            option_count: self.labels.len(),
            menu_layout: self.menu_layout,
            align_right: self.align_menu_right,
        })))
    }
}

impl<'a, Message: Clone + 'a, T: PartialEq + 'static> From<SettingsSelect<'a, T, Message>> for Element<'a, Message> {
    fn from(select: SettingsSelect<'a, T, Message>) -> Self {
        Element::new(select)
    }
}

fn forward_shell<Message>(local: &Shell<'_, impl Sized>, shell: &mut Shell<'_, Message>) {
    shell.request_redraw_at(local.redraw_request());
    if local.is_event_captured() {
        shell.capture_event();
    }
    if local.is_layout_invalid() {
        shell.invalidate_layout();
    }
    if local.are_widgets_invalid() {
        shell.invalidate_widgets();
    }
}
#[cfg(test)]
#[derive(Clone, Debug, PartialEq)]
pub enum Message { None, GatewayHealthTick, Settings(SettingsMessage) }
#[cfg(test)]
#[derive(Clone, Debug, PartialEq)]
pub enum SettingsMessage { General(GeneralSettingsMessage) }
#[cfg(test)]
#[derive(Clone, Debug, PartialEq)]
pub enum GeneralSettingsMessage { TimezoneSelected(String) }
