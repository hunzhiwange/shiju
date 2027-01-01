use super::{App, Event, LayoutMode, Message, message};
use desktop_navigation::panel::tabs::{TabShortcut, is_closable_main_tab};
use iced::advanced::widget::Tree;
use iced::advanced::{Clipboard, Layout, Shell, Widget, layout, renderer};
use iced::{Length, Rectangle, Renderer, Size, Theme, keyboard, mouse};

pub(super) fn action(app: &App, shortcut: TabShortcut) -> Option<Message> {
    let nav = &app.navigation_tabs;
    let id = nav.active_tab_id.as_ref()?;
    if !is_closable_main_tab(id)
        || !nav.open_tabs.iter().any(|tab| &tab.id == id && tab.screen.visible())
        || app.mobile_layout.mode() != LayoutMode::Desktop
        || app.voice.settings.recording_hotkey.is_some()
        || app.navigation_panels.active_menu.is_some()
        || !crate::app::page_history::navigation_allowed(app)
        || crate::app::webview_runtime::overlay_obscures_webview(app, true)
    {
        return None;
    }
    // TabClosed resolves a child to its group header. Detach just this child first.
    Some(message(match shortcut {
        TabShortcut::Split(direction) => Event::SplitMain(id.clone(), direction),
        TabShortcut::Close => Event::CloseSubtab(id.clone()),
    }))
}

// Within a split, the tab owns these keys before nested terminals and text inputs.
// Capturing the press also keeps the global subscription from dispatching it twice.
pub(super) struct TabKeys<'a>(pub(super) &'a App);

impl Widget<Message, Theme, Renderer> for TabKeys<'_> {
    fn size(&self) -> Size<Length> {
        Size::new(Length::Shrink, Length::Shrink)
    }

    fn layout(&mut self, _: &mut Tree, _: &Renderer, _: &layout::Limits) -> layout::Node {
        layout::Node::new(Size::ZERO)
    }

    fn draw(
        &self,
        _: &Tree,
        _: &mut Renderer,
        _: &Theme,
        _: &renderer::Style,
        _: Layout<'_>,
        _: mouse::Cursor,
        _: &Rectangle,
    ) {
    }

    fn update(
        &mut self,
        _: &mut Tree,
        event: &iced::Event,
        _: Layout<'_>,
        _: mouse::Cursor,
        _: &Renderer,
        _: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        _: &Rectangle,
    ) {
        if let iced::Event::Keyboard(keyboard::Event::KeyPressed { key, modifiers, repeat, .. }) =
            event
            && let Some(shortcut) = TabShortcut::from_key(key, *modifiers)
            && let Some(message) = action(self.0, shortcut)
        {
            shell.capture_event();
            if !repeat {
                shell.publish(message);
            }
        }
    }
}
