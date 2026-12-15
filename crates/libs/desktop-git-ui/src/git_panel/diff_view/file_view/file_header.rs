use iced::advanced::{Clipboard, Layout, Shell, Widget, layout, overlay, renderer, widget};
use iced::widget::container;
use iced::{Border, Element, Event, Length, Rectangle, Renderer, Size, Theme, Vector, mouse};

use super::FileStatus;
use crate::git_panel::panel_layout::is_dark_theme;

/// Keep the row's normal click, selection and close buttons independent of the menu.
pub(crate) fn with_actions<M: Clone + 'static>(
    i18n: desktop_i18n::I18n,
    open: M,
    build: impl FnOnce(Element<'static, M>) -> Element<'static, M>,
) -> Element<'static, M> {
    let more = crate::git_panel::ui::small_plain_icon_button(
        Some(desktop_assets::assets::Icon::DotsThreeVertical),
        i18n.__("更多操作").to_owned(),
        open.clone(),
    );
    let header = build(container(more).center_x(28).center_y(28).into());
    desktop_ui_controls::right_click_area::RightClickArea::new(
        header,
        Box::new(move |_| open.clone()),
    )
    .into()
}

pub(crate) fn view<Message: 'static>(
    content: Element<'static, Message>,
    status: FileStatus,
    expanded: bool,
) -> Element<'static, Message> {
    let content = container(content).width(Length::Fill).padding([4, 10]);
    Element::new(FileHeader { content: content.into(), status, expanded })
}

fn header_style(
    theme: &Theme,
    status: FileStatus,
    expanded: bool,
    hovered: bool,
) -> container::Style {
    let palette = theme.extended_palette();
    let tint = match status {
        FileStatus::Deleted => palette.danger.base.color,
        FileStatus::Added | FileStatus::Untracked => palette.success.base.color,
        FileStatus::Modified | FileStatus::Renamed => palette.primary.base.color,
        FileStatus::Unknown => palette.background.strong.color,
    };
    let dark = is_dark_theme(theme);
    let opacity = match (expanded, dark) {
        (true, true) => 0.18,
        (true, false) => 0.10,
        (false, true) => 0.07,
        (false, false) => 0.035,
    };
    let hover_opacity = match (hovered, dark) {
        (true, true) => 0.065,
        (true, false) => 0.045,
        (false, _) => 0.0,
    };
    container::Style {
        background: Some(tint.scale_alpha(opacity + hover_opacity).into()),
        border: Border { radius: 8.0.into(), ..Default::default() },
        ..Default::default()
    }
}

struct FileHeader<Message: 'static> {
    content: Element<'static, Message>,
    status: FileStatus,
    expanded: bool,
}

impl<Message: 'static> Widget<Message, Theme, Renderer> for FileHeader<Message> {
    fn tag(&self) -> widget::tree::Tag {
        widget::tree::Tag::of::<Self>()
    }

    fn state(&self) -> widget::tree::State {
        widget::tree::State::new(false)
    }

    fn children(&self) -> Vec<widget::Tree> {
        vec![widget::Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut widget::Tree) {
        tree.diff_children(std::slice::from_ref(&self.content));
    }

    fn size(&self) -> Size<Length> {
        self.content.as_widget().size()
    }

    fn layout(
        &mut self,
        tree: &mut widget::Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        self.content.as_widget_mut().layout(&mut tree.children[0], renderer, limits)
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
        let hovered = cursor.is_over(layout.bounds()) && cursor.is_over(*viewport);
        let last_hovered = tree.state.downcast_mut::<bool>();
        if *last_hovered != hovered {
            *last_hovered = hovered;
            shell.request_redraw();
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
        let bounds = layout.bounds();
        if !bounds.intersects(viewport) {
            return;
        }
        let hovered = cursor.is_over(bounds) && cursor.is_over(*viewport);
        container::draw_background(
            renderer,
            &header_style(theme, self.status, self.expanded, hovered),
            bounds,
        );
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
