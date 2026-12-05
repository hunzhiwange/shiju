//! 输入面板内容布局；跨领域子视图由桌面装配。
use iced::widget::{Container, Space, column, container, row};
use iced::{Alignment, Element, Length, Padding};

const COMPOSER_HORIZONTAL_PADDING: f32 = 12.0;
pub const COMPOSER_TOOLBAR_PADDING: Padding = Padding {
    top: 3.0,
    right: COMPOSER_HORIZONTAL_PADDING,
    bottom: 6.0,
    left: COMPOSER_HORIZONTAL_PADDING,
};

pub fn composer_toolbar<Message>(bar: iced::widget::Row<'_, Message>) -> iced::widget::Row<'_, Message> {
    bar.spacing(4).align_y(iced::Alignment::Center).padding(COMPOSER_TOOLBAR_PADDING)
}

pub fn composer_card<'a, Message: 'a>(
    content: impl Into<Element<'a, Message>>,
    hovered: bool,
    chrome: Option<desktop_theme::ChromeStyleOverrides>,
) -> Container<'a, Message> {
    container(content)
        .style(move |theme| super::surface_styles::input_card_style(theme, hovered, chrome.as_ref()))
        .padding(0)
        .width(Length::Fill)
}

pub fn composer_surface<'a, Message: 'a>(
    body: impl Into<Element<'a, Message>>,
    context: Option<Element<'a, Message>>,
    hovered: bool,
    chrome: desktop_theme::ChromeStyleOverrides,
    background: Option<(&std::path::Path, desktop_theme::PanelImageFit)>,
) -> Container<'a, Message> {
    let body_chrome = chrome.clone();
    let has_context = context.is_some();
    let body = container(body)
        .width(Length::Fill)
        .style(move |theme| {
            let mut style = super::surface_styles::composer_body_style(theme, hovered, &body_chrome);
            if !has_context {
                style.border.radius = super::surface_styles::composer_inner_radius(&body_chrome).into();
            }
            style
        });
    let body = match background {
        Some((path, fit)) => desktop_theme::with_panel_background(body.into(), Some(path), fit),
        None => body.into(),
    };
    let mut content = column![body];
    if let Some(context) = context {
        let context_chrome = chrome.clone();
        content = content.push(container(context).width(Length::Fill).style(move |theme| {
            super::surface_styles::composer_context_style(theme, &context_chrome)
        }));
    }
    container(content)
        .width(Length::Fill)
        .padding(super::surface_styles::COMPOSER_RIM)
        .style(move |theme| super::surface_styles::chat_composer_style(theme, hovered, &chrome))
}

pub struct Content<'a, Message> {
    pub attachment_strip: Option<Element<'a, Message>>,
    pub file_refs: Option<Element<'a, Message>>,
    pub task_mode_form: Option<Element<'a, Message>>,
    pub input: Element<'a, Message>,
    pub bottom_bar: Element<'a, Message>,
    pub context_card: Option<Element<'a, Message>>,
    pub todo_panel: Option<Element<'a, Message>>,
    pub queue_panel: Option<Element<'a, Message>>,
}

pub fn content<'a, Message: 'a>(parts: Content<'a, Message>) -> Element<'a, Message> {
    let Content {
        attachment_strip,
        file_refs,
        task_mode_form,
        input,
        bottom_bar,
        context_card,
        todo_panel,
        queue_panel,
    } = parts;
    let file_padding = [0.0, COMPOSER_HORIZONTAL_PADDING];
    let attachment_strip = attachment_strip.map(|strip| container(strip).padding(file_padding));
    let file_refs = file_refs.map(|refs| container(refs).padding(file_padding));

    let (spacing, queue_panel, input_block) = if let Some(todo_panel) = todo_panel {
        // 收起时渲染器会按高度缩小待办圆角，两侧留白使它仍在输入框圆角内。
        let todo_panel = container(todo_panel).padding([0, 8]);
        (3, None, column![todo_panel, input, bottom_bar])
    } else {
        (6, queue_panel, column![input, bottom_bar])
    };
    let above_input = [
        queue_panel,
        attachment_strip.map(Element::from),
        file_refs.map(Element::from),
        task_mode_form,
    ];
    let has_content_above =
        above_input.iter().flatten().any(|item| !item.as_widget().size_hint().is_void());
    let above_input = column(above_input.into_iter().flatten()).spacing(spacing);
    // 文件引用卡片随输入增减，编辑器应保留在同一个 Iced 控件树节点上。
    let body =
        column![above_input, input_block].spacing(if has_content_above { spacing } else { 0 });
    let body = container(body).padding(Padding::ZERO.top(4));
    if let Some(context_card) = context_card {
        column![context_card, body].into()
    } else {
        body.into()
    }
}

/// 输入面板外壳所需的局部快照及跨领域子视图。
pub struct Surface<'a, Message> {
    pub file_search: Element<'a, Message>,
    pub slash_palette: Element<'a, Message>,
    pub show_file_search: bool,
    pub show_slash_palette: bool,
    pub dragging: bool,
    pub input_drop_hovered: bool,
    pub chrome: desktop_theme::ChromeStyleOverrides,
    pub background: Option<&'a std::path::Path>,
    pub fit: desktop_theme::PanelImageFit,
    pub voice: Option<Element<'a, Message>>,
    pub agent_sessions: Option<Element<'a, Message>>,
    pub quick_messages: Element<'a, Message>,
    pub companion: Option<Element<'a, Message>>,
    pub subagent_summary: Option<Element<'a, Message>>,
    pub context: Element<'a, Message>,
}

pub struct SurfaceMessages<Message> {
    pub close_file_search: Message,
    pub close_slash_palette: Message,
    pub drop: Message,
    pub hover: (Message, Message),
    pub native_drop: fn(std::path::PathBuf) -> Message,
}

pub fn view<'a, Message: Clone + 'a>(
    content_parts: Content<'a, Message>,
    parts: Surface<'a, Message>,
    messages: SurfaceMessages<Message>,
) -> Element<'a, Message> {
    use desktop_ui_controls::overlays::AboveOverlay;
    let content = AboveOverlay::new(content(content_parts), parts.file_search)
        .show(parts.show_file_search)
        .gap(6.0)
        .on_close(messages.close_file_search);
    let content = AboveOverlay::new(content, parts.slash_palette)
        .show(parts.show_slash_palette)
        .gap(6.0)
        .on_close(messages.close_slash_palette);
    let drop_area = super::drop_area::DropArea::new(
        content.into(),
        messages.drop,
        Some(messages.hover),
        parts.dragging,
    )
    .on_native_drop(messages.native_drop);
    let composer = composer_surface(
        Element::new(drop_area),
        Some(parts.context),
        parts.input_drop_hovered && parts.dragging,
        parts.chrome,
        parts.background.map(|path| (path, parts.fit)),
    );

    let companion_visible = parts.companion.is_some();
    let shortcuts = container(parts.quick_messages).width(Length::Fill).padding(Padding {
        bottom: if companion_visible { 6.0 } else { 0.0 },
        ..Padding::ZERO
    });
    let mut header = row![shortcuts]
        .spacing(12)
        .padding([0, 8])
        .align_y(Alignment::End);
    if let Some(companion) = parts.companion {
        header = header.push(companion);
    }
    let subagent_summary: Element<'_, Message> = match parts.subagent_summary {
        Some(summary) => container(summary).padding(Padding::ZERO.bottom(6)).into(),
        // Keep the editor in the same widget slot when the roster arrives.
        None => Space::new().into(),
    };

    let mut panel = column![].spacing(8).width(Length::Fill);
    if let Some(voice) = parts.voice {
        panel = panel.push(voice);
    }
    if let Some(entry) = parts.agent_sessions {
        panel = panel.push(entry);
    }
    panel = panel.push(
        column![header, column![subagent_summary, composer]]
            .spacing(if companion_visible { 0 } else { 6 })
            .width(Length::Fill),
    );
    desktop_chat_view::panel::conversation_reading_column(
        panel,
        desktop_chat_view::panel::CONVERSATION_GUTTER,
    )
    .into()
}

/// 局部控件布局；跨域子视图由宿主投影后传入。
pub struct Controls<'a, Message> {
    pub agent_tab_btn: Element<'a, Message>,
    pub skills_tab_btn: Element<'a, Message>,
    pub workflow_btn: Element<'a, Message>,
    pub model_btn: Element<'a, Message>,
    pub usage_btn: Element<'a, Message>,
    pub attach_btn: Element<'a, Message>,
    pub voice_btn: Option<Element<'a, Message>>,
    pub send: Element<'a, Message>,
    pub tools_tab_btn: Option<Element<'a, Message>>,
    pub acp_btn: Option<Element<'a, Message>>,
    pub pool_btn: Option<Element<'a, Message>>,
    pub cancel: Option<Element<'a, Message>>,
    pub mobile_model_content: Element<'a, Message>,
}
pub fn controls<'a, Message: Clone + 'a>(
    i18n: desktop_i18n::I18n,
    parts: Controls<'a, Message>,
    mobile: bool,
    expanded: bool,
    task_mode_enabled: bool,
    toggle_model: Message,
    close_popovers: Message,
) -> Element<'a, Message> {
    use desktop_ui_controls::overlays::AboveOverlay;
    use iced::widget::container;
    let Controls {
        agent_tab_btn,
        skills_tab_btn,
        workflow_btn,
        model_btn,
        usage_btn,
        attach_btn,
        voice_btn,
        send,
        tools_tab_btn,
        acp_btn,
        pool_btn,
        cancel,
        mobile_model_content,
    } = parts;
    if mobile {
        // 复用已有弹层状态与消息，布局切换不产生第二份草稿或请求状态。
        let mut options = iced::widget::row![agent_tab_btn, skills_tab_btn]
            .spacing(8)
            .align_y(iced::Alignment::Center);
        if let Some(control) = tools_tab_btn {
            options = options.push(control);
        }
        if let Some(control) = acp_btn {
            options = options.push(control);
        }
        options = options.push(workflow_btn).push(usage_btn);
        let menu =
            container(column![options.wrap(), mobile_model_content].spacing(8).width(Length::Fill))
                .padding(7)
                .width(Length::Fixed(334.0))
                .style(super::surface_styles::popover_style);
        let icon = super::icons::icon_svg(desktop_assets::assets::Icon::Sliders, 14.0)
            .style(|theme: &iced::Theme, _| iced::widget::svg::Style {
                color: Some(theme.palette().text),
            });
        let toggle = super::panel::bottom_bar_round_toggle(icon.into(), i18n.__("模型与工具"), toggle_model);
        let toggle: Element<'_, Message> = AboveOverlay::new(toggle, menu)
            .show(expanded)
            .block_background_events(true)
            .flip_if_clipped()
            .gap(6.0)
            .on_close(close_popovers)
            .into();
        let attachment = if let Some(voice_btn) = voice_btn {
            row![attach_btn, voice_btn].spacing(3).align_y(Alignment::Center).into()
        } else {
            attach_btn
        };
        super::panel::mobile_controls(toggle, attachment, pool_btn, cancel, send)
    } else {
        super::send_controls::bottom_bar(
            Some(agent_tab_btn),
            tools_tab_btn,
            Some(skills_tab_btn),
            acp_btn,
            workflow_btn,
            model_btn,
            usage_btn,
            attach_btn,
            voice_btn,
            pool_btn,
            cancel,
            Some(send),
            task_mode_enabled,
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Supplement { Todo, Queue, None }
pub fn supplement(has_todos: bool, todos_at_input: bool, has_queue: bool, task_mode: bool) -> Supplement {
    if has_todos && todos_at_input { Supplement::Todo }
    else if has_queue && !task_mode { Supplement::Queue }
    else { Supplement::None }
}
