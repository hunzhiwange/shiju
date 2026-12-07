use std::borrow::Cow;

use super::super::style::quiet_action;
use super::{
    TextBlock, activity::time_label, activity_author, attachments, event, heading, icon, muted,
    property_rows, reactions,
};
use crate::app::components::system_settings_common::{
    danger_action_btn_style, icon_svg, primary_action_btn_style, rounded_action_btn_style,
    settings_close_button, settings_divider, settings_modal_card,
    settings_modal_header, settings_muted_text_style, settings_text_editor,
    settings_text_editor_style,
};
use crate::app::i18n::I18n;
use crate::app::{App, Message};
use desktop_assets::assets::Icon;
use desktop_task_board::composer_mode::{ComposerEntry, ComposerMode, mode_switch};
use desktop_task_board::detail::{
    AttachmentLocation, COMMENT_EDIT_INPUT_ID, CommentDraft, CommentEditDraft,
    CommentEditorMenuAction, CommentTarget, Event, ReactionTarget, State, can_manage_comment,
};
use desktop_task_model::Task;
use desktop_ui_controls::overlays::{AboveOverlay, BelowOverlay, PointBelowOverlay};
use desktop_ui_controls::single_line_label::SingleLineLabel;
use desktop_ui_controls::system_settings_common::panels::{
    settings_modal_overlay_with_escape, with_settings_modal_escape,
};
use desktop_ui_controls::system_settings_common::{
    SETTINGS_CONTROL_PADDING, SETTINGS_CONTROL_TEXT_SIZE,
};
use desktop_ui_controls::text_editor_context_menu::{
    TextEditorContextMenuMessages, TextEditorContextMenuState, wrap_with_context_menu,
};
use desktop_ui_controls::text_editor_key_repeat::repeatable_text_editor_binding;
use iced::keyboard::{Key, key::Named};
use iced::widget::{
    Space, button, column, container, row, scrollable, svg, text, text_editor, tooltip,
};
use iced::{Alignment, Border, Color, Element, Font, Length, Shadow, Theme, Vector};
use vw_api_agent_scheduler::{
    AgentSchedulerTaskCommentDto as Comment, AgentSchedulerTaskReplyMode as Mode,
    AgentSchedulerTaskReplySession as Session,
};

const CARD_INSET: f32 = 16.0;
const AVATAR_GAP: f32 = SETTINGS_CONTROL_PADDING[1];
const COMMENT_AVATAR_SIZE: u16 = 26;

#[path = "comment_execution.rs"]
pub(super) mod comment_execution;

#[path = "reply_options.rs"]
mod reply_options;

#[cfg(test)]
#[path = "discussion_tests.rs"]
mod tests;

pub(super) fn composer<'a>(app: &'a App, i18n: I18n, task: &Task) -> Element<'a, Message> {
    let state = &app.task_board.detail;
    if task.archived || task.deleted || state.load_failed {
        return Space::new().into();
    }
    let target = CommentTarget::Task;
    let card = container(composer_body(app, i18n, target.clone()))
        .padding([8.0, CARD_INSET])
        .width(Length::Fill)
        .style(discussion_surface);
    let dismiss_on_outside = state.can_collapse_comment(&target)
        && state.reply_menu_target.as_ref() != Some(&target)
        && state.comment_drafts.get(&target).is_none_or(|draft| {
            !draft.reply.references_open && !draft.reply.model.open
        })
        && comment_editor_menu_position(state, &target).is_none();

    // The empty overlay observes outside presses while the clicked control still receives them.
    PointBelowOverlay::new(card, Space::new())
        .show(dismiss_on_outside)
        .capture_outside_click(false)
        .on_close(event(Event::CollapseComment(target)))
        .into()
}

fn composer_body<'a>(app: &'a App, i18n: I18n, target: CommentTarget) -> Element<'a, Message> {
    let board = &app.task_board;
    let state = &board.detail;
    let inline = matches!(&target, CommentTarget::Reply(_));
    let text_inset = 8.0;
    let placeholder = i18n.__(if inline { "回复…" } else { "添加备注…" });
    let draft = state.comment_drafts.get(&target);
    let pending = state.posting_comment.as_ref() == Some(&target);
    let attach = attachments::trigger(
        i18n,
        !state.write_pending() && state.comment_target_exists(&target),
        Some(target.clone()),
    );
    let upload = attachments::progress(state, i18n, Some(&target));
    let mut layout = row![].spacing(AVATAR_GAP).width(Length::Fill);
    if inline {
        let viewer = board.work_viewer_id.as_deref().unwrap_or(vw_api_transport::id::DEFAULT_USER_ID);
        layout = layout.push(container(avatar(activity_author(app, i18n, viewer))).padding([3, 0]));
    }
    let Some(draft) = draft else {
        let open = button(muted(placeholder).size(SETTINGS_CONTROL_TEXT_SIZE).width(Length::Fill))
            .padding(iced::Padding::from([6.0, 0.0]).left(text_inset))
            .width(Length::Fill)
            .style(quiet_action)
            .on_press_maybe(state.data.is_some().then(|| event(Event::ExpandComment(target))));
        return layout
            .push(
                column![row![open, attach].spacing(6).align_y(Alignment::Center)]
                    .extend(upload)
                    .spacing(6)
                    .width(Length::Fill),
            )
            .into();
    };

    let mode = board.composer_modes.get(ComposerEntry::Reply);
    let can_post = state.can_post(draft) && !draft.reply.model.open && !draft.reply.references_open;
    let can_collapse = state.can_collapse_comment(&target);
    let menu_position = comment_editor_menu_position(state, &target);
    let submit = event(Event::PostComment(target.clone()));
    let collapse = event(Event::CollapseComment(target.clone()));
    let keyboard_submit = submit.clone();
    let keyboard_collapse = collapse.clone();
    let close_menu =
        event(Event::CommentEditorMenu(target.clone(), CommentEditorMenuAction::Close));
    let keyboard_close_menu = close_menu.clone();
    let mut input = settings_text_editor(&draft.body)
        .id(target.editor_id())
        .placeholder(placeholder)
        .min_height(32)
        .max_height(140)
        .padding(iced::Padding::from([SETTINGS_CONTROL_PADDING[0], 0.0]).left(text_inset))
        .line_height(1.4)
        .style(composer_editor)
        .key_binding(repeatable_text_editor_binding(&draft.body, move |press| {
            match press.key.as_ref() {
                Key::Named(Named::Enter) if press.modifiers.command() => {
                    can_post.then(|| text_editor::Binding::Custom(keyboard_submit.clone()))
                }
                Key::Named(Named::Escape) if menu_position.is_some() => {
                    Some(text_editor::Binding::Custom(keyboard_close_menu.clone()))
                }
                Key::Named(Named::Escape) if can_collapse => {
                    Some(text_editor::Binding::Custom(keyboard_collapse.clone()))
                }
                _ => text_editor::Binding::from_key_press(press),
            }
        }));
    let input: Element<'_, Message> = if pending {
        input.into()
    } else {
        let edit_target = target.clone();
        input =
            input.on_action(move |action| event(Event::EditComment(edit_target.clone(), action)));
        let open_target = target.clone();
        let menu_action = |action| event(Event::CommentEditorMenu(target.clone(), action));
        wrap_with_context_menu(
            i18n,
            input,
            TextEditorContextMenuState {
                open: menu_position.is_some(),
                position: menu_position.map(|point| (point.x, point.y)),
            },
            move |point| event(Event::OpenCommentEditorMenu(open_target.clone(), point)),
            TextEditorContextMenuMessages {
                close: close_menu,
                undo: None,
                redo: None,
                copy: menu_action(CommentEditorMenuAction::Copy),
                cut: menu_action(CommentEditorMenuAction::Cut),
                paste: menu_action(CommentEditorMenuAction::Paste),
                delete: menu_action(CommentEditorMenuAction::Delete),
            },
        )
    };

    let mut content = column![input].spacing(6).width(Length::Fill);
    if draft.body.text().trim().chars().count() > 4000 {
        content = content.push(muted(i18n.__("回复最多 4,000 字符。")));
    }
    if !state.reply_selection_current(draft) {
        content = content.push(muted(i18n.__("会话状态已变化，请重新选择发送方式。")));
    }
    if !state.reply_settings_valid(draft) && draft.reply.request.is_none() {
        content = content.push(muted(i18n.__("回复的智能体、模型或引用不可用，请检查高级选项。"))
            .wrapping(text::Wrapping::WordOrGlyph));
    }
    if !draft.file_ids.is_empty() {
        content = content.push(
            row(attachments::for_ids(state, &draft.file_ids).map(|file| {
                row![
                    attachments::chip(i18n, state, file, AttachmentLocation::Draft(target.clone()), true),
                    icon_button(
                        Icon::X,
                        i18n.__("从评论移除附件"),
                        (!state.write_pending()).then(|| event(Event::RemoveCommentAttachment(
                            target.clone(),
                            file.id.clone(),
                        ))),
                    ),
                ]
                .align_y(Alignment::Center)
                .into()
            }))
            .spacing(6)
            .wrap(),
        );
    }
    content = content.extend(upload);
    if mode == ComposerMode::Advanced {
        content = content.push(reply_options::view(
            i18n, &target, draft, state.reply_agent(draft), pending,
        ));
    }
    content = content.extend(reply_options::summary(i18n, draft));
    let mode_control = mode_switch(i18n, mode, !pending, |mode| {
        event(Event::SetReplyComposerMode(mode))
    });
    let delivery = reply_menu(i18n, state, &target, draft);
    let send_label = i18n.__(if pending {
        "正在发送…"
    } else if inline {
        "发送回复"
    } else {
        "发送备注"
    });
    let send = button(icon_svg(Icon::ArrowUp, 16.0).style(move |theme, _| {
        svg::Style {
            color: Some(
                primary_action_btn_style(
                    theme,
                    if can_post { button::Status::Active } else { button::Status::Disabled },
                )
                .text_color,
            ),
        }
    }))
    .padding(8)
    .style(|theme, status| {
        let mut style = primary_action_btn_style(theme, status);
        style.border = style.border.rounded(16);
        style
    })
    .on_press_maybe(can_post.then_some(submit));
    let mut toolbar =
        row![container(delivery).width(Length::Fill)].spacing(6).align_y(Alignment::Center);
    if can_collapse {
        toolbar = toolbar.push(icon_button(Icon::X, i18n.__("收起"), Some(collapse)));
    }
    toolbar = toolbar.push(attach).push(with_tooltip(send, send_label));
    layout.push(content.push(toolbar).push(mode_control)).into()
}

fn comment_editor_menu_position(state: &State, target: &CommentTarget) -> Option<iced::Point> {
    state.comment_editor_menu.as_ref().and_then(|(active, point)| (active == target).then_some(*point))
}

fn reply_menu<'a>(
    i18n: I18n,
    state: &'a State,
    target: &CommentTarget,
    draft: &CommentDraft,
) -> Element<'a, Message> {
    let agent = state.reply_agent(draft);
    let name = agent.map(|agent| {
        draft
            .reply
            .directory
            .as_ref()
            .filter(|_| draft.reply.loaded_agent.as_deref() == Some(agent))
            .and_then(|directory| directory.execution.as_ref())
            .map_or_else(
                || comment_execution::agent_label(i18n, agent),
                |agent| agent.selected.label.clone(),
            )
    });
    let (session, _) = state.reply_session(draft);
    let status = match session {
        Session::Missing => "尚未启动会话",
        Session::Idle => "会话空闲",
        Session::Busy => "运行中",
        Session::Unavailable => "回复会话不可用",
    };
    let selected = state.reply_mode(draft);
    let current = state.reply_selection_current(draft);
    let action =
        i18n.__(if current { mode_label(selected, session) } else { "回复会话不可用" });
    let mut label = row![].spacing(6).align_y(Alignment::Center);
    let caption = match (agent, name.as_deref()) {
        (Some(agent), Some(name)) if selected.is_some() || !current => {
            label = label.push(comment_execution::agent_icon(agent, 14.0));
            format!("{name} · {action}")
        }
        _ => action.to_owned(),
    };
    let trigger = button(
        label
            .push(text(caption).size(12).wrapping(text::Wrapping::WordOrGlyph))
            .push(icon(Icon::ChevronDown)),
    )
    .padding([6, 8])
    .style(rounded_action_btn_style)
    .on_press_maybe(
        (state.posting_comment.as_ref() != Some(target))
            .then(|| event(Event::ToggleReplyMenu(target.clone()))),
    );
    let mut options = column![].spacing(4);
    if let (Some(agent), Some(name)) = (agent, name) {
        options = options.push(
            container(
                row![
                    comment_execution::agent_icon(agent, 18.0),
                    heading(name, 13),
                    muted(i18n.__(status)),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            )
            .padding([7, 9]),
        );
    }
    for mode in [Mode::Start, Mode::Queue, Mode::Restart]
        .into_iter()
        .filter(|mode| state.reply_mode_allowed(draft, *mode))
    {
        let description = match (mode, session) {
            (Mode::Start, Session::Idle) => "在已有会话中继续，结果会回复到讨论。",
            (Mode::Start, _) => "立即启动智能体，结果会回复到讨论。",
            (Mode::Queue, _) => "当前轮结束后，发送这条回复。",
            (Mode::Restart, _) => "停止当前轮，再发送这条回复。",
        };
        options = options.push(mode_option(
            i18n,
            target,
            Some(mode),
            session,
            description,
            selected == Some(mode),
        ));
    }
    if draft.reply.loading_session() {
        options = options.push(muted(i18n.__("加载中…")));
    }
    if agent.is_some() {
        options = options.push(settings_divider());
    }
    let menu = container(options.push(mode_option(
        i18n,
        target,
        None,
        session,
        "回复仅保存在任务讨论中。",
        current && selected.is_none(),
    )))
    .width(300)
    .padding(6)
    .style(menu_surface);
    let menu = with_settings_modal_escape(menu.into(), event(Event::CloseReplyMenu));
    AboveOverlay::new(trigger, menu)
        .show(state.reply_menu_target.as_ref() == Some(target))
        .flip_if_clipped()
        .gap(6.0)
        .on_close(event(Event::CloseReplyMenu))
        .block_background_events(true)
        .into()
}

fn mode_label(mode: Option<Mode>, session: Session) -> &'static str {
    match mode {
        Some(Mode::Start) if session == Session::Idle => "发送到会话",
        Some(Mode::Start) => "发送后开始",
        Some(Mode::Queue) => "本轮结束后开始",
        Some(Mode::Restart) => "停止并重新开始",
        None => "仅评论",
    }
}

fn mode_option(
    i18n: I18n,
    target: &CommentTarget,
    mode: Option<Mode>,
    session: Session,
    description: &str,
    selected: bool,
) -> Element<'static, Message> {
    let label = heading(i18n.__(mode_label(mode, session)), 13).width(Length::Fill);
    let check: Element<'_, Message> =
        if selected { icon(Icon::Check).into() } else { Space::new().width(14).into() };
    button(
        column![
            row![label, check].spacing(8).align_y(Alignment::Center),
            muted(i18n.__(description)).wrapping(text::Wrapping::WordOrGlyph)
        ]
        .spacing(3),
    )
    .width(Length::Fill)
    .padding([7, 9])
    .style(move |theme, status| {
        let mut style = quiet_action(theme, status);
        if selected && status == button::Status::Active {
            style.background = Some(theme.palette().primary.scale_alpha(0.09).into());
        }
        style
    })
    .on_press(event(Event::SelectReplyMode(target.clone(), mode)))
    .into()
}

pub(super) fn activity_entry<'a>(
    app: &'a App,
    i18n: I18n,
    comment: &'a Comment,
    selection: &TextBlock,
) -> Element<'a, Message> {
    container(comment_entry(app, i18n, comment, false, CARD_INSET, false, selection))
        .width(Length::Fill)
        .style(discussion_surface)
        .into()
}

pub(super) fn thread<'a>(
    app: &'a App,
    i18n: I18n,
    task: &Task,
    comment: &'a Comment,
    replies: &[&'a Comment],
    selection: &TextBlock,
) -> Element<'a, Message> {
    let state = &app.task_board.detail;
    let editable = !task.archived && !task.deleted;
    let resolved = comment.resolved_at_ms.is_some();
    let expanded = state.expanded_resolved_threads.contains(&comment.id);
    // Iced's keyed timeline diffs entry roots without checking their widget tags.
    let mut thread = column![].width(Length::Fill);
    if resolved {
        thread = thread.push(resolved_summary(app, i18n, comment, replies, expanded, selection));
        if !expanded {
            return container(thread).width(Length::Fill).style(discussion_surface).into();
        }
        thread = thread.push(settings_divider());
    } else if state.collapsed_comment_threads.contains(&comment.id) {
        thread = thread.push(collapsed_summary(app, i18n, comment, selection));
        return container(thread).width(Length::Fill).style(discussion_surface).into();
    }
    thread = thread.push(comment_entry(app, i18n, comment, editable, CARD_INSET, true, selection));
    for &reply in replies {
        thread = thread.push(settings_divider()).push(comment_entry(
            app,
            i18n,
            reply,
            editable,
            CARD_INSET + 12.0,
            true,
            selection,
        ));
    }
    if editable && !resolved {
        let target = CommentTarget::Reply(comment.id.clone());
        thread = thread
            .push(container(settings_divider()).padding([0.0, CARD_INSET]))
            .push(container(composer_body(app, i18n, target)).padding([6.0, CARD_INSET]));
    }
    container(thread).width(Length::Fill).style(discussion_surface).into()
}

fn collapsed_summary(
    app: &App,
    i18n: I18n,
    root: &Comment,
    selection: &TextBlock,
) -> Element<'static, Message> {
    let author = comment_author(app, i18n, root);
    let state = &app.task_board.detail;
    let timestamp = u64::try_from(root.created_at_ms.0).unwrap_or_default();
    let preview = root.body.trim();
    let preview = if preview.is_empty() {
        root.attachments
            .first()
            .map(String::as_str)
            .or_else(|| {
                attachments::for_ids(state, &root.file_ids).next().map(|file| file.name.as_str())
            })
            .unwrap_or_default()
    } else {
        preview
    };
    let selected = selection.row();
    let name = container(
        selected.single_line(
            SingleLineLabel::new(author.to_string(), 13.0)
                .font(Font { weight: iced::font::Weight::Semibold, ..Font::DEFAULT })
                .shrink(),
        ),
    )
    .max_width(144);
    let time =
        selected.single_line(SingleLineLabel::new(time_label(i18n, timestamp), 12.0).shrink());
    let time = container(time).style(|theme| container::Style {
        text_color: settings_muted_text_style(theme).color,
        ..Default::default()
    });
    let preview = container(selected.single_line(SingleLineLabel::new(preview.to_owned(), 13.0)))
        .style(|theme| container::Style {
            text_color: settings_muted_text_style(theme).color,
            ..Default::default()
        });
    with_tooltip(
        button(
            row![
                comment_avatar_for(root, &author),
                row![name, time, preview].spacing(8).align_y(Alignment::Center).width(Length::Fill),
                container(icon(Icon::ChevronRight)).center_x(30).center_y(30).style(
                    |theme: &Theme| {
                        container::Style {
                            border: Border {
                                color: theme.palette().text.scale_alpha(0.15),
                                width: 1.0,
                                radius: 7.0.into(),
                            },
                            ..Default::default()
                        }
                    }
                ),
            ]
            .spacing(AVATAR_GAP)
            .align_y(Alignment::Center),
        )
        .width(Length::Fill)
        .padding([10.0, CARD_INSET])
        .style(quiet_action)
        .on_press(event(Event::ToggleThread(root.id.clone()))),
        i18n.__("展开讨论"),
    )
}

fn resolved_summary(
    app: &App,
    i18n: I18n,
    root: &Comment,
    replies: &[&Comment],
    expanded: bool,
    selection: &TextBlock,
) -> Element<'static, Message> {
    let mut authors = Vec::new();
    let mut count = 0usize;
    for comment in
        std::iter::once(root).chain(replies.iter().copied()).filter(|comment| !comment.deleted)
    {
        let author = comment_author(app, i18n, comment).into_owned();
        if !authors.contains(&author) {
            authors.push(author);
        }
        count += 1;
        if let Some(turn) = comment.agent_turn.as_ref().filter(|turn| !turn.response.is_empty()) {
            let agent = comment_execution::agent_label(i18n, &turn.agent);
            if !authors.contains(&agent) {
                authors.push(agent);
            }
            count += 1;
        }
    }
    let first_two = authors[..authors.len().min(2)].join(", ");
    let authors = if authors.len() > 2 {
        i18n.format("%s 及其他 %u 人", &[first_two.into(), (authors.len() - 2).into()])
            .expect("valid thread authors label")
    } else {
        first_two
    };
    let label = if count == 1 {
        i18n.format("来自 %s 的 1 条已解决评论", &[authors.into()])
    } else {
        i18n.format("来自 %s 的 %u 条已解决评论", &[authors.into(), count.into()])
    }
    .expect("valid resolved comment count");

    button(
        row![
            icon(Icon::CheckCircle),
            selection.row().muted(label, 13.0, Length::Fill),
            icon(if expanded { Icon::ChevronUp } else { Icon::ChevronDown }),
        ]
        .spacing(9)
        .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .padding([10.0, CARD_INSET])
    .style(quiet_action)
    .on_press(event(Event::ToggleThread(root.id.clone())))
    .into()
}

fn comment_entry<'a>(
    app: &'a App,
    i18n: I18n,
    comment: &'a Comment,
    editable: bool,
    inset: f32,
    in_thread: bool,
    selection: &TextBlock,
) -> Element<'a, Message> {
    let state = &app.task_board.detail;
    let author = comment_author(app, i18n, comment);
    let timestamp = u64::try_from(comment.created_at_ms.0).unwrap_or_default();
    let is_root = comment.reply_to.is_none();
    let selected = selection.row();
    let avatar = comment_avatar_for(comment, &author);
    let author_label = selected.heading(author, 13.0, Length::Shrink);
    let action = (!comment.deleted && (is_root || !in_thread)).then(|| {
        selected.muted(
            i18n.__(if is_root { "添加了备注" } else { "回复了备注" }),
            12.0,
            Length::Shrink,
        )
    });
    let metadata = row![author_label]
        .extend(action)
        .push(selected.muted(time_label(i18n, timestamp), 12.0, Length::Shrink))
        .extend(
            comment.edited_at_ms.map(|_| selected.muted(i18n.__("已编辑"), 12.0, Length::Shrink)),
        )
        .spacing(8)
        .align_y(Alignment::Center)
        .width(Length::Fill)
        .wrap();

    let editable = editable && !comment.deleted;
    let target = ReactionTarget::Comment(comment.id.clone());
    let enabled = editable && !state.write_pending();
    let mut header = row![avatar, metadata]
        .spacing(AVATAR_GAP)
        .align_y(Alignment::Center);
    let collapsible = in_thread && is_root && comment.resolved_at_ms.is_none();
    if editable || collapsible {
        let mut actions = row![].spacing(2).align_y(Alignment::Center);
        if editable {
            actions = actions.push(reactions::trigger(
                i18n,
                state,
                target.clone(),
                &comment.reactions,
                enabled,
            ));
            actions = actions.push(thread_menu(i18n, state, comment, enabled));
        }
        if collapsible {
            actions = actions.push(icon_button(
                Icon::ChevronDown,
                i18n.__("收起讨论"),
                Some(event(Event::ToggleThread(comment.id.clone()))),
            ));
        }
        header = header.push(actions);
    }

    let mut content = column![].spacing(7).width(Length::Fill);
    if let Some(draft) =
        state.comment_edit.as_ref().filter(|draft| draft.id == comment.id && editable)
    {
        content = content.push(edit_comment(i18n, state, draft, comment));
    } else if !comment.body.is_empty() {
        content = content.push(selection.row().formatted(
            comment.body.as_str(),
            14.0,
            Length::Fill,
            Font::DEFAULT,
            1.5.into(),
        ));
    }
    content = content.extend(comment.attachments.iter().map(|link| link_button(link, selection)));
    if !comment.file_ids.is_empty() {
        content = content.push(
            row(attachments::for_ids(state, &comment.file_ids).map(|file| {
                attachments::chip(
                    i18n,
                    state,
                    file,
                    AttachmentLocation::Comment(comment.id.clone()),
                    editable,
                )
            }))
            .spacing(5)
            .wrap(),
        );
    }
    if !comment.reactions.is_empty() {
        content = content.push(reactions::chips(i18n, &target, &comment.reactions, enabled).wrap());
    }
    let entry = container(
        column![
            header,
            container(content)
                .padding(iced::Padding::ZERO.left(f32::from(COMMENT_AVATAR_SIZE) + AVATAR_GAP)),
        ]
        .spacing(8),
    )
    .padding([11.0, inset])
    .width(Length::Fill);
    let Some(turn) = comment.agent_turn.as_ref() else { return entry.into() };

    column![
        entry,
        comment_execution::view(app, i18n, &comment.id, turn),
    ]
    .width(Length::Fill)
    .into()
}

fn comment_author<'a>(app: &'a App, i18n: I18n, comment: &'a Comment) -> Cow<'a, str> {
    if comment.deleted {
        Cow::Borrowed(i18n.__("评论已删除"))
    } else if let Some(result) = &comment.agent_comment {
        Cow::Owned(comment_execution::agent_label(i18n, &result.agent))
    } else {
        Cow::Borrowed(activity_author(app, i18n, &comment.author))
    }
}

fn comment_avatar_for(comment: &Comment, name: &str) -> Element<'static, Message> {
    match comment.agent_comment.as_ref().filter(|_| !comment.deleted) {
        Some(result) => comment_execution::agent_avatar(&result.agent),
        None => comment_avatar(name, comment.deleted),
    }
}

fn thread_menu(
    i18n: I18n,
    state: &State,
    comment: &Comment,
    enabled: bool,
) -> Element<'static, Message> {
    let show = state.thread_menu.as_ref() != Some(&comment.id);
    let toggle = |show| event(Event::ShowThreadMenu { id: comment.id.clone(), show });
    let trigger =
        icon_button(Icon::DotsThreeHorizontal, i18n.__("评论操作"), enabled.then(|| toggle(show)));
    if show {
        return trigger;
    }
    let reply_to = CommentTarget::Reply(comment.reply_to.as_ref().unwrap_or(&comment.id).clone());
    let mut actions = column![].spacing(2);
    if state.comment_target_exists(&reply_to) {
        actions = actions.push(thread_action(
            Icon::ChatTextFill,
            i18n.__("回复"),
            event(Event::ExpandComment(reply_to)),
        ));
    }
    actions = actions.push(thread_action(
        Icon::EmojiSmile,
        i18n.__("添加表情回应"),
        event(Event::ShowReactionPicker {
            target: ReactionTarget::Comment(comment.id.clone()),
            show: true,
        }),
    ));
    let owned = can_manage_comment(comment);
    if owned && state.comment_edit.is_none() {
        actions = actions.push(thread_action(
            Icon::Pencil,
            i18n.__("编辑"),
            event(Event::StartCommentEdit(comment.id.clone())),
        ));
    }
    actions = actions.push(settings_divider());
    if comment.reply_to.is_none() {
        let resolved = comment.resolved_at_ms.is_some();
        let (glyph, label) = if resolved {
            (Icon::ArrowCounterClockwise, i18n.__("重新打开讨论"))
        } else {
            (Icon::CheckCircle, i18n.__("解决讨论"))
        };
        actions = actions.push(thread_action(
            glyph,
            label,
            event(Event::SetThreadResolved { id: comment.id.clone(), resolved: !resolved }),
        ));
    }
    actions = actions.push(thread_action(
        Icon::Plus,
        i18n.__("从这条评论创建子任务"),
        event(Event::CreateSubtaskFromComment(comment.id.clone())),
    )).push(thread_action(
        Icon::Plus,
        i18n.__("从回复生成计划"),
        event(Event::CreatePlanFromComment(comment.id.clone())),
    ));
    if owned {
        actions = actions.push(settings_divider()).push(thread_action(
            Icon::Trash,
            i18n.__("删除"),
            event(Event::AskDeleteComment(comment.id.clone())),
        ));
    }
    let menu = scrollable(actions).height(Length::Shrink).direction(
        scrollable::Direction::Vertical(scrollable::Scrollbar::new().width(4).scroller_width(4)),
    );
    BelowOverlay::new(trigger, property_rows::picker_panel(menu, 232.0))
        .show(true)
        .align_right(true)
        .within_window()
        .gap(6.0)
        .dismiss_on_escape()
        .on_close(toggle(false))
        .into()
}

fn thread_action(glyph: Icon, label: &'static str, message: Message) -> Element<'static, Message> {
    let danger = glyph == Icon::Trash;
    let glyph = if danger {
        icon_svg(glyph, 14.0).style(|theme, _| svg::Style {
            color: Some(theme.extended_palette().danger.base.color),
        })
    } else {
        icon(glyph)
    };
    button(
        row![glyph, text(label).size(13).width(Length::Fill).wrapping(text::Wrapping::WordOrGlyph)]
            .spacing(8)
            .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .padding([6, 8])
    .style(move |theme, status| {
        let mut style = quiet_action(theme, status);
        if danger {
            style.text_color = theme.extended_palette().danger.base.color;
        }
        style
    })
    .on_press(message)
    .into()
}

fn edit_comment<'a>(
    i18n: I18n,
    state: &State,
    draft: &'a CommentEditDraft,
    comment: &Comment,
) -> Element<'a, Message> {
    let enabled = !state.write_pending() && can_manage_comment(comment);
    let can_save = enabled && draft.can_save(comment);
    let input = settings_text_editor(&draft.editor)
        .id(COMMENT_EDIT_INPUT_ID)
        .placeholder(i18n.__("编辑评论"))
        .min_height(58)
        .max_height(168)
        .line_height(1.5);
    let input = if enabled {
        input.on_action(|action| event(Event::CommentEditAction(action))).key_binding(
            repeatable_text_editor_binding(&draft.editor, move |press| match press.key.as_ref() {
                Key::Named(Named::Escape) => {
                    Some(text_editor::Binding::Custom(event(Event::CancelCommentEdit)))
                }
                Key::Named(Named::Enter) if press.modifiers.command() => {
                    can_save.then(|| text_editor::Binding::Custom(event(Event::SaveCommentEdit)))
                }
                _ => text_editor::Binding::from_key_press(press),
            }),
        )
    } else {
        input
    };
    let mut content = column![input].spacing(8);
    if draft.original_body != comment.body {
        content = content.push(muted(i18n.__("评论已更新，请取消后重新编辑。")));
    } else if draft.editor.text().trim().chars().count() > 4000 {
        content = content.push(muted(i18n.__("回复最多 4,000 字符。")));
    }
    content
        .push(
            container(
                row![
                    button(text(i18n.__("取消")).size(13))
                        .padding([6, 10])
                        .style(rounded_action_btn_style)
                        .on_press_maybe(
                            (!state.write_pending()).then(|| event(Event::CancelCommentEdit))
                        ),
                    button(text(i18n.__("保存")).size(13))
                        .padding([6, 10])
                        .style(primary_action_btn_style)
                        .on_press_maybe(can_save.then(|| event(Event::SaveCommentEdit))),
                ]
                .spacing(7),
            )
            .align_right(Length::Fill),
        )
        .into()
}

pub(super) fn delete_modal<'a>(
    state: &State,
    i18n: I18n,
    base: Element<'a, Message>,
) -> Element<'a, Message> {
    let close = event(Event::CancelDeleteComment);
    let pending = state.write_pending();
    let can_delete = !pending
        && state
            .deleting_comment
            .as_ref()
            .and_then(|id| state.comment(id))
            .is_some_and(can_manage_comment);
    let card = settings_modal_card(
        column![
            settings_modal_header(
                heading(i18n.__("删除评论"), 17),
                settings_close_button(close.clone())
            ),
            muted(i18n.__("此操作会永久删除这条评论。讨论中的其他回复会保留。"))
                .size(14)
                .wrapping(text::Wrapping::WordOrGlyph),
            settings_divider(),
            container(
                row![
                    button(text(i18n.__("取消")).size(13))
                        .padding([7, 12])
                        .style(rounded_action_btn_style)
                        .on_press_maybe((!pending).then(|| close.clone())),
                    button(text(i18n.__("删除")).size(13))
                        .padding([7, 12])
                        .style(danger_action_btn_style)
                        .on_press_maybe(can_delete.then(|| event(Event::ConfirmDeleteComment))),
                ]
                .spacing(8)
            )
            .align_right(Length::Fill),
        ]
        .spacing(14),
    )
    .width(Length::Fill)
    .max_width(420);
    settings_modal_overlay_with_escape(base, close, card)
}

fn comment_avatar<'a>(name: &str, deleted: bool) -> Element<'a, Message> {
    if deleted {
        container(icon(Icon::Trash)).center(f32::from(COMMENT_AVATAR_SIZE)).into()
    } else {
        avatar(name)
    }
}

fn avatar<'a>(name: &str) -> Element<'a, Message> {
    avatar_with_size(name, COMMENT_AVATAR_SIZE)
}

pub(in crate::app::views::task_board) fn avatar_with_size<'a>(name: &str, size: u16) -> Element<'a, Message> {
    let initial = name.chars().next().unwrap_or('?').to_uppercase().to_string();
    container(heading(initial, if size < 24 { 10 } else { 12 }))
        .center_x(f32::from(size))
        .center_y(f32::from(size))
        .style(move |theme: &Theme| container::Style {
            text_color: Some(theme.palette().text),
            background: Some(theme.palette().primary.scale_alpha(0.16).into()),
            border: Border::default().rounded(f32::from(size) / 2.0),
            ..Default::default()
        })
        .into()
}

fn link_button<'a>(link: &'a String, selection: &TextBlock) -> Element<'a, Message> {
    use crate::app::message::ViewMessage;
    button(
        row![icon(Icon::Link45Deg), selection.row().text(link.as_str(), 12.0, Length::Fill)]
            .spacing(6)
            .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .padding([4, 6])
    .style(quiet_action)
    .on_press(Message::View(ViewMessage::OpenUrlExternal(link.clone())))
    .into()
}

fn icon_button(
    glyph: Icon,
    label: &'static str,
    message: Option<Message>,
) -> Element<'static, Message> {
    let opacity = if message.is_some() { 0.85 } else { 0.36 };
    with_tooltip(
        button(icon_svg(glyph, 16.0).style(move |theme, _| svg::Style {
            color: Some(theme.palette().text.scale_alpha(opacity)),
        }))
        .padding(8)
        .style(quiet_action)
        .on_press_maybe(message),
        label,
    )
}

pub(in crate::app::views::task_board) fn with_tooltip<'a>(
    control: impl Into<Element<'a, Message>>,
    label: &'static str,
) -> Element<'a, Message> {
    with_tooltip_at(control, label, tooltip::Position::Top)
}

pub(super) fn with_tooltip_at<'a>(
    control: impl Into<Element<'a, Message>>,
    label: &'static str,
    position: tooltip::Position,
) -> Element<'a, Message> {
    let content = container(text(label).size(12))
        .padding([4, 7])
        .style(desktop_ui_controls::system_settings_common::icons::icon_btn_tooltip_style);
    tooltip(control, content, position).gap(5).padding(0).into()
}

fn composer_editor(theme: &Theme, status: text_editor::Status) -> text_editor::Style {
    let mut style = settings_text_editor_style(theme, status);
    style.background = Color::TRANSPARENT.into();
    style.border = Border::default();
    style.placeholder = theme.palette().text.scale_alpha(0.64);
    style
}

fn discussion_surface(theme: &Theme) -> container::Style {
    let palette = theme.extended_palette();
    container::Style {
        background: Some(palette.background.base.color.into()),
        border: Border {
            color: palette.background.base.text.scale_alpha(0.12),
            width: 1.0,
            radius: 10.0.into(),
        },
        shadow: Shadow {
            color: Color::BLACK.scale_alpha(0.06),
            offset: Vector::new(0.0, 1.0),
            blur_radius: 3.0,
        },
        ..Default::default()
    }
}

fn menu_surface(theme: &Theme) -> container::Style {
    container::Style {
        background: Some(theme.extended_palette().background.base.color.into()),
        border: Border {
            color: theme.palette().text.scale_alpha(0.2),
            width: 1.0,
            radius: 10.0.into(),
        },
        shadow: Shadow {
            color: Color::BLACK.scale_alpha(0.22),
            offset: Vector::new(0.0, 4.0),
            blur_radius: 14.0,
        },
        ..Default::default()
    }
}
