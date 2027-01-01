use super::{event, heading, muted, property_rows, toolbar};
use crate::app::components::markdown_editor::{self, MarkdownFormat, PreviewDocument};
use crate::app::components::system_settings_common::{
    icon_svg, primary_action_btn_style, rounded_action_btn_style, settings_close_button,
    settings_modal_card, settings_modal_header, settings_panel_style,
    settings_segment_button_style,
};
use crate::app::i18n::I18n;
use crate::app::message::{PreviewMessage, TaskBoardMessage, ViewMessage};
use crate::app::views::task_board::color_menu::{
    DEFAULT_COLOR, color_picker_panel, palette_button, palette_color,
};
use crate::app::views::task_board::style::{muted_icon, quiet_action, toolbar_icon_button};
use crate::app::{App, Message};
use desktop_assets::assets::Icon;
use desktop_chat_input::input_panel::composer::{ComposerAppearance, ComposerEditor};
use desktop_task_board::creation::DraftAttachment;
use desktop_task_board::detail::{
    AttachmentPasteTarget, Event, FORM_PROMPT_EDITOR_ID, PROMPT_EDITOR_ID,
    PROMPT_IMAGE_ATTACHMENT_PREFIX, PromptContextMenuEvent, PromptDraft, PromptEditorEvent,
    PromptImage, PromptToolbarMenu, State,
};
use desktop_task_model::Task;
use desktop_ui_controls::overlays::PointBelowOverlay;
use desktop_ui_controls::selectable_text::markdown_selection::{
    FragmentStyle, selectable_readonly_text_with_style,
};
use desktop_ui_controls::system_settings_common::panels::settings_modal_overlay_with_escape;
use desktop_ui_controls::text_editor_context_menu::{
    TextEditorContextMenuMessages, TextEditorContextMenuState, history_shortcut,
    wrap_with_context_menu,
};
use desktop_ui_controls::text_editor_key_repeat::repeatable_text_editor_binding;
use desktop_ui_controls::tooltip::tooltip_dark_style;
use iced::keyboard::{Key, key::Named};
use iced::widget::markdown::HeadingLevel;
use iced::widget::{
    Space, button, column, container, mouse_area, responsive, row, scrollable, text,
    text_editor, tooltip,
};
use iced::{Alignment, Color, Element, Font, Length, Point, Theme};
use vw_api_agent_scheduler::AgentSchedulerTaskAttachmentDto;

const TOOL_ICON_SIZE: f32 = 14.0;
const TOOL_ICON_SLOT: f32 = 16.0;
const FORMAT_BUTTON_PADDING: f32 = 7.0;
const TABLE_GRID_SIZE: u8 = 6;
const TABLE_CELL_SIZE: u32 = 22;
const HEADING_LEVELS: [(HeadingLevel, &str); 6] = [
    (HeadingLevel::H1, "一级标题"),
    (HeadingLevel::H2, "二级标题"),
    (HeadingLevel::H3, "三级标题"),
    (HeadingLevel::H4, "四级标题"),
    (HeadingLevel::H5, "五级标题"),
    (HeadingLevel::H6, "六级标题"),
];

pub(super) fn view<'a>(app: &'a App, i18n: I18n, task: &'a Task) -> Element<'a, Message> {
    let state = &app.task_board.detail;
    let theme = &app.appearance.app_theme;
    let body = render(
        i18n,
        theme,
        true,
        Some((&state.prompt_images, |id| event(Event::LoadPromptImage(id)))),
        Some(&state.project),
        &state.prompt_markdown.document,
        task.prompt.as_str(),
        (!state.write_pending() && !task.archived && !task.deleted && state.prompt_draft.is_none())
            .then_some(|toggle| event(Event::TogglePromptTask(toggle))),
    );
    container(body).width(Length::Fill).into()
}

type EditorMessage = fn(PromptEditorEvent) -> Message;
type PromptImageLoader = fn(String) -> Message;

struct EditorField<'a> {
    body: &'a text_editor::Content,
    preview: Option<&'a PreviewDocument>,
    menu: Option<PromptToolbarMenu>,
    context_menu: TextEditorContextMenuState,
    text_color: Option<&'a str>,
    detail: Option<&'a State>,
    draft_files: &'a [DraftAttachment],
    prompt_images: Option<(&'a std::collections::HashMap<String, PromptImage>, PromptImageLoader)>,
    project: Option<&'a str>,
    id: &'static str,
    placeholder: &'static str,
    height: Length,
    enabled: bool,
    on_paste: Option<Message>,
    attach_action: Option<Element<'a, Message>>,
}

pub(in crate::app::views::task_board) fn form_editor<'a>(
    app: &'a App,
    edit: bool,
    height: f32,
    placeholder: &'static str,
) -> Element<'a, Message> {
    let (body, toolbar) = form_editor_parts(app, edit, height.into(), placeholder, None);
    let mut column = column![toolbar, body].spacing(8).width(Length::Fill);
    if edit {
        let board = &app.task_board;
        let matching_detail = board.task_board_viewing_logs.as_ref().filter(|task| {
            board.task_board_editing_task_id.as_deref() == Some(task.id.as_str())
                && board.detail.task_id == task.id
                && app.board_project().as_deref()
                    == Some(board.detail.project.as_str())
        });
        let i18n = I18n::new(app.general_settings.desktop_locale);
        if let Some(progress) =
            matching_detail.and_then(|_| super::attachments::progress(&board.detail, i18n, None))
        {
            column = column.push(progress);
        }
        let can_drop = matching_detail.is_some_and(|task| {
            !task.archived
                && !task.deleted
                && !board.detail.load_failed
                && board.detail.data.is_some()
        });
        return super::super::drop_zone::detail_zone(
            column,
            10.0,
            can_drop.then_some(AttachmentPasteTarget::FormPrompt),
        );
    }
    column.into()
}

pub(in crate::app::views::task_board) fn create_composer_editor<'a>(
    app: &'a App,
    placeholder: &'static str,
    appearance: Option<&ComposerAppearance<'_>>,
) -> (Element<'a, Message>, Element<'a, Message>) {
    let (body, toolbar) = form_editor_parts(app, false, Length::Fill, placeholder, appearance);
    let body = if appearance.is_none() && app.task_board.form_prompt.preview.is_some() {
        container(body).style(settings_panel_style).into()
    } else {
        body
    };
    (body, toolbar)
}

fn form_editor_parts<'a>(
    app: &'a App,
    edit: bool,
    height: Length,
    placeholder: &'static str,
    appearance: Option<&ComposerAppearance<'_>>,
) -> (Element<'a, Message>, Element<'a, Message>) {
    let board = &app.task_board;
    let current = board.task_board_viewing_logs.as_ref().filter(|task| {
        edit && board.task_board_editing_task_id.as_deref() == Some(task.id.as_str())
    });
    let detail = current
        .filter(|task| {
            board.detail.task_id == task.id
                && app.board_project().as_deref()
                    == Some(board.detail.project.as_str())
        })
        .map(|_| &board.detail);
    let enabled = if edit {
        current.is_some_and(|task| !task.archived && !task.deleted) && !board.detail.write_pending()
    } else {
        !board.create.submitting
            && board.create.ai.as_ref().is_none_or(|ai| !ai.model.open && ai.generation.is_none())
    };
    let i18n = I18n::new(app.general_settings.desktop_locale);
    let attach_action = (!edit && !cfg!(target_arch = "wasm32")).then(|| {
        let can_pick = enabled && board.create.attachment_request.is_none();
        let trigger = format_tooltip(
            tool_button(Icon::Paperclip, false).on_press_maybe(can_pick.then(|| {
                TaskBoardMessage::Creation(desktop_task_board::creation::Event::PickAttachments)
                    .into()
            })),
            i18n.__("添加附件"),
        );
        if can_pick {
            desktop_chat_input::input_panel::composer::focusable_trigger(
                trigger,
                desktop_task_board::creation::ATTACHMENT_BUTTON_ID.into(),
                TaskBoardMessage::Creation(desktop_task_board::creation::Event::PickAttachments)
                    .into(),
            )
        } else {
            trigger
        }
    });
    let on_paste = if edit {
        enabled.then_some(Message::PasteShortcut)
    } else {
        Some(TaskBoardMessage::Creation(desktop_task_board::creation::Event::Paste).into())
    };
    let prompt_images = if edit {
        detail.map(|state| {
            (&state.prompt_images, (|id| event(Event::LoadPromptImage(id))) as PromptImageLoader)
        })
    } else {
        Some((
            &board.create.prompt_images,
            (|id| {
                TaskBoardMessage::Creation(
                    desktop_task_board::creation::Event::LoadDraftPromptImage(id),
                )
                .into()
            }) as PromptImageLoader,
        ))
    };
    editor_parts(
        i18n,
        &app.appearance.app_theme,
        EditorField {
            body: &board.task_board_prompt_editor,
            preview: board.form_prompt.preview.as_ref(),
            menu: board.form_prompt.toolbar_menu,
            context_menu: board.form_prompt.context_menu.menu,
            text_color: board.form_prompt.text_color.as_deref(),
            detail,
            draft_files: if edit { &[] } else { board.create.attachments.as_slice() },
            prompt_images,
            project: if edit {
                app.board_project().as_deref()
            } else {
                board.create.project_path.as_deref().or(app.board_project().as_deref())
            },
            id: FORM_PROMPT_EDITOR_ID,
            placeholder,
            height,
            enabled,
            on_paste,
            attach_action,
        },
        |event| TaskBoardMessage::FormPrompt(event).into(),
        appearance,
    )
}

pub(super) fn modal<'a>(
    app: &'a App,
    i18n: I18n,
    draft: &'a PromptDraft,
    base: Element<'a, Message>,
) -> Element<'a, Message> {
    let state = &app.task_board.detail;
    let pending = state.write_pending();
    let can_save = !pending && !draft.body.text().trim().is_empty();
    let close = event(Event::CancelPromptEdit);
    let dismiss = if draft.context_menu.menu.open {
        event(Event::PromptContextMenu(PromptContextMenuEvent::Close))
    } else if draft.toolbar_menu.is_some() {
        event(Event::SetPromptToolbarMenu(None))
    } else {
        close.clone()
    };
    let dialog = responsive(move |size| {
        let width = (size.width - 32.0).clamp(1.0, 780.0);
        let height = (size.height - 32.0).clamp(1.0, 560.0);
        let header = settings_modal_header(
            heading(i18n.__("编辑任务需求"), 17),
            row((!pending).then(|| settings_close_button(close.clone()))),
        );
        let editor = editor_field(
            i18n,
            &app.appearance.app_theme,
            EditorField {
                body: &draft.body,
                preview: draft.preview.as_ref(),
                menu: draft.toolbar_menu,
                context_menu: draft.context_menu.menu,
                text_color: draft.text_color.as_deref(),
                detail: Some(state),
                draft_files: &[],
                prompt_images: Some((&state.prompt_images, |id| event(Event::LoadPromptImage(id)))),
                project: Some(&state.project),
                id: PROMPT_EDITOR_ID,
                placeholder: i18n.__("使用 Markdown 编写任务需求"),
                height: (height - 170.0).clamp(120.0, 370.0).into(),
                enabled: !pending,
                on_paste: (!pending)
                    .then(|| event(Event::PasteIntoTarget(AttachmentPasteTarget::PromptModal))),
                attach_action: None,
            },
            detail_editor_message,
        );
        let upload = super::attachments::progress(state, i18n, None)
            .map(|progress| container(progress).padding([0, 7]).width(Length::Fill));
        let footer = row![
            Space::new().width(Length::Fill),
            button(text(i18n.__("取消")).size(13))
                .padding([7, 12])
                .style(rounded_action_btn_style)
                .on_press_maybe((!pending).then(|| close.clone())),
            button(text(i18n.__("保存")).size(13))
                .padding([7, 12])
                .style(primary_action_btn_style)
                .on_press_maybe(can_save.then_some(event(Event::SavePrompt))),
        ]
        .spacing(8);
        let card = settings_modal_card(
            column![
                container(header).padding([0, 7]).width(Length::Fill),
                editor_scroll(container(editor).padding([0, 7]).width(Length::Fill))
                    .height(Length::Fill),
            ]
            .extend(upload.map(Element::from))
            .push(container(footer).padding([0, 7]).width(Length::Fill))
            .spacing(12)
            .height(Length::Fill),
        )
        .width(width)
        .height(height);
        let can_drop = !state.load_failed && state.data.is_some();
        let card = super::super::drop_zone::detail_zone(
            card,
            14.0,
            can_drop.then_some(AttachmentPasteTarget::PromptModal),
        );
        container(card).center_x(Length::Fill).center_y(Length::Fill).into()
    });
    settings_modal_overlay_with_escape(base, dismiss, dialog)
}

fn detail_editor_message(action: PromptEditorEvent) -> Message {
    event(match action {
        PromptEditorEvent::Edit(action) => Event::EditPrompt(action),
        PromptEditorEvent::ContextMenu(action) => Event::PromptContextMenu(action),
        PromptEditorEvent::Format(format) => Event::FormatPrompt(format),
        PromptEditorEvent::SetMenu(menu) => Event::SetPromptToolbarMenu(menu),
        PromptEditorEvent::EditTextColor(color) => Event::EditPromptTextColor(color),
        PromptEditorEvent::Preview(preview) => Event::PreviewPrompt(preview),
        PromptEditorEvent::ToggleTask(toggle) => Event::ToggleDraftTask(toggle),
        PromptEditorEvent::InsertImage(id) => Event::InsertPromptImage(id),
    })
}

fn editor_field<'a>(
    i18n: I18n,
    theme: &Theme,
    field: EditorField<'a>,
    send: EditorMessage,
) -> Element<'a, Message> {
    let (body, toolbar) = editor_parts(i18n, theme, field, send, None);
    column![toolbar, body].spacing(8).width(Length::Fill).into()
}

fn editor_parts<'a>(
    i18n: I18n,
    theme: &Theme,
    field: EditorField<'a>,
    send: EditorMessage,
    appearance: Option<&ComposerAppearance<'_>>,
) -> (Element<'a, Message>, Element<'a, Message>) {
    let showing_preview = field.preview.is_some();
    let mode = |glyph, label, preview| {
        let selected = preview == showing_preview;
        format_tooltip(
            tool_button(glyph, selected).on_press_maybe(
                (field.enabled && !selected).then_some(send(PromptEditorEvent::Preview(preview))),
            ),
            i18n.__(label),
        )
    };
    let body: Element<'a, Message> = if let Some(document) = field.preview {
        let preview = render(
            i18n,
            theme,
            field.detail.is_some(),
            field.prompt_images,
            field.project,
            document,
            field.body.text(),
            field.enabled.then_some(move |toggle| send(PromptEditorEvent::ToggleTask(toggle))),
        );
        editor_scroll(container(preview).padding([6, 7]))
            .height(field.height)
            .width(Length::Fill)
            .into()
    } else {
        let context_menu = move |action| send(PromptEditorEvent::ContextMenu(action));
        let menu_open = field.context_menu.open;
        let on_paste = field.on_paste.clone();
        let binding = move |press: text_editor::KeyPress| {
            if menu_open && press.key.as_ref() == Key::Named(Named::Escape) {
                return Some(text_editor::Binding::Custom(context_menu(
                    PromptContextMenuEvent::Close,
                )));
            }
            if let Some(redo) = history_shortcut(&press) {
                let event =
                    if redo { PromptContextMenuEvent::Redo } else { PromptContextMenuEvent::Undo };
                return Some(text_editor::Binding::Custom(context_menu(event)));
            }
            if let Some(paste) = &on_paste
                && matches!(press.status, text_editor::Status::Focused { .. })
                && matches!(press.key.as_ref(), Key::Character(c) if c.eq_ignore_ascii_case("v"))
                && (press.modifiers.control() || press.modifiers.command())
                && !press.modifiers.alt()
            {
                return Some(text_editor::Binding::Custom(paste.clone()));
            }
            MarkdownFormat::from_key_press(&press.key, press.modifiers)
                .map(|format| text_editor::Binding::Custom(send(PromptEditorEvent::Format(format))))
                .or_else(|| text_editor::Binding::from_key_press(press))
        };
        let edit = move |action| send(PromptEditorEvent::Edit(action));
        let input = if let Some(appearance) = appearance {
            let composer = ComposerEditor::new(field.body).fill_height();
            let input = composer
                .plain_field(appearance, !field.enabled)
                .id(field.id)
                .placeholder(field.placeholder);
            let input = if field.enabled {
                input.on_action(edit).key_binding(composer.key_binding(binding))
            } else {
                input
            };
            composer.view(input.into())
        } else {
            let input = markdown_editor::source_editor(field.body, theme, Some(field.id.into()))
                .placeholder(field.placeholder)
                .height(field.height);
            let input = if field.enabled {
                input
                    .on_action(edit)
                    .key_binding(repeatable_text_editor_binding(field.body, binding))
            } else {
                input
            };
            input.into()
        };
        if field.enabled {
            let input = wrap_with_context_menu(
                i18n,
                input,
                field.context_menu,
                move |point| context_menu(PromptContextMenuEvent::Open(point)),
                TextEditorContextMenuMessages {
                    editor: field.body,
                    close: context_menu(PromptContextMenuEvent::Close),
                    undo: Some(context_menu(PromptContextMenuEvent::Undo)),
                    redo: Some(context_menu(PromptContextMenuEvent::Redo)),
                    copy: context_menu(PromptContextMenuEvent::Copy),
                    cut: context_menu(PromptContextMenuEvent::Cut),
                    paste: context_menu(PromptContextMenuEvent::Paste),
                    delete: context_menu(PromptContextMenuEvent::Delete),
                },
            );
            let anchor = match field.menu {
                Some(PromptToolbarMenu::Selection(point)) => Some(point),
                _ => None,
            };
            markdown_editor::selection_bar(
                input,
                anchor,
                false,
                || selection_tools(i18n, send),
                move |point| send(PromptEditorEvent::SetMenu(point.map(PromptToolbarMenu::Selection))),
            )
        } else {
            input
        }
    };
    let files = field
        .detail
        .and_then(|state| state.data.as_ref())
        .map(|detail| detail.attachments.as_slice())
        .unwrap_or_default();
    let format_tools = if showing_preview {
        Space::new().width(Length::Fill).into()
    } else {
        format_toolbar(
            i18n,
            field.enabled,
            field.menu,
            field.text_color,
            files,
            field.draft_files,
            send,
        )
    };
    let toolbar = row![format_tools]
        .extend(field.attach_action)
        .push(mode(Icon::Pencil, "编辑", false))
        .push(mode(Icon::Eye, "预览", true))
        .spacing(2)
        .align_y(Alignment::Start)
        .width(Length::Fill);
    (body, toolbar.into())
}

fn editor_scroll<'a>(
    content: impl Into<Element<'a, Message>>,
) -> scrollable::Scrollable<'a, Message> {
    scrollable(content).direction(scrollable::Direction::Vertical(
        scrollable::Scrollbar::new().width(4).scroller_width(4),
    ))
}

fn selection_tools(i18n: I18n, send: EditorMessage) -> Element<'static, Message> {
    use MarkdownFormat::*;
    let actions = [
        (Heading(HeadingLevel::H2), Icon::Type, "二级标题"),
        (Bold, Icon::TypeBold, "加粗"),
        (Italic, Icon::TypeItalic, "斜体"),
        (Underline, Icon::TypeUnderline, "下划线"),
        (Strikethrough, Icon::TypeStrikethrough, "删除线"),
        (Highlight, Icon::PaintBucket, "高亮"),
        (TaskList, Icon::ListTask, "任务列表"),
        (Link, Icon::Link45Deg, "链接"),
    ];
    row(actions.into_iter().map(|(format, glyph, label)| {
        let control = tool_button(glyph, false)
            .padding(6)
            .on_press(send(PromptEditorEvent::Format(format)));
        format_tooltip(control, i18n.__(label))
    }))
    .wrap()
    .into()
}

fn format_toolbar<'a>(
    i18n: I18n,
    enabled: bool,
    menu: Option<PromptToolbarMenu>,
    text_color: Option<&'a str>,
    files: &'a [AgentSchedulerTaskAttachmentDto],
    draft_files: &'a [DraftAttachment],
    send: EditorMessage,
) -> Element<'a, Message> {
    use MarkdownFormat::*;

    let shortcut_prefix = if cfg!(target_os = "macos") { "⌘" } else { "Ctrl+" };
    let emphasis = [
        (Bold, Icon::TypeBold, "加粗", Some("B")),
        (Italic, Icon::TypeItalic, "斜体", Some("I")),
        (Underline, Icon::TypeUnderline, "下划线", Some("U")),
        (Strikethrough, Icon::TypeStrikethrough, "删除线", None),
    ];
    let inline_actions = [
        (Superscript, Icon::Superscript, "上标", None),
        (Subscript, Icon::Subscript, "下标", None),
        (Quote, Icon::Quote, "引用", None),
        (CodeBlock, Icon::Code, "代码块", None),
        (Link, Icon::Link45Deg, "链接", None),
    ];
    let structure_actions = [
        (BulletList, Icon::ListUl, "无序列表", None),
        (OrderedList, Icon::ListOl, "有序列表", None),
        (TaskList, Icon::ListTask, "任务列表", None),
        (Rule, Icon::Dash, "分割线", None),
    ];

    let format_button = |(format, glyph, label, shortcut): (_, _, &str, Option<&str>)| {
        let label = i18n.__(label);
        let hint = shortcut
            .map_or_else(|| label.to_owned(), |key| format!("{label} ({shortcut_prefix}{key})"));
        let control = tool_button(glyph, false)
            .on_press_maybe(enabled.then_some(send(PromptEditorEvent::Format(format))));
        format_tooltip(control, hint)
    };
    row(emphasis.into_iter().map(format_button))
        .push(color_menu(
            i18n,
            enabled,
            enabled && menu == Some(PromptToolbarMenu::TextColor),
            text_color.unwrap_or(DEFAULT_COLOR),
            send,
        ))
        .push(heading_menu(
            i18n,
            enabled,
            enabled && menu == Some(PromptToolbarMenu::Heading),
            send,
        ))
        .extend(inline_actions.into_iter().map(format_button))
        .push(image_menu(
            i18n,
            enabled,
            enabled && menu == Some(PromptToolbarMenu::Image),
            files,
            draft_files,
            send,
        ))
        .push(table_menu(i18n, enabled, menu, send))
        .extend(structure_actions.into_iter().map(format_button))
        .spacing(2)
        .width(Length::Fill)
        .wrap()
        .vertical_spacing(4)
        .into()
}

fn tool_button<'a>(glyph: Icon, selected: bool) -> button::Button<'a, Message> {
    button(container(icon_svg(glyph, TOOL_ICON_SIZE).style(muted_icon)).center(TOOL_ICON_SLOT))
        .padding(FORMAT_BUTTON_PADDING)
        .style(move |theme, status| toolbar_icon_button(theme, status, selected))
}

fn color_menu<'a>(
    i18n: I18n,
    enabled: bool,
    open: bool,
    value: &'a str,
    send: EditorMessage,
) -> Element<'a, Message> {
    let trigger = palette_button(
        i18n.__("文字颜色"),
        open,
        enabled.then_some(send(PromptEditorEvent::SetMenu(Some(PromptToolbarMenu::TextColor)))),
    );
    if !open {
        return trigger;
    }

    let apply =
        palette_color(value).map(|color| send(PromptEditorEvent::Format(text_color_format(color))));
    let footer = row![
        Space::new().width(Length::Fill),
        button(text(i18n.__("应用")).size(13))
            .padding([6, 10])
            .style(primary_action_btn_style)
            .on_press_maybe(apply.clone()),
    ]
    .into();
    let panel = color_picker_panel(
        i18n,
        value,
        move |color| send(PromptEditorEvent::EditTextColor(color)),
        Some(footer),
    );
    editor_popup(trigger, panel, send)
        .on_key_press(move |key, modifiers| match key.as_ref() {
            Key::Named(Named::Escape) => Some(send(PromptEditorEvent::SetMenu(None))),
            Key::Named(Named::Enter) if modifiers.is_empty() => apply.clone(),
            _ => None,
        })
        .into()
}

fn text_color_format(color: Color) -> MarkdownFormat {
    let [red, green, blue, _] = color.into_rgba8();
    MarkdownFormat::TextColor([red, green, blue])
}

fn heading_menu<'a>(
    i18n: I18n,
    enabled: bool,
    open: bool,
    send: EditorMessage,
) -> Element<'a, Message> {
    let icon = text("H")
        .size(TOOL_ICON_SIZE)
        .font(Font { weight: iced::font::Weight::Semibold, ..Font::DEFAULT });
    let trigger = button(container(icon).center(TOOL_ICON_SLOT))
        .padding(FORMAT_BUTTON_PADDING)
        .style(move |theme, status| toolbar_icon_button(theme, status, open))
        .on_press_maybe(
            enabled.then_some(send(PromptEditorEvent::SetMenu(Some(PromptToolbarMenu::Heading)))),
        );
    if !open {
        return format_tooltip(trigger, i18n.__("标题级别"));
    }

    let options = column(HEADING_LEVELS.into_iter().enumerate().map(|(index, (level, label))| {
        button(
            row![muted(format!("H{}", index + 1)), text(i18n.__(label)).size(13)]
                .spacing(10)
                .align_y(Alignment::Center),
        )
        .padding([7, 9])
        .width(Length::Fill)
        .style(quiet_action)
        .on_press(send(PromptEditorEvent::Format(MarkdownFormat::Heading(level))))
        .into()
    }));
    let menu = property_rows::picker_panel(property_rows::options(options, 206.0), 166.0);
    editor_popup(trigger, menu, send)
        .on_key_press(move |key, modifiers| {
            let Key::Character(number) = key.as_ref() else { return None };
            if !modifiers.is_empty() {
                return None;
            }
            let index = number.parse::<usize>().ok()?.checked_sub(1)?;
            let (level, _) = HEADING_LEVELS.get(index)?;
            Some(send(PromptEditorEvent::Format(MarkdownFormat::Heading(*level))))
        })
        .into()
}

fn image_menu<'a>(
    i18n: I18n,
    enabled: bool,
    open: bool,
    files: &'a [AgentSchedulerTaskAttachmentDto],
    draft_files: &'a [DraftAttachment],
    send: EditorMessage,
) -> Element<'a, Message> {
    let mut images = files
        .iter()
        .map(|file| (file.id.as_str(), file.name.as_str()))
        .chain(draft_files.iter().map(|file| (file.id.as_str(), file.name.as_str())))
        .filter(|(_, name)| image_attachment_supported(name))
        .peekable();
    let has_images = images.peek().is_some();
    let insert_link = send(PromptEditorEvent::Format(MarkdownFormat::Image));
    let trigger = tool_button(Icon::Image, open).on_press_maybe(enabled.then(|| {
        if has_images {
            send(PromptEditorEvent::SetMenu(Some(PromptToolbarMenu::Image)))
        } else {
            insert_link.clone()
        }
    }));
    if !open || !has_images {
        return format_tooltip(trigger, i18n.__("插入图片"));
    }

    let menu =
        column![toolbar::command(Icon::Link45Deg, i18n.__("插入图片链接"), Some(insert_link))]
            .extend(images.map(|(id, name)| {
                toolbar::command(
                    Icon::Image,
                    name,
                    Some(send(PromptEditorEvent::InsertImage(id.to_owned()))),
                )
            }))
            .spacing(3);
    editor_popup(
        trigger,
        property_rows::picker_panel(property_rows::options(menu, 240.0), 244.0),
        send,
    )
    .into()
}

fn table_menu<'a>(
    i18n: I18n,
    enabled: bool,
    menu: Option<PromptToolbarMenu>,
    send: EditorMessage,
) -> Element<'a, Message> {
    let select_table_size = move |columns, rows| {
        send(PromptEditorEvent::SetMenu(Some(PromptToolbarMenu::Table { columns, rows })))
    };
    let insert_table = move |columns, rows| {
        send(PromptEditorEvent::Format(MarkdownFormat::Table { columns, rows }))
    };
    let selection = menu.filter(|_| enabled).and_then(|menu| match menu {
        PromptToolbarMenu::Table { columns, rows } => Some((columns, rows)),
        _ => None,
    });
    let trigger = tool_button(Icon::Table, selection.is_some())
        .on_press_maybe(enabled.then_some(select_table_size(2, 2)));
    let Some((columns, rows)) = selection else {
        return format_tooltip(trigger, i18n.__("表格"));
    };

    let grid = column((1..=TABLE_GRID_SIZE).map(|grid_row| {
        row((1..=TABLE_GRID_SIZE).map(|grid_column| {
            let selected = grid_column <= columns && grid_row <= rows;
            mouse_area(
                button(Space::new())
                    .width(TABLE_CELL_SIZE)
                    .height(TABLE_CELL_SIZE)
                    .padding(0)
                    .style(move |theme, status| {
                        let mut style = settings_segment_button_style(theme, status, selected);
                        style.border.radius = 4.0.into();
                        style
                    })
                    .on_press(insert_table(grid_column, grid_row)),
            )
            .on_enter(select_table_size(grid_column, grid_row))
            .into()
        }))
        .spacing(4)
        .into()
    }))
    .spacing(4);
    let dimensions =
        i18n.sprintf("%u 列 × %u 行", &[usize::from(columns).into(), usize::from(rows).into()]);
    let body =
        column![grid, muted(dimensions)].align_x(Alignment::Center).spacing(8).width(Length::Fill);

    editor_popup(trigger, property_rows::picker_panel(body, 172.0), send)
        .on_key_press(move |key, modifiers| {
            if !modifiers.is_empty() {
                return None;
            }
            match key.as_ref() {
                Key::Named(Named::ArrowLeft) => {
                    Some(select_table_size(columns.saturating_sub(1).max(1), rows))
                }
                Key::Named(Named::ArrowRight) => {
                    Some(select_table_size(columns.saturating_add(1).min(TABLE_GRID_SIZE), rows))
                }
                Key::Named(Named::ArrowUp) => {
                    Some(select_table_size(columns, rows.saturating_sub(1).max(1)))
                }
                Key::Named(Named::ArrowDown) => {
                    Some(select_table_size(columns, rows.saturating_add(1).min(TABLE_GRID_SIZE)))
                }
                Key::Named(Named::Enter) => Some(insert_table(columns, rows)),
                _ => None,
            }
        })
        .into()
}

#[cfg(not(target_arch = "wasm32"))]
fn image_attachment_supported(name: &str) -> bool {
    image::ImageFormat::from_path(name).is_ok_and(|format| format.reading_enabled())
}

#[cfg(target_arch = "wasm32")]
fn image_attachment_supported(_name: &str) -> bool {
    false
}

fn editor_popup<'a>(
    trigger: impl Into<Element<'a, Message>>,
    panel: impl Into<Element<'a, Message>>,
    send: EditorMessage,
) -> PointBelowOverlay<'a, Message> {
    PointBelowOverlay::new(trigger, panel)
        .anchor(Point::new(0.0, TOOL_ICON_SLOT + 2.0 * FORMAT_BUTTON_PADDING))
        .gap(4.0)
        .show(true)
        .within_window()
        .capture_keyboard()
        .close_on_target_click(true)
        .on_close(send(PromptEditorEvent::SetMenu(None)))
}

fn format_tooltip<'a>(
    control: button::Button<'a, Message>,
    label: impl text::IntoFragment<'a>,
) -> Element<'a, Message> {
    tooltip(control, text(label).size(12), tooltip::Position::Bottom)
        .gap(5)
        .padding(6)
        .style(tooltip_dark_style)
        .into()
}

fn render<'a>(
    i18n: I18n,
    theme: &Theme,
    wide_line_height: bool,
    prompt_images: Option<(&'a std::collections::HashMap<String, PromptImage>, PromptImageLoader)>,
    project: Option<&'a str>,
    document: &'a PreviewDocument,
    source: impl Into<std::borrow::Cow<'a, str>>,
    on_toggle: Option<impl Fn(markdown_editor::TaskToggle) -> Message + 'a>,
) -> Element<'a, Message> {
    if document.is_empty() {
        let source = source.into();
        return if source.trim().is_empty() {
            muted(i18n.__("暂无描述")).into()
        } else {
            selectable_readonly_text_with_style(
                source,
                FragmentStyle {
                    size: 14.0,
                    color: None,
                    font: Font::DEFAULT,
                    width: Length::Fill,
                    align: text::Alignment::Left,
                },
                &[],
                i18n,
            )
        };
    }

    markdown_editor::selectable_preview(
        document,
        source,
        theme,
        if wide_line_height {
            text::LineHeight::Relative(1.6)
        } else {
            text::LineHeight::default()
        },
        i18n,
        move |url| {
            let id = url.strip_prefix(PROMPT_IMAGE_ATTACHMENT_PREFIX)?;
            let (images, _) = prompt_images?;
            match images.get(id) {
                Some(PromptImage::Ready(handle)) => Some(handle.clone()),
                _ => None,
            }
        },
        move |url| match url.strip_prefix(PROMPT_IMAGE_ATTACHMENT_PREFIX) {
            Some(id) => prompt_images.map_or(Message::None, |(_, load)| load(id.to_owned())),
            None => match project {
                Some(root) => {
                    Message::Preview(Box::new(PreviewMessage::ProjectLink { root: root.to_owned(), url }))
                }
                None => Message::View(Box::new(ViewMessage::OpenUrlExternal(url))),
            },
        },
        crate::app::message::preview::open_markdown_path,
        on_toggle,
    )
}
