use desktop_assets::assets::{self, Icon};
use desktop_ui_controls::overlays::BelowOverlay;
use desktop_ui_controls::right_click_area::RightClickArea;
use desktop_ui_controls::single_line_label::SingleLineLabel;
use desktop_ui_controls::tab_overflow::{self, OVERFLOW_WIDTH};
use desktop_workspace::views::project::layout::work_resources::{
    NEW_TAB_SHORTCUT, NEW_TAB_SIZE, new_tab_button,
};
use iced::advanced::{Clipboard, Layout, Shell, Widget, layout, mouse, overlay, renderer, widget};
use iced::widget::{Row, Space, button, column, container, row, scrollable, svg};
use iced::{
    Element, Event, Length, Point, Rectangle, Renderer, Size, Theme, Vector, window,
};

use super::super::top_bar::{Menu, widgets};
use super::{Message, State, add_button_style, is_closable_main_tab, tab_btn, tab_icon_svg};

const TAB_SPACING: f32 = 3.0;
struct Tab {
    id: String,
    title: String,
    icon: Option<Icon>,
    active: bool,
}

pub(super) struct TabStrip {
    tabs: Vec<Tab>,
    visible: Vec<usize>,
    hovered_tab_id: Option<String>,
    add_label: &'static str,
    add_shortcut: Option<&'static str>,
    overflow_open: bool,
    content: Element<'static, Message>,
}

impl TabStrip {
    pub(super) fn new(app: &State<'_>) -> Self {
        let i18n = desktop_i18n::I18n::new(app.desktop_locale);
        let tabs =
            app.open_tabs
                .iter()
                .filter(|tab| !tab.id.starts_with("find:"))
                .map(|tab| Tab {
                    title: desktop_i18n::other::tab_label(i18n, &tab.id, &tab.title),
                    icon: app
                        .tab_icons
                        .iter()
                        .find_map(|&(id, icon)| (id == tab.id.as_str()).then_some(icon)),
                    active: app.active_tab_id.as_deref() == Some(tab.id.as_str()),
                    id: tab.id.clone(),
                })
                .collect();
        Self {
            tabs,
            visible: Vec::new(),
            hovered_tab_id: app.hovered_tab_id.clone(),
            add_label: i18n.__("新增标签页"),
            // In a project the workspace panel owns the same shortcut.
            add_shortcut: (cfg!(not(target_arch = "wasm32"))
                && (app.screen != super::Screen::Project
                    || app
                        .active_tab_id
                        .as_deref()
                        .and_then(super::parse_work_resource_tab_id)
                        .is_some()))
            .then_some(NEW_TAB_SHORTCUT),
            overflow_open: app.overflow_open,
            content: Space::new().into(),
        }
    }

    fn tab_at(&self, layout: Layout<'_>, point: Point) -> Option<&str> {
        self.visible
            .iter()
            .zip(layout.children())
            .find(|(_, child)| child.bounds().contains(point))
            .map(|(&index, _)| self.tabs[index].id.as_str())
    }


}

pub(super) fn visible_tab_count(widths: impl IntoIterator<Item = f32>, available: f32) -> usize {
    tab_overflow::visible_tab_count(widths, available, TAB_SPACING, Some(NEW_TAB_SIZE))
}

impl Widget<Message, Theme, Renderer> for TabStrip {
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }

    fn diff(&self, _tree: &mut widget::Tree) {
        // The row is reconciled after its visible prefix is known during layout.
    }

    fn layout(
        &mut self,
        tree: &mut widget::Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let available = limits.max();
        let measurement_limits =
            layout::Limits::new(Size::ZERO, Size::new(f32::INFINITY, available.height));
        let measure = |tab: &Tab| {
            let mut button = tab_btn(
                tab.id.clone(),
                tab.title.clone(),
                tab.icon,
                tab.active,
                self.hovered_tab_id.as_deref() == Some(tab.id.as_str()),
                Message::TabSelected(tab.id.clone()),
            );
            // Measure before the row can compress a label to fit the remaining space.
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
        let widths = self.tabs.iter().map(|tab| {
            let (width, button) = measure(tab);
            measured.push(width);
            buttons.push(button);
            width
        });
        let mut prefix = visible_tab_count(widths, available.width);
        buttons.truncate(prefix);
        self.visible.clear();
        self.visible.extend(0..prefix);
        // Keep Home and the selected tab visible without changing the saved or drag order.
        if let Some(selected) = self.tabs.iter().position(|tab| tab.active).filter(|&i| i >= prefix)
        {
            let (width, button) = measure(&self.tabs[selected]);
            let keep = visible_tab_count(measured, available.width - width - TAB_SPACING);
            if keep > 0 {
                prefix = keep;
                buttons.truncate(keep);
                buttons.push(button);
                self.visible.truncate(keep);
                self.visible.push(selected);
            }
        }
        buttons.push(new_tab_button(self.add_label, self.add_shortcut, Message::NewTab));
        if self.visible.len() < self.tabs.len() {
            let pinned = self.visible.get(prefix).copied();
            let hidden = self
                .tabs
                .iter()
                .enumerate()
                .skip(prefix)
                .filter_map(|(i, tab)| (Some(i) != pinned).then_some(tab));
            buttons.push(overflow_button(hidden, self.overflow_open));
        }
        self.content = Row::with_children(buttons)
            .width(Length::Fill)
            .height(Length::Fill)
            .spacing(TAB_SPACING)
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
        self.content.as_widget().draw(
            &tree.children[0],
            renderer,
            theme,
            style,
            layout,
            cursor,
            viewport,
        );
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
        // Resolve one hover target for the row, including when it relayouts under a still cursor.
        let hover_cursor = match event {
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
        if self.overflow_open
            && matches!(
                event,
                Event::Window(window::Event::Resized(_) | window::Event::Unfocused)
            )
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
    }

    fn mouse_interaction(
        &self,
        tree: &widget::Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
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
        self.content.as_widget_mut().overlay(
            &mut tree.children[0],
            layout,
            renderer,
            viewport,
            translation,
        )
    }
}

fn icon_button(
    icon: Icon,
    width: f32,
    action: Message,
    highlighted: bool,
) -> button::Button<'static, Message> {
    button(
        container(
            svg(assets::get_icon(icon))
                .width(14)
                .height(14)
                .style(|theme: &Theme, _| svg::Style { color: Some(theme.palette().text) }),
        )
        .center(Length::Fill),
    )
    .on_press(action)
    .style(move |theme, status| {
        let mut style = add_button_style(theme, status);
        if highlighted && style.background.is_none() {
            style.background = Some(theme.palette().text.scale_alpha(0.12).into());
        }
        style
    })
    .padding(0)
    .width(width)
    .height(22)
}

fn overflow_button<'a>(
    hidden: impl Iterator<Item = &'a Tab> + Clone,
    open: bool,
) -> Element<'static, Message> {
    let trigger = icon_button(
        Icon::ChevronDown,
        OVERFLOW_WIDTH,
        Message::ToggleMenu(Some(Menu::TabOverflow)),
        open || hidden.clone().any(|tab| tab.active),
    );
    if !open {
        return trigger.into();
    }
    let items = column(hidden.map(overflow_item)).spacing(2);
    let menu = container(
        scrollable(container(items).padding([0, 7]))
            .direction(scrollable::Direction::Vertical(
                scrollable::Scrollbar::new().width(4).scroller_width(4),
            ))
            .height(Length::Shrink),
    )
    .padding([4, 0])
    .width(Length::Fixed(260.0))
    .max_height(320)
    .style(widgets::menu_container_style);
    BelowOverlay::new(trigger, menu)
        .show(true)
        .gap(4.0)
        .align_right(true)
        .on_close(Message::ToggleMenu(None))
        .dismiss_on_escape()
        .into()
}

fn overflow_item(tab: &Tab) -> Element<'static, Message> {
    let mark: Element<'static, Message> = if tab.active {
        widgets::icon_svg(Icon::Check).style(|theme, _| widgets::icon_svg_style(theme, true)).into()
    } else {
        Space::new().width(14).into()
    };
    let select = button(
        row![mark, tab.icon.map(tab_icon_svg), SingleLineLabel::new(tab.title.clone(), 13.0)]
            .spacing(6)
            .align_y(iced::Alignment::Center),
    )
    .on_press(Message::MenuAction(Box::new(Message::TabSelected(tab.id.clone()))))
    .style(|theme, status| widgets::menu_item_button_style(theme, status, true))
    .width(Length::Fill)
    .padding([5, 6]);
    let mut item = row![select].spacing(2).align_y(iced::Alignment::Center);
    if tab.id != "home" {
        item = item.push(icon_button(
            Icon::X,
            22.0,
            Message::MenuAction(Box::new(Message::TabClosed(tab.id.clone()))),
            false,
        ));
    }
    with_context_menu(&tab.id, item.into())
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
