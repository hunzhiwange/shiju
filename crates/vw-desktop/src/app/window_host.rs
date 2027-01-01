//! Iced keeps every window's Element alive at once, but a ShiJu view borrows the
//! current window fields of App. Keep the widget state per native window and
//! borrow App for just the window Iced is processing. Never swap under a live view.
use std::cell::RefCell;

use iced::advanced::widget::Tree;
use iced::advanced::{Clipboard, Layout, Shell, Widget, layout, mouse, overlay, renderer, widget};
use iced::{
    Element, Event, Length, Rectangle, Renderer, Size, Subscription, Task, Theme, Vector, window,
};

use super::{App, Message};

pub struct WindowHost {
    // With only one main window Iced can borrow the app directly.
    single: Option<Box<App>>,
    windows: RefCell<Windows>,
}

impl WindowHost {
    pub fn new(app: App) -> Self {
        Self::from_app(Box::new(app))
    }

    fn from_app(app: Box<App>) -> Self {
        if app.main_windows.len() <= 1 {
            Self { single: Some(app), windows: RefCell::default() }
        } else {
            Self { single: None, windows: RefCell::new(Windows { app: Some(app), frame: None }) }
        }
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        let mut app = self.single.take().unwrap_or_else(|| self.windows.get_mut().take_app());
        #[cfg(not(target_arch = "wasm32"))]
        let checkpoint = matches!(message, Message::GatewayHealthTick);
        #[cfg(not(target_arch = "wasm32"))]
        let previous_count = app.main_windows.len();
        #[cfg(not(target_arch = "wasm32"))]
        let idle_poll = app.can_preserve_idle_frame(&message);
        let task = app.update(message);
        #[cfg(not(target_arch = "wasm32"))]
        let task = if !app.shutdown_requested
            && (checkpoint || previous_count != app.main_windows.len())
        {
            let checkpoint_task = app.checkpoint_windows_task();
            if checkpoint_task.units() > 0 { Task::batch([task, checkpoint_task]) } else { task }
        } else {
            task
        };
        #[cfg(not(target_arch = "wasm32"))]
        {
            use crate::app::resource_tabs::{memos, stickies};

            // All nested updates have finished and the original window is restored.
            let changed = app.main_windows.take_redraw_requests();
            if idle_poll && changed.is_empty() && previous_count == app.main_windows.len() {
                iced_winit::redraw::preserve_all();
            } else {
                if changed.is_empty() {
                    iced_winit::redraw::preserve_background(
                        memos::floating_ids(&app).chain(stickies::floating_ids(&app)),
                    );
                }
                iced_winit::redraw::preserve_background(
                    app.main_windows
                        .ordered_ids()
                        .iter()
                        .copied()
                        .filter(|id| !changed.contains(id)),
                );
            }
        }
        *self = Self::from_app(app);
        task
    }

    pub fn view_window(&self, id: window::Id) -> Element<'_, Message> {
        match &self.single {
            Some(app) => app.view_window(id),
            None => Element::new(WindowView { windows: &self.windows, id }),
        }
    }

    fn active<T>(&self, read: impl FnOnce(&App) -> T) -> T {
        match &self.single {
            Some(app) => read(app),
            None => read(self.windows.borrow_mut().restore()),
        }
    }

    fn read_without_restore<T>(&self, read: impl FnOnce(&App) -> T) -> T {
        match &self.single {
            Some(app) => read(app),
            None => {
                let windows = self.windows.borrow();
                read(windows.read_app())
            }
        }
    }

    #[cfg(test)]
    pub(crate) fn has_live_frame(&self) -> bool {
        self.single.is_none() && self.windows.borrow().frame.is_some()
    }

    pub fn title_for_window(&self, id: window::Id) -> String {
        self.read_without_restore(|app| app.title_for_window(id))
    }

    pub fn theme_for_window(&self, id: window::Id) -> Theme {
        self.read_without_restore(|app| app.theme_for_window(id))
    }

    pub fn window_style(&self, theme: &Theme) -> iced::theme::Style {
        let transparent = self.read_without_restore(|app| app.appearance.native_backdrop_active);
        desktop_navigation::window_lifecycle::window_style_with_backdrop(theme, transparent)
    }

    pub fn subscription(&self) -> Subscription<Message> {
        self.active(App::subscription)
    }
}

#[derive(Default)]
struct Windows {
    app: Option<Box<App>>,
    frame: Option<Frame>,
}

struct Context {
    app: Box<App>,
    id: window::Id,
    restore: Option<window::Id>,
}

struct Content<'a> {
    view: Element<'a, Message>,
    node: layout::Node,
    // The same overlay geometry must be used for hit testing and drawing.
    layer: Option<(layout::Node, mouse::Interaction)>,
    // Freshly constructed widgets start with status = None until RedrawRequested.
    needs_status_sync: bool,
}

self_cell::self_cell!(
    struct Frame {
        owner: Context,
        #[not_covariant]
        dependent: Content,
    }
);

impl Windows {
    fn read_app(&self) -> &App {
        if let Some(frame) = self.frame.as_ref() {
            &frame.borrow_owner().app
        } else {
            self.app.as_deref().expect("window host owns the app")
        }
    }

    // Drop the borrowing Element before returning App to the update loop.
    fn restore(&mut self) -> &App {
        if let Some(frame) = self.frame.take() {
            let Context { mut app, restore, .. } = frame.into_owner();
            if let Some(previous) = restore {
                assert!(
                    app.swap_in_window(previous),
                    "lost the foreground window during rendering"
                );
                app.main_windows.leave_background_update();
            }
            self.app = Some(app);
        }
        self.app.as_deref().expect("window host owns the app")
    }

    fn take_app(&mut self) -> Box<App> {
        self.restore();
        self.app.take().expect("restored app")
    }

    fn frame(
        &mut self,
        id: window::Id,
        tree: &mut Tree,
        renderer: &Renderer,
        size: Size,
    ) -> &mut Frame {
        if self.frame.as_ref().is_none_or(|frame| frame.borrow_owner().id != id) {
            let mut app = self.take_app();
            let restore = app
                .main_windows
                .active_id()
                .filter(|&old| old != id && app.main_windows.contains(id));
            if restore.is_some() {
                app.main_windows.enter_background_update();
                assert!(app.swap_in_window(id), "missing registered window state");
            }
            self.frame = Some(Frame::new(Context { app, id, restore }, |context| {
                let mut view = context.app.view_window(id);
                tree.diff(view.as_widget());
                let node = view.as_widget_mut().layout(
                    tree,
                    renderer,
                    &layout::Limits::new(Size::ZERO, size),
                );
                Content { view, node, layer: None, needs_status_sync: true }
            }));
        }
        self.frame.as_mut().expect("window frame")
    }
}

struct WindowView<'a> {
    windows: &'a RefCell<Windows>,
    id: window::Id,
}

impl WindowView<'_> {
    fn with_content<T>(
        &self,
        state: &Tree,
        size: Size,
        renderer: &Renderer,
        f: impl FnOnce(&mut Content<'_>, &mut Tree) -> T,
    ) -> T {
        let mut tree = state.state.downcast_ref::<RefCell<Tree>>().borrow_mut();
        self.windows
            .borrow_mut()
            .frame(self.id, &mut tree, renderer, size)
            .with_dependent_mut(|_, content| f(content, &mut tree))
    }
}

impl Content<'_> {
    fn base_cursor(&self, cursor: mouse::Cursor) -> mouse::Cursor {
        match self.layer {
            Some((_, interaction)) if interaction != mouse::Interaction::None => {
                mouse::Cursor::Unavailable
            }
            _ => cursor,
        }
    }

    fn overlay<'a>(
        &'a mut self,
        tree: &'a mut Tree,
        renderer: &Renderer,
        viewport: &Rectangle,
    ) -> Option<overlay::Nested<'a, Message, Theme, Renderer>> {
        self.view
            .as_widget_mut()
            .overlay(tree, Layout::new(&self.node), renderer, viewport, Vector::ZERO)
            .map(overlay::Nested::new)
    }
}

impl Widget<Message, Theme, Renderer> for WindowView<'_> {
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }

    fn tag(&self) -> widget::tree::Tag {
        widget::tree::Tag::of::<RefCell<Tree>>()
    }

    fn state(&self) -> widget::tree::State {
        widget::tree::State::new(RefCell::new(Tree::empty()))
    }

    fn layout(&mut self, _: &mut Tree, _: &Renderer, limits: &layout::Limits) -> layout::Node {
        // Responsive children must be laid out in the same context as their events and draw.
        self.windows.borrow_mut().restore();
        layout::Node::new(limits.max())
    }

    fn operate(
        &mut self,
        state: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn widget::Operation,
    ) {
        let viewport = layout.bounds();
        self.with_content(state, viewport.size(), renderer, |content, tree| {
            content.view.as_widget_mut().operate(
                tree,
                Layout::new(&content.node),
                renderer,
                operation,
            );
            if let Some(mut overlay) = content.overlay(tree, renderer, &viewport) {
                let node = overlay.layout(renderer, viewport.size());
                overlay.operate(Layout::new(&node), renderer, operation);
            }
        });
    }

    fn update(
        &mut self,
        state: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        self.with_content(state, layout.bounds().size(), renderer, |content, tree| {
            let is_redraw = matches!(event, Event::Window(window::Event::RedrawRequested(_)));
            let layer = content.overlay(tree, renderer, viewport).map(|mut overlay| {
                let node = overlay.layout(renderer, viewport.size());
                let layout = Layout::new(&node);
                overlay.update(event, layout, cursor, renderer, clipboard, shell);
                let interaction = overlay.mouse_interaction(layout, cursor, renderer);
                (node, interaction)
            });
            content.layer = layer;
            if !shell.is_event_captured() {
                let base_cursor = content.base_cursor(cursor);
                content.view.as_widget_mut().update(
                    tree,
                    event,
                    Layout::new(&content.node),
                    base_cursor,
                    renderer,
                    clipboard,
                    shell,
                    viewport,
                );
            }
            if is_redraw {
                content.needs_status_sync = false;
            } else if content.needs_status_sync {
                shell.request_redraw();
            }
        });
    }

    fn mouse_interaction(
        &self,
        state: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        self.with_content(state, layout.bounds().size(), renderer, |content, tree| {
            if let Some((_, interaction)) = content.layer
                && interaction != mouse::Interaction::None
            {
                return interaction;
            }
            content.view.as_widget().mouse_interaction(
                tree,
                Layout::new(&content.node),
                cursor,
                viewport,
                renderer,
            )
        })
    }

    fn draw(
        &self,
        state: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let mut tree = state.state.downcast_ref::<RefCell<Tree>>().borrow_mut();
        self.windows
            .borrow_mut()
            .frame(self.id, &mut tree, renderer, layout.bounds().size())
            .with_dependent_mut(|_, content| {
                content.view.as_widget().draw(
                    &tree,
                    renderer,
                    theme,
                    style,
                    Layout::new(&content.node),
                    content.base_cursor(cursor),
                    viewport,
                );
                if let Some((node, _)) = &content.layer
                    && let Some(layer) = content.view.as_widget_mut().overlay(
                        &mut tree,
                        Layout::new(&content.node),
                        renderer,
                        viewport,
                        Vector::ZERO,
                    )
                {
                    overlay::Nested::new(layer).draw(
                        renderer,
                        theme,
                        style,
                        Layout::new(node),
                        cursor,
                    );
                }
            });
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "window_host_tests.rs"]
mod tests;
