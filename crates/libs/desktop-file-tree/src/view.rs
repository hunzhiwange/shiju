use std::cell::RefCell;
use std::rc::Rc;

use iced::advanced::{Clipboard, Layout, Shell, Widget, layout, mouse, overlay, renderer, widget};
use iced::widget::scrollable::{Direction, Scrollbar, Viewport};
use iced::widget::tooltip::{Position as TooltipPosition, Tooltip};
use iced::widget::{
    Scrollable, button, column, container, responsive, row, scrollable, stack, text,
};
use iced::{Background, Color, Element, Event, Length, Padding, Rectangle, Size, Theme, Vector};

use crate::model::{
    DEFAULT_VIRTUAL_VIEWPORT_HEIGHT, FileTreeViewport, TREE_ROW_HEIGHT, VirtualRowRange,
    VisibleTreeList, VisibleTreeRowKind, compute_virtual_row_range,
};
use crate::widgets::RightClickArea;
use crate::{FileTreeView, Message, message};
use crate::{find_results, icons, tree_list};
use desktop_assets::assets::Icon;
use desktop_ui_controls::single_line_label::SingleLineLabel;
use desktop_ui_controls::status_animation::spinner_frame;
use desktop_ui_controls::system_settings_common::{
    SETTINGS_CONTROL_PADDING, SETTINGS_CONTROL_TEXT_SIZE, icon_btn, settings_text_input,
};
use desktop_ui_controls::tooltip::tooltip_dark_style;

const FILE_MANAGER_MODE_ICON_SIZE: f32 = 12.0;
const FILE_MANAGER_REFRESH_BUTTON_SIZE: f32 = 24.0;
pub(crate) const FILE_MANAGER_SEARCH_ICON_SIZE: f32 = 14.0;
const FILE_MANAGER_SEARCH_BUTTON_SIZE: f32 = 28.0;
pub(crate) const FILE_MANAGER_SEARCH_TAB_WIDTH: f32 = 36.0;
pub(crate) const FILE_MANAGER_MODE_BAR_HEIGHT: f32 = 30.0;

#[derive(Clone, Copy, Default)]
pub struct VirtualFileTreeOptions<'a> {
    pub visible_rows: Option<&'a VisibleTreeList>,
    /// Initial scroll position when the widget is mounted.
    pub viewport: FileTreeViewport,
}

struct MinFillWidth<'a, Message> {
    content: Element<'a, Message>,
    min_width: f32,
}

impl<'a, Message> MinFillWidth<'a, Message> {
    fn new(content: Element<'a, Message>, min_width: f32) -> Self {
        Self { content, min_width: min_width.max(0.0) }
    }
}

impl<'a, Message> Widget<Message, Theme, iced::Renderer> for MinFillWidth<'a, Message> {
    fn children(&self) -> Vec<widget::Tree> {
        vec![widget::Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut widget::Tree) {
        tree.diff_children(&[&self.content]);
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, self.content.as_widget().size().height)
    }

    fn layout(
        &mut self,
        tree: &mut widget::Tree,
        renderer: &iced::Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let available =
            if limits.max().width.is_finite() { limits.max().width } else { limits.min().width };
        let target_width = available.max(self.min_width);
        let child_limits = layout::Limits::new(
            Size::new(target_width, 0.0),
            Size::new(target_width, limits.max().height),
        );
        self.content.as_widget_mut().layout(&mut tree.children[0], renderer, &child_limits)
    }

    fn operate(
        &mut self,
        tree: &mut widget::Tree,
        layout: Layout<'_>,
        renderer: &iced::Renderer,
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
        renderer: &iced::Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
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
        renderer: &iced::Renderer,
    ) -> mouse::Interaction {
        self.content.as_widget().mouse_interaction(
            &tree.children[0],
            layout,
            cursor,
            viewport,
            renderer,
        )
    }

    fn draw(
        &self,
        tree: &widget::Tree,
        renderer: &mut iced::Renderer,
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

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut widget::Tree,
        layout: Layout<'b>,
        renderer: &iced::Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, Theme, iced::Renderer>> {
        self.content.as_widget_mut().overlay(
            &mut tree.children[0],
            layout,
            renderer,
            viewport,
            translation,
        )
    }
}

pub fn view(app: FileTreeView<'_>) -> Element<'_, Message> {
    view_virtualized(app, VirtualFileTreeOptions::default(), None)
}

pub fn view_virtualized<'a>(
    app: FileTreeView<'a>,
    options: VirtualFileTreeOptions<'a>,
    on_scroll: Option<Box<dyn Fn(Viewport) -> Message + 'a>>,
) -> Element<'a, Message> {
    if app.project_path.is_none() {
        column![text(desktop_i18n::I18n::new(app.desktop_locale).__("未打开项目"))].into()
    } else {
        scroll_file_rows(app, None, true, options, on_scroll)
    }
}

enum PrecomputedTreeRows<'a> {
    Borrowed(&'a VisibleTreeList),
    Owned(VisibleTreeList),
    EmptyChanges,
}

impl PrecomputedTreeRows<'_> {
    fn list(&self) -> Option<&VisibleTreeList> {
        match self {
            Self::Borrowed(list) => Some(list),
            Self::Owned(list) => Some(list),
            Self::EmptyChanges => None,
        }
    }

    fn row_count(&self) -> usize {
        self.list().map_or(0, |list| list.rows.len())
    }

    fn max_estimated_width(&self) -> f32 {
        self.list().map_or(0.0, |list| list.max_estimated_width)
    }

    fn can_measure_uniform_rows(&self, is_changes: bool) -> bool {
        match self.list() {
            None => false,
            Some(list) if list.rows.is_empty() => false,
            Some(list) => is_changes || list.has_tree_entries,
        }
    }
}

#[derive(Default)]
struct ScrollProbe {
    restore_y: Option<f32>,
    viewport_bounds: Option<Rectangle>,
    content_bounds: Option<Rectangle>,
    translation_y: Option<f32>,
}

impl widget::Operation for ScrollProbe {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn widget::Operation)) {
        if self.translation_y.is_none() {
            operate(self);
        }
    }

    fn scrollable(
        &mut self,
        _id: Option<&widget::Id>,
        bounds: Rectangle,
        content: Rectangle,
        translation: Vector,
        state: &mut dyn widget::operation::Scrollable,
    ) {
        if self.translation_y.is_none() {
            self.viewport_bounds = Some(bounds);
            self.content_bounds = Some(content);
            self.translation_y = Some(if let Some(y) = self.restore_y {
                state.scroll_to(scrollable::AbsoluteOffset { x: None, y: Some(y) });
                y.min((content.height - bounds.height).max(0.0))
            } else {
                translation.y
            });
        }
    }
}

struct VirtualScrollState {
    initialized: bool,
    scroll_offset_y: f32,
    viewport_height: f32,
    row_height: f32,
    mounted_range: Option<(usize, usize)>,
}

impl Default for VirtualScrollState {
    fn default() -> Self {
        Self {
            initialized: false,
            scroll_offset_y: 0.0,
            viewport_height: 0.0,
            row_height: TREE_ROW_HEIGHT,
            mounted_range: None,
        }
    }
}

struct VirtualScrollArea<'a> {
    app: FileTreeView<'a>,
    is_changes: bool,
    drag_targets: bool,
    options: VirtualFileTreeOptions<'a>,
    rows: PrecomputedTreeRows<'a>,
    on_scroll: Option<Rc<dyn Fn(Viewport) -> Message + 'a>>,
    built: RefCell<Option<Element<'a, Message>>>,
}

impl<'a> VirtualScrollArea<'a> {
    // Both axes overlay the content. Leave 4px for each bar and 3px of clearance.
    const GUTTER: f32 = 7.0;

    fn new(
        app: FileTreeView<'a>,
        changes: Option<&'a [String]>,
        drag_targets: bool,
        options: VirtualFileTreeOptions<'a>,
        on_scroll: Option<Box<dyn Fn(Viewport) -> Message + 'a>>,
    ) -> Self {
        let rows = match (changes, options.visible_rows) {
            (Some(files), _) if files.is_empty() => PrecomputedTreeRows::EmptyChanges,
            (_, Some(list)) => PrecomputedTreeRows::Borrowed(list),
            (Some(files), None) => {
                PrecomputedTreeRows::Owned(tree_list::build_visible_changes_list(app, files))
            }
            (None, None) => PrecomputedTreeRows::Owned(tree_list::build_visible_file_tree(app)),
        };
        Self {
            app,
            is_changes: changes.is_some(),
            drag_targets,
            options,
            rows,
            on_scroll: on_scroll.map(Rc::from),
            built: RefCell::new(None),
        }
    }

    fn build_scrollable(
        &self,
        viewport: FileTreeViewport,
        row_height: f32,
        viewport_width: f32,
    ) -> (Element<'a, Message>, VirtualRowRange) {
        let (rows, range) = if self.is_changes {
            match self.rows.list() {
                None => tree_list::build_virtual_changes_rows_with_height(
                    self.app,
                    true,
                    &VisibleTreeList::default(),
                    viewport,
                    row_height,
                ),
                Some(visible) => tree_list::build_virtual_changes_rows_with_height(
                    self.app, false, visible, viewport, row_height,
                ),
            }
        } else {
            let visible = self.rows.list().expect("file tree rows precomputed");
            tree_list::build_virtual_file_tree_rows_with_height(
                self.app, visible, viewport, row_height,
            )
        };
        let padded = container(rows)
            .width(Length::Fill)
            .padding(Padding::ZERO.left(Self::GUTTER).right(Self::GUTTER).bottom(Self::GUTTER));
        let min_width = self.rows.max_estimated_width().ceil() + 2.0 * Self::GUTTER;
        let content =
            Element::new(MinFillWidth::new(padded.into(), min_width.max(viewport_width)));
        let bar = || Scrollbar::new().width(4).scroller_width(4);
        let mut scroll = scrollable(content)
            .direction(Direction::Both { vertical: bar(), horizontal: bar() })
            .width(Length::Fill)
            .height(Length::Fill);
        if let Some(root) = self.app.project_path.as_deref() {
            scroll = scroll.id(crate::reveal::scroll_id(root));
        }
        if let Some(on_scroll) = &self.on_scroll {
            let on_scroll = Rc::clone(on_scroll);
            scroll = scroll.on_scroll(move |viewport| on_scroll(viewport));
        }
        (scroll_surface(scroll, self.drag_targets), range)
    }
}

impl<'a> Widget<Message, Theme, iced::Renderer> for VirtualScrollArea<'a> {
    fn tag(&self) -> widget::tree::Tag {
        widget::tree::Tag::of::<VirtualScrollState>()
    }

    fn state(&self) -> widget::tree::State {
        widget::tree::State::new(VirtualScrollState::default())
    }

    fn children(&self) -> Vec<widget::Tree> {
        vec![widget::Tree::empty()]
    }

    fn diff(&self, tree: &mut widget::Tree) {
        if tree.children.is_empty() {
            tree.children.push(widget::Tree::empty());
        } else {
            tree.children.truncate(1);
        }
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }

    fn layout(
        &mut self,
        tree: &mut widget::Tree,
        renderer: &iced::Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        if tree.children.is_empty() {
            tree.children.push(widget::Tree::empty());
        }
        let state = tree.state.downcast_mut::<VirtualScrollState>();
        let restore_y = (!state.initialized && self.options.viewport.scroll_offset_y > 0.0)
            .then_some(self.options.viewport.scroll_offset_y);
        if let Some(y) = restore_y {
            state.scroll_offset_y = y;
        }
        state.initialized = true;

        let viewport_height = if limits.max().height.is_finite() && limits.max().height > 0.0 {
            limits.max().height
        } else if state.viewport_height > 0.0 {
            state.viewport_height
        } else if self.options.viewport.viewport_height > 0.0 {
            self.options.viewport.viewport_height
        } else {
            DEFAULT_VIRTUAL_VIEWPORT_HEIGHT
        };

        // 双向滚动容器会放开内容宽度限制，先保留侧栏的实际可用宽度。
        let viewport_width =
            if limits.max().width.is_finite() { limits.max().width } else { limits.min().width };
        let (mut element, mut range) = self.build_scrollable(
            FileTreeViewport {
                scroll_offset_y: state.scroll_offset_y,
                viewport_height,
                overscan: self.options.viewport.overscan,
            },
            state.row_height,
            viewport_width,
        );
        tree.children[0].diff(&element);
        let mut node = element.as_widget_mut().layout(&mut tree.children[0], renderer, limits);

        let mut probe = ScrollProbe { restore_y, ..ScrollProbe::default() };
        element.as_widget_mut().operate(
            &mut tree.children[0],
            Layout::new(&node),
            renderer,
            &mut probe,
        );

        let mut row_height = state.row_height;
        if self.rows.can_measure_uniform_rows(self.is_changes)
            && range.mounted_len() > 0
            && let Some(content_bounds) = probe.content_bounds
        {
            let mounted_h = content_bounds.height
                - Self::GUTTER
                - range.top_spacer_height
                - range.bottom_spacer_height;
            let measured = mounted_h / range.mounted_len() as f32;
            if measured.is_finite() && measured > 1.0 {
                row_height = measured;
            }
        }
        let actual_viewport_h = probe
            .viewport_bounds
            .map(|bounds| bounds.height)
            .filter(|&height| height.is_finite() && height > 0.0)
            .unwrap_or(viewport_height);
        let actual_scroll_y = probe.translation_y.unwrap_or(state.scroll_offset_y).max(0.0);
        let desired_range = compute_virtual_row_range(
            self.rows.row_count(),
            row_height,
            FileTreeViewport {
                scroll_offset_y: actual_scroll_y,
                viewport_height: actual_viewport_h,
                overscan: self.options.viewport.overscan,
            },
        );
        if (desired_range.start, desired_range.end) != (range.start, range.end)
            || (row_height - state.row_height).abs() > 0.05
        {
            let rebuilt = self.build_scrollable(
                FileTreeViewport {
                    scroll_offset_y: actual_scroll_y,
                    viewport_height: actual_viewport_h,
                    overscan: self.options.viewport.overscan,
                },
                row_height,
                viewport_width,
            );
            element = rebuilt.0;
            range = rebuilt.1;
            tree.children[0].diff(&element);
            node = element.as_widget_mut().layout(&mut tree.children[0], renderer, limits);
        }

        state.row_height = row_height;
        state.viewport_height = actual_viewport_h;
        state.scroll_offset_y = actual_scroll_y;
        state.mounted_range = Some((range.start, range.end));
        *self.built.get_mut() = Some(element);
        node
    }

    fn operate(
        &mut self,
        tree: &mut widget::Tree,
        layout: Layout<'_>,
        renderer: &iced::Renderer,
        operation: &mut dyn widget::Operation,
    ) {
        let Some(content) = self.built.get_mut().as_mut() else {
            return;
        };
        content.as_widget_mut().operate(&mut tree.children[0], layout, renderer, operation);

        let mut probe = ScrollProbe::default();
        content.as_widget_mut().operate(&mut tree.children[0], layout, renderer, &mut probe);

        let state = tree.state.downcast_mut::<VirtualScrollState>();
        if !self.is_changes
            && let (Some(list), Some(content_bounds), Some((mounted_start, mounted_end))) =
                (self.rows.list(), probe.content_bounds, state.mounted_range)
        {
            let row_h = state.row_height.max(1.0);
            let total = list.rows.len();
            let unmounted = (0..mounted_start.min(total)).chain(mounted_end.min(total)..total);
            for idx in unmounted {
                let row = &list.rows[idx];
                if row.kind == VisibleTreeRowKind::File {
                    let row_bounds = Rectangle {
                        x: content_bounds.x,
                        y: content_bounds.y + idx as f32 * row_h,
                        width: content_bounds.width,
                        height: row_h,
                    };
                    operation.container(Some(&crate::reveal::row_id(&row.abs_path)), row_bounds);
                }
            }
        }

        if let Some(translation_y) = probe.translation_y
            && (translation_y - state.scroll_offset_y).abs() > 0.01
        {
            state.scroll_offset_y = translation_y.max(0.0);
            if let Some(bounds) = probe.viewport_bounds
                && bounds.height.is_finite()
                && bounds.height > 0.0
            {
                state.viewport_height = bounds.height;
            }
        }
    }

    fn update(
        &mut self,
        tree: &mut widget::Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &iced::Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        let Some(content) = self.built.get_mut().as_mut() else {
            return;
        };
        content.as_widget_mut().update(
            &mut tree.children[0],
            event,
            layout,
            cursor,
            renderer,
            clipboard,
            shell,
            viewport,
        );

        let may_affect_scroll = matches!(
            event,
            Event::Mouse(
                mouse::Event::WheelScrolled { .. }
                    | mouse::Event::CursorMoved { .. }
                    | mouse::Event::ButtonPressed(_)
                    | mouse::Event::ButtonReleased(_)
            ) | Event::Touch(_)
                | Event::Keyboard(_)
                | Event::Window(iced::window::Event::RedrawRequested(_))
        );
        if !may_affect_scroll {
            return;
        }

        let mut probe = ScrollProbe::default();
        content.as_widget_mut().operate(&mut tree.children[0], layout, renderer, &mut probe);
        let Some(translation_y) = probe.translation_y else {
            return;
        };

        let state = tree.state.downcast_mut::<VirtualScrollState>();
        let viewport_h = probe
            .viewport_bounds
            .map(|bounds| bounds.height)
            .filter(|&height| height.is_finite() && height > 0.0)
            .unwrap_or(state.viewport_height);
        state.scroll_offset_y = translation_y.max(0.0);
        state.viewport_height = viewport_h;
        let desired = compute_virtual_row_range(
            self.rows.row_count(),
            state.row_height,
            FileTreeViewport {
                scroll_offset_y: state.scroll_offset_y,
                viewport_height: state.viewport_height,
                overscan: self.options.viewport.overscan,
            },
        );
        if state.mounted_range != Some((desired.start, desired.end)) {
            shell.invalidate_layout();
        }
    }

    fn mouse_interaction(
        &self,
        tree: &widget::Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &iced::Renderer,
    ) -> mouse::Interaction {
        let borrow = self.built.borrow();
        let Some(content) = borrow.as_ref() else {
            return mouse::Interaction::None;
        };
        content.as_widget().mouse_interaction(&tree.children[0], layout, cursor, viewport, renderer)
    }

    fn draw(
        &self,
        tree: &widget::Tree,
        renderer: &mut iced::Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let borrow = self.built.borrow();
        let Some(content) = borrow.as_ref() else {
            return;
        };
        content.as_widget().draw(
            &tree.children[0],
            renderer,
            theme,
            style,
            layout,
            cursor,
            viewport,
        );
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut widget::Tree,
        layout: Layout<'b>,
        renderer: &iced::Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, Theme, iced::Renderer>> {
        self.built.get_mut().as_mut()?.as_widget_mut().overlay(
            &mut tree.children[0],
            layout,
            renderer,
            viewport,
            translation,
        )
    }
}

fn scroll_file_rows<'a>(
    app: FileTreeView<'a>,
    changes: Option<&'a [String]>,
    drag_targets: bool,
    options: VirtualFileTreeOptions<'a>,
    on_scroll: Option<Box<dyn Fn(Viewport) -> Message + 'a>>,
) -> Element<'a, Message> {
    Element::new(VirtualScrollArea::new(app, changes, drag_targets, options, on_scroll))
}

pub(crate) fn scroll_tree<'a>(
    content: Element<'a, Message>,
    file_tree: bool,
    root: Option<&str>,
) -> Element<'a, Message> {
    let scroll = scrollable(content)
        .direction(Direction::Vertical(Scrollbar::new().width(4).scroller_width(4)))
        .height(Length::Fill);
    let scroll =
        if let Some(root) = root { scroll.id(crate::reveal::scroll_id(root)) } else { scroll };
    scroll_surface(scroll, file_tree)
}

pub(crate) fn scroll_surface(
    scroll: Scrollable<'_, Message>,
    drag_targets: bool,
) -> Element<'_, Message> {
    let mut surface = RightClickArea::new(scroll.into(), Box::new(|_| Message::None), None, None)
        .track_window_cursor();
    if drag_targets {
        surface = surface.file_tree_surface(
            Message::Project(message::ProjectMessage::FileTreeDropTargetChanged(None)),
            Message::Project(message::ProjectMessage::FileTreeDragCancel),
        );
    }
    Element::new(surface)
}

pub fn view_file_manager(app: FileTreeView<'_>) -> Element<'_, Message> {
    view_file_manager_with_changes(app, app.git_changed_files)
}

pub fn view_file_manager_with_changes<'a>(
    app: FileTreeView<'a>,
    changes: &'a [String],
) -> Element<'a, Message> {
    file_manager(app, changes, true, VirtualFileTreeOptions::default(), None)
}

/// Keep the current list's button available to return from search or a preview.
pub fn view_single_file_manager(app: FileTreeView<'_>) -> Element<'_, Message> {
    file_manager(app, app.git_changed_files, false, VirtualFileTreeOptions::default(), None)
}

pub fn view_file_manager_virtualized<'a>(
    app: FileTreeView<'a>,
    changes: &'a [String],
    switchable: bool,
    options: VirtualFileTreeOptions<'a>,
    on_scroll: Option<Box<dyn Fn(Viewport) -> Message + 'a>>,
) -> Element<'a, Message> {
    file_manager(app, changes, switchable, options, on_scroll)
}

fn file_manager<'a>(
    app: FileTreeView<'a>,
    changes: &'a [String],
    switchable: bool,
    options: VirtualFileTreeOptions<'a>,
    on_scroll: Option<Box<dyn Fn(Viewport) -> Message + 'a>>,
) -> Element<'a, Message> {
    if app.project_path.is_none() {
        return column![text(desktop_i18n::I18n::new(app.desktop_locale).__("未打开项目"))].into();
    }

    let i18n = desktop_i18n::I18n::new(app.desktop_locale);
    let refresh_content = |refreshing: bool| {
        if refreshing {
            container(text(spinner_frame(app.file_manager_refresh_frame)).size(13))
                .width(Length::Fixed(16.0))
                .align_x(iced::alignment::Horizontal::Center)
        } else {
            container(icons::themed_icon_svg(Icon::ArrowRepeat))
                .width(Length::Fixed(16.0))
                .align_x(iced::alignment::Horizontal::Center)
        }
    };

    let segment_style = |active: bool| {
        move |theme: &Theme| {
            let p = theme.palette().primary;
            let background = if active {
                Some(Background::Color(Color::from_rgba(p.r, p.g, p.b, 0.10)))
            } else {
                None
            };

            iced::widget::container::Style {
                background,
                text_color: Some(theme.palette().text),
                border: iced::Border { width: 0.0, color: Color::TRANSPARENT, radius: 6.0.into() },
                ..Default::default()
            }
        }
    };

    let refresh_button = |message: Message, refreshing: bool| {
        button(
            container(refresh_content(refreshing))
                .width(Length::Fixed(FILE_MANAGER_REFRESH_BUTTON_SIZE))
                .height(Length::Fixed(FILE_MANAGER_REFRESH_BUTTON_SIZE))
                .align_x(iced::alignment::Horizontal::Center)
                .align_y(iced::alignment::Vertical::Center),
        )
        .on_press_maybe((!refreshing).then_some(message))
        .padding(0)
        .style(button::text)
    };

    let mode_button = |icon, label: String, hint: String, changes| {
        let label_width = label.chars().map(|c| if c.is_ascii() { 8.0 } else { 13.0 }).sum::<f32>();
        let content = responsive(move |size| {
            let icon = icons::themed_icon_svg(icon)
                .width(FILE_MANAGER_MODE_ICON_SIZE)
                .height(FILE_MANAGER_MODE_ICON_SIZE);
            let mut content = row![icon].spacing(4).align_y(iced::Alignment::Center);
            if size.width >= FILE_MANAGER_MODE_ICON_SIZE + 4.0 + label_width {
                content = content.push(SingleLineLabel::new(label.clone(), 13.0).shrink());
            }
            container(content).center(Length::Fill).into()
        });
        Tooltip::new(
            button(content)
                .on_press(Message::Project(message::ProjectMessage::FileManagerShowChanges(
                    changes,
                )))
                .style(button::text)
                .padding([0, 2])
                .height(FILE_MANAGER_MODE_BAR_HEIGHT)
                .width(Length::Fill),
            text(hint).size(12),
            TooltipPosition::Bottom,
        )
        .gap(6)
        .padding(7)
        .style(tooltip_dark_style)
    };

    let changes_count = changes.len();
    let count_label =
        i18n.format("%u 更改", &[changes_count.into()]).expect("valid changes template");
    let changes_label =
        if changes_count > 0 { count_label.clone() } else { i18n.__("更改").to_owned() };
    let changes_hint = i18n
        .format("切换到更改（%s）", &[count_label.as_str().into()])
        .expect("valid changes tooltip template");
    let changes_btn = mode_button(Icon::GitBranch, changes_label, changes_hint, true);
    let files_btn = mode_button(
        Icon::Pencil,
        i18n.__("全部文件").to_owned(),
        i18n.__("切换到全部文件").to_owned(),
        false,
    );

    let searching = app.active_find_results_tab_id.is_some();
    let search_btn = button(
        container(
            icons::themed_icon_svg(Icon::Search)
                .width(Length::Fixed(FILE_MANAGER_SEARCH_ICON_SIZE))
                .height(Length::Fixed(FILE_MANAGER_SEARCH_ICON_SIZE)),
        )
        .width(Length::Fixed(FILE_MANAGER_SEARCH_BUTTON_SIZE))
        .height(Length::Fixed(FILE_MANAGER_SEARCH_BUTTON_SIZE))
        .align_x(iced::alignment::Horizontal::Center)
        .align_y(iced::alignment::Vertical::Center),
    )
    .on_press(Message::Project(file_manager_search_message(app)))
    .padding(0)
    .style(button::text);
    let search_btn =
        Tooltip::new(search_btn, text(i18n.__("搜索")).size(12), TooltipPosition::Bottom)
            .gap(6)
            .padding(7)
            .style(tooltip_dark_style);

    let mut header = row![];
    for (changes, button) in [(true, changes_btn), (false, files_btn)] {
        let selected = app.file_manager_show_changes == changes;
        if switchable || selected {
            header = header.push(
                container(button).width(Length::Fill).style(segment_style(selected && !searching)),
            );
        }
    }
    let header = header
        .push(
            container(search_btn)
                .width(Length::Fixed(FILE_MANAGER_SEARCH_TAB_WIDTH))
                .height(Length::Fixed(FILE_MANAGER_MODE_BAR_HEIGHT))
                .align_x(iced::alignment::Horizontal::Center)
                .align_y(iced::alignment::Vertical::Center)
                .style(segment_style(searching)),
        )
        .spacing(4)
        .width(Length::Fill)
        .height(Length::Fixed(FILE_MANAGER_MODE_BAR_HEIGHT))
        .align_y(iced::Alignment::Center)
        .padding([0, 5]);

    let list_content = if app.active_find_results_tab_id.is_some() {
        find_results::build_find_results_list(app)
    } else if app.file_manager_show_changes {
        scroll_file_rows(app, Some(changes), false, options, on_scroll)
    } else {
        scroll_file_rows(app, None, app.drag_enabled, options, on_scroll)
    };

    let content = container(list_content).width(Length::Fill).height(Length::Fill);

    let results_tabs = (searching && !app.find_results_tabs.is_empty())
        .then(|| find_results::build_find_results_tabs(app));

    let filter = (!searching).then(|| {
        let refresh = if app.file_manager_show_changes {
            refresh_button(
                Message::Project(message::ProjectMessage::FileManagerRefreshChanges),
                app.file_manager_changes_refreshing,
            )
        } else {
            refresh_button(
                Message::Project(message::ProjectMessage::FileManagerRefreshFileTree),
                app.file_manager_file_tree_refreshing,
            )
        };
        row![file_filter_input(app), refresh]
            .align_y(iced::Alignment::Center)
            .spacing(4)
            .padding([2, 7])
    });
    let base: Element<'_, Message> = column![header, filter, results_tabs, content]
        .spacing(2)
        .width(Length::Fill)
        .height(Length::Fill)
        .into();

    base
}

fn file_filter_input(app: FileTreeView<'_>) -> Element<'_, Message> {
    let i18n = desktop_i18n::I18n::new(app.desktop_locale);
    let changed =
        |value| Message::Project(message::ProjectMessage::FileManagerFilterChanged(value));
    let input = settings_text_input(i18n.__("筛选文件..."), app.file_filter)
        .width(Length::Fill)
        .size(SETTINGS_CONTROL_TEXT_SIZE - 1.0)
        .padding(
            Padding::from(SETTINGS_CONTROL_PADDING).top(5.0).bottom(5.0).left(25.0).right(30.0),
        )
        .on_input(changed);
    let icon = container(icons::themed_icon_svg(Icon::Search).width(12).height(12))
        .padding(Padding::ZERO.left(8.0))
        .center_y(Length::Fill);
    let mut field = stack![input, icon].width(Length::Fill);
    if !app.file_filter.is_empty() {
        let clear = icon_btn(Icon::X, i18n.__("清空"), Some(changed(String::new())));
        field = field.push(
            container(clear).align_right(Length::Fill).center_y(Length::Fill).padding([0, 2]),
        );
    }
    field.into()
}

fn file_manager_search_message(app: FileTreeView<'_>) -> message::ProjectMessage {
    app.active_find_results_tab_id
        .as_ref()
        .filter(|active_id| {
            app.find_results_tabs.iter().any(|tab| tab.id.as_str() == active_id.as_str())
        })
        .cloned()
        .or_else(|| app.find_results_tabs.last().map(|tab| tab.id.clone()))
        .map(message::ProjectMessage::FileTreeFindTabSelected)
        .unwrap_or(message::ProjectMessage::FileTreeFindInProject)
}

#[cfg(test)]
#[path = "view_tests.rs"]
mod tests;
