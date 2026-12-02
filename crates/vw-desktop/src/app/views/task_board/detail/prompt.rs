use super::{event, heading, muted, toolbar_action};
use crate::app::components::system_settings_common::{
    primary_action_btn_style, rounded_action_btn_style, settings_segment_button_style,
    settings_text_editor,
};
use crate::app::i18n::I18n;
use crate::app::message::ViewMessage;
use crate::app::{App, Message};
use desktop_assets::assets::Icon;
use desktop_task_board::detail::{Event, PROMPT_EDITOR_ID, PromptDraft};
use desktop_task_model::Task;
use iced::widget::{Space, button, column, container, markdown, row, scrollable, text};
use iced::{Alignment, Element, Font, Length, Theme, highlighter};

const EDITOR_HEIGHT: f32 = 220.0;

pub(super) fn view<'a>(app: &'a App, i18n: I18n, task: &'a Task) -> Element<'a, Message> {
    let state = &app.task_board.detail;
    let theme = &app.appearance.app_theme;
    let editable = !task.archived && !task.deleted;
    let pending = state.write_pending();
    let header = row![heading(i18n.__("任务需求"), 15), Space::new().width(Length::Fill)]
        .align_y(Alignment::Center);

    if let Some(draft) = state.prompt_draft.as_ref().filter(|_| editable) {
        return column![header, editor(i18n, theme, draft, pending)]
            .spacing(8)
            .width(Length::Fill)
            .into();
    }

    let header = if editable {
        header.push(
            toolbar_action(Icon::Pencil, i18n.__("编辑"))
                .on_press_maybe((!pending).then_some(event(Event::StartPromptEdit))),
        )
    } else {
        header
    };
    let body = render(i18n, theme, &state.prompt_markdown.items, task.prompt.as_str());
    column![header, body].spacing(8).width(Length::Fill).into()
}

fn editor<'a>(
    i18n: I18n,
    theme: &Theme,
    draft: &'a PromptDraft,
    pending: bool,
) -> Element<'a, Message> {
    let showing_preview = draft.preview.is_some();
    let mode = |label, preview| {
        button(text(i18n.__(label)).size(12))
            .padding([6, 10])
            .style(move |theme, status| {
                settings_segment_button_style(theme, status, preview == showing_preview)
            })
            .on_press_maybe(
                (!pending && preview != showing_preview)
                    .then_some(event(Event::PreviewPrompt(preview))),
            )
    };
    let source = draft.body.text();
    let can_save = !pending && !source.trim().is_empty();
    let body: Element<'a, Message> = if let Some(items) = &draft.preview {
        scrollable(container(render(i18n, theme, items, source)).padding([6, 7]))
            .direction(scrollable::Direction::Vertical(
                scrollable::Scrollbar::new().width(4).scroller_width(4),
            ))
            .height(EDITOR_HEIGHT)
            .width(Length::Fill)
            .into()
    } else {
        let bg = theme.palette().background;
        let syntax_theme = if bg.r + bg.g + bg.b < 1.5 {
            highlighter::Theme::Base16Ocean
        } else {
            highlighter::Theme::InspiredGitHub
        };
        let input = settings_text_editor(&draft.body)
            .id(PROMPT_EDITOR_ID)
            .placeholder(i18n.__("使用 Markdown 编写任务需求"))
            .height(EDITOR_HEIGHT)
            .line_height(1.5)
            .highlight("md", syntax_theme);
        if pending {
            input.into()
        } else {
            input.on_action(|action| event(Event::EditPrompt(action))).into()
        }
    };

    column![
        row![mode("编辑", false), mode("预览", true)].spacing(4),
        body,
        row![
            Space::new().width(Length::Fill),
            button(text(i18n.__("取消")).size(13))
                .padding([7, 12])
                .style(rounded_action_btn_style)
                .on_press_maybe((!pending).then_some(event(Event::CancelPromptEdit))),
            button(text(i18n.__("保存")).size(13))
                .padding([7, 12])
                .style(primary_action_btn_style)
                .on_press_maybe(can_save.then_some(event(Event::SavePrompt))),
        ]
        .spacing(8),
    ]
    .spacing(8)
    .width(Length::Fill)
    .into()
}

fn render<'a>(
    i18n: I18n,
    theme: &Theme,
    items: &'a [markdown::Item],
    source: impl Into<std::borrow::Cow<'a, str>>,
) -> Element<'a, Message> {
    if items.is_empty() {
        let source = source.into();
        return if source.trim().is_empty() {
            muted(i18n.__("暂无描述")).into()
        } else {
            text(source).size(14).line_height(1.55).wrapping(text::Wrapping::WordOrGlyph).into()
        };
    }

    let mut style = markdown::Style::from(theme);
    style.inline_code_font = Font::DEFAULT;
    style.code_block_font = Font::DEFAULT;
    markdown::view(items, markdown::Settings::with_text_size(14, style))
        .map(|url| Message::View(ViewMessage::OpenUrlExternal(url)))
}
