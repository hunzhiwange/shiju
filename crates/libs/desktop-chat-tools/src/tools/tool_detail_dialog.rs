use desktop_ui_controls::system_settings_common::{
    rounded_action_btn_style, settings_close_button, settings_modal_card, settings_modal_overlay,
    settings_muted_text_style, settings_panel_style,
};
use desktop_ui_controls::text_editor_context_menu::{
    TextEditorContextMenuMessages, TextEditorContextMenuState, wrap_with_context_menu,
};
use super::detail_input::{CopyKind, DetailInput, Message};
use iced::advanced::layout;
use iced::advanced::overlay;
use iced::advanced::renderer;
use iced::advanced::widget::{Operation, Tree};
use iced::advanced::{Clipboard, Layout, Shell, Widget};
use iced::mouse;
use iced::widget::slider::Rail;
use iced::widget::{
    Space, button, column, container, responsive, row, text, text_editor, vertical_slider,
};
use iced::{Border, Color, Element, Event, Length, Rectangle, Size, Theme, Vector};

pub fn tool_detail_dialog_view<'a>(app: DetailInput<'a>) -> Option<Element<'a, Message>> {
    let card = tool_detail_dialog_card(app)?;
    Some(settings_modal_overlay(None, Message::CloseToolDetail, card))
}

pub fn tool_detail_dialog_card<'a>(app: DetailInput<'a>) -> Option<Element<'a, Message>> {
    let dialog = app.dialog?;
    let close_message = Message::CloseToolDetail;

    let title = text(dialog.title).size(14).style(|theme: &Theme| iced::widget::text::Style {
        color: Some(theme.extended_palette().background.base.text.scale_alpha(0.95)),
    });
    let copy_button = |kind, label| {
        let label = if dialog.copied == Some(kind) { app.i18n.__("已复制") } else { label };
        let on_press = (!dialog.copy_pending).then_some(Message::CopyToolDetail(kind));
        button(text(label).size(12))
            .padding([3, 8])
            .style(rounded_action_btn_style)
            .on_press_maybe(on_press)
    };
    let mut title_row = row![title];
    if dialog.has_command {
        title_row = title_row.push(copy_button(CopyKind::Command, app.i18n.__("复制命令")));
    }
    let title_row = title_row
        .push(copy_button(CopyKind::Result, app.i18n.__("复制结果")))
        .align_y(iced::Alignment::Center)
        .spacing(10)
        .wrap()
        .vertical_spacing(4);

    let panel = settings_modal_card(
        column![
            row![
                column![
                    title_row,
                    text(app.i18n.__("查看工具输出详情。"))
                        .size(12)
                        .style(settings_muted_text_style),
                ]
                .spacing(4)
                .width(Length::Fill),
                settings_close_button(close_message.clone()),
            ]
            .align_y(iced::Alignment::Start)
            .spacing(8),
            responsive(move |size| build_editor_panel(app, size)).height(Length::Fill),
        ]
        .spacing(14),
    )
    .width(Length::Fixed(760.0))
    .height(Length::Fixed(560.0));

    Some(panel.into())
}

pub(crate) fn build_editor_panel<'a>(app: DetailInput<'a>, size: Size) -> Element<'a, Message> {
    let Some(dialog) = app.dialog else {
        return container(Space::new().width(Length::Fill).height(Length::Fill)).into();
    };

    let scroll_state = tool_detail_scroll_state(
        size,
        app.line_height,
        dialog.editor.line_count(),
        dialog.scroll_top_line,
    );
    let viewport_height = scroll_state.viewport_height;
    let max_scroll = scroll_state.max_scroll;
    let scroll_top_line = scroll_state.scroll_top_line;

    let editor = text_editor(dialog.editor)
        .id(dialog.editor_id.clone())
        .on_action(Message::ToolDetailEditorAction)
        .key_binding(tool_detail_key_binding)
        .size(14.0)
        .padding([8, 10])
        .line_height(crate::tool_text_support::chat_text_line_height())
        .height(Length::Fill)
        .style(|theme: &Theme, _status| {
            let palette = theme.extended_palette();

            text_editor::Style {
                background: palette.background.base.color.into(),
                border: Border { width: 0.0, color: Color::TRANSPARENT, radius: 0.0.into() },
                value: theme.palette().text,
                selection: theme.palette().primary.scale_alpha(0.30),
                placeholder: theme.palette().text.scale_alpha(0.55),
            }
        });

    let editor = wheel_interceptor(editor, move |delta| {
        Message::ToolDetailEditorWheelScrolled {
            delta,
            viewport_height,
        }
    });

    let editor = wrap_with_context_menu(
        app.i18n,
        editor,
        TextEditorContextMenuState {
            open: dialog.context_menu_open,
            position: dialog.context_menu_pos,
        },
        |point| {
            Message::ToolDetailOpenContextMenu {
                x: point.x,
                y: point.y,
            }
        },
        TextEditorContextMenuMessages {
            editor: dialog.editor,
            undo: Some(Message::ToolDetailUndo),
            redo: Some(Message::ToolDetailRedo),
            close: Message::ToolDetailCloseContextMenu,
            copy: Message::ToolDetailContextMenuCopy,
            cut: Message::ToolDetailContextMenuCut,
            paste: Message::ToolDetailContextMenuPaste,
            delete: Message::ToolDetailContextMenuDelete,
        },
    );

    let mut body = row![container(editor).width(Length::Fill).height(Length::Fill)];

    if max_scroll > 0.0 {
        let slider =
            vertical_slider(0.0..=max_scroll, max_scroll - scroll_top_line, move |value| {
                Message::ToolDetailScrollbarChanged {
                    top_line: max_scroll - value,
                    viewport_height,
                }
            })
            .step(1.0)
            .width(10)
            .height(Length::Fill)
            .style(tool_detail_scrollbar_style);

        body = body.push(container(slider).width(Length::Fixed(10.0)).height(Length::Fill));
    }

    container(body.spacing(8).height(Length::Fill))
        .padding(12)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(tool_detail_panel_style)
        .into()
}

pub(crate) fn tool_detail_key_binding(
    key_press: text_editor::KeyPress,
) -> Option<text_editor::Binding<Message>> {
    if !matches!(key_press.status, text_editor::Status::Focused { .. }) {
        return None;
    }

    let custom = if key_press.modifiers.command() && !key_press.modifiers.alt() {
        match key_press.key.to_latin(key_press.physical_key) {
            Some('z') if key_press.modifiers.shift() => Some(Message::ToolDetailRedo),
            Some('z') => Some(Message::ToolDetailUndo),
            Some('y') => Some(Message::ToolDetailRedo),
            _ => None,
        }
    } else {
        None
    };

    custom
        .map(text_editor::Binding::Custom)
        .or_else(|| text_editor::Binding::from_key_press(key_press))
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct ToolDetailScrollState {
    pub viewport_height: f32,
    pub max_scroll: f32,
    pub scroll_top_line: f32,
}

pub(crate) fn tool_detail_scroll_state(
    size: Size,
    line_height: f32,
    line_count: usize,
    scroll_top_line: f32,
) -> ToolDetailScrollState {
    let viewport_height = (size.height - 24.0).max(1.0);
    let line_height = line_height.max(1.0);
    let total_lines = line_count.max(1) as f32;
    let visible_lines = (viewport_height / line_height).floor().max(1.0);
    let max_scroll = (total_lines - visible_lines).max(0.0);
    let scroll_top_line = scroll_top_line.clamp(0.0, max_scroll);

    ToolDetailScrollState { viewport_height, max_scroll, scroll_top_line }
}

pub(crate) fn tool_detail_scrollbar_style(
    theme: &Theme,
    status: iced::widget::vertical_slider::Status,
) -> iced::widget::vertical_slider::Style {
    let palette = theme.extended_palette();
    let thumb = match status {
        iced::widget::vertical_slider::Status::Active => {
            palette.background.strong.color.scale_alpha(0.85)
        }
        iced::widget::vertical_slider::Status::Hovered => theme.palette().primary.scale_alpha(0.75),
        iced::widget::vertical_slider::Status::Dragged => theme.palette().primary,
    };

    iced::widget::vertical_slider::Style {
        rail: Rail {
            backgrounds: (
                palette.background.weak.color.scale_alpha(0.30).into(),
                palette.background.weak.color.scale_alpha(0.30).into(),
            ),
            width: 4.0,
            border: Border { radius: 999.0.into(), width: 0.0, color: Color::TRANSPARENT },
        },
        handle: iced::widget::vertical_slider::Handle {
            shape: iced::widget::vertical_slider::HandleShape::Rectangle {
                width: 8,
                border_radius: 999.0.into(),
            },
            background: thumb.into(),
            border_width: 0.0,
            border_color: Color::TRANSPARENT,
        },
    }
}

pub(crate) fn tool_detail_panel_style(theme: &Theme) -> iced::widget::container::Style {
    let mut style = settings_panel_style(theme);
    style.border.radius = 18.0.into();
    style
}

pub(crate) fn wheel_interceptor<'a, Message, ThemeT, RendererT>(
    content: impl Into<Element<'a, Message, ThemeT, RendererT>>,
    on_scroll: impl Fn(mouse::ScrollDelta) -> Message + 'a,
) -> Element<'a, Message, ThemeT, RendererT>
where
    Message: 'static,
    ThemeT: 'a,
    RendererT: iced::advanced::Renderer + 'a,
{
    Element::new(WheelInterceptor { content: content.into(), on_scroll: Box::new(on_scroll) })
}

pub(crate) struct WheelInterceptor<'a, Message, ThemeT, RendererT> {
    pub(crate) content: Element<'a, Message, ThemeT, RendererT>,
    pub(crate) on_scroll: Box<dyn Fn(mouse::ScrollDelta) -> Message + 'a>,
}

impl<Message, ThemeT, RendererT> Widget<Message, ThemeT, RendererT>
    for WheelInterceptor<'_, Message, ThemeT, RendererT>
where
    RendererT: iced::advanced::Renderer,
{
    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.content));
    }

    fn size(&self) -> Size<Length> {
        self.content.as_widget().size()
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &RendererT,
        limits: &layout::Limits,
    ) -> layout::Node {
        self.content.as_widget_mut().layout(&mut tree.children[0], renderer, limits)
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &RendererT,
        operation: &mut dyn Operation,
    ) {
        self.content.as_widget_mut().operate(&mut tree.children[0], layout, renderer, operation);
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &RendererT,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        if cursor.is_over(layout.bounds())
            && let Event::Mouse(mouse::Event::WheelScrolled { delta }) = event
        {
            shell.publish((self.on_scroll)(*delta));
            shell.capture_event();
            return;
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
        tree: &Tree,
        renderer: &mut RendererT,
        theme: &ThemeT,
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

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &RendererT,
    ) -> mouse::Interaction {
        self.content.as_widget().mouse_interaction(
            &tree.children[0],
            layout,
            cursor,
            viewport,
            renderer,
        )
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &RendererT,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, ThemeT, RendererT>> {
        self.content.as_widget_mut().overlay(
            &mut tree.children[0],
            layout,
            renderer,
            viewport,
            translation,
        )
    }
}
