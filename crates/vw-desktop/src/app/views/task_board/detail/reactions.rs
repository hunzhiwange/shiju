use super::{discussion, event, muted, property_rows, quiet_action};
use crate::app::components::system_settings_common::{
    icon_svg, settings_divider, settings_text_input,
};
use crate::app::i18n::I18n;
use crate::app::{App, Message};
use desktop_assets::assets::Icon;
use desktop_task_board::detail::{
    Event, REACTION_SCROLL_ID, REACTION_SEARCH_ID, ReactionPicker, ReactionTarget, State,
};
use desktop_task_model::Task;
use desktop_ui_controls::overlays::BelowOverlay;
use iced::widget::{Row, button, column, container, row, scrollable, text};
use iced::{Alignment, Element, Length};
use vw_api_agent_scheduler::{
    AgentSchedulerTaskReactionDto, QUICK_TASK_REACTIONS, TASK_REACTION_GROUPS,
};

type Reaction = AgentSchedulerTaskReactionDto;

pub(super) fn view<'a>(app: &'a App, i18n: I18n, task: &Task) -> Option<Element<'a, Message>> {
    let state = &app.task_board.detail;
    let editable = !task.archived && !task.deleted;
    let enabled = editable && state.data.is_some() && !state.write_pending();
    let saved = state.data.as_ref().map(|data| data.reactions.as_slice()).unwrap_or_default();
    if !editable && saved.is_empty() {
        return None;
    }
    let target = ReactionTarget::Task;
    let mut tools = chips(i18n, &target, saved, enabled);
    if editable {
        tools = tools.push(
            row![
                trigger(i18n, state, target, saved, enabled),
                super::attachments::trigger(i18n, enabled, None),
            ]
            .spacing(2)
            .align_y(Alignment::Center),
        );
    }
    Some(tools.wrap().into())
}

pub(super) fn trigger(
    i18n: I18n,
    state: &State,
    target: ReactionTarget,
    saved: &[Reaction],
    enabled: bool,
) -> Element<'static, Message> {
    let picker = state.reaction_picker.as_ref().filter(|picker| picker.target == target);
    let open = picker.is_some();
    let anchor =
        discussion::with_tooltip(
            button(icon_svg(Icon::EmojiSmile, 16.0).style(super::muted_icon))
                .padding(6)
                .style(move |theme, status| {
                    let mut style = quiet_action(theme, status);
                    if open && status == button::Status::Active {
                        style.background = Some(theme.palette().text.scale_alpha(0.09).into());
                    }
                    style
                })
                .on_press_maybe(enabled.then(|| {
                    event(Event::ShowReactionPicker { target: target.clone(), show: !open })
                })),
            i18n.__("添加表情回应"),
        );
    let Some(picker) = picker else { return anchor };
    let (body, width) = if picker.expanded {
        (expanded_picker(i18n, picker, saved), 340.0)
    } else {
        (quick_picker(i18n, &target, saved), 288.0)
    };
    BelowOverlay::new(anchor, property_rows::picker_panel(body, width))
        .show(true)
        .align_right(matches!(target, ReactionTarget::Comment(_)))
        .within_window()
        .gap(6.0)
        .dismiss_on_escape()
        .on_close(event(Event::ShowReactionPicker { target, show: false }))
        .into()
}

pub(super) fn chips(
    i18n: I18n,
    target: &ReactionTarget,
    saved: &[Reaction],
    enabled: bool,
) -> Row<'static, Message> {
    row(saved.iter().map(|reaction| reaction_chip(i18n, target, reaction, enabled)))
        .spacing(5)
        .align_y(Alignment::Center)
}

fn reaction_chip(
    i18n: I18n,
    target: &ReactionTarget,
    reaction: &Reaction,
    enabled: bool,
) -> Element<'static, Message> {
    let reacted = reaction.reacted;
    discussion::with_tooltip(
        button(
            row![emoji_label(&reaction.emoji, 15.0), text(reaction.count.to_string()).size(12),]
                .spacing(5)
                .align_y(Alignment::Center),
        )
        .padding([4, 8])
        .style(move |theme, status| {
            let mut style = quiet_action(theme, status);
            let ink = if reacted { theme.palette().primary } else { theme.palette().text };
            style.border = iced::Border {
                color: ink.scale_alpha(if reacted { 0.25 } else { 0.10 }),
                width: 1.0,
                radius: 12.0.into(),
            };
            if matches!(status, button::Status::Active | button::Status::Disabled) {
                style.background = Some(ink.scale_alpha(if reacted { 0.12 } else { 0.035 }).into());
            }
            style
        })
        .on_press_maybe(enabled.then(|| reaction_event(target, &reaction.emoji, !reacted))),
        i18n.__(if reacted { "取消表情回应" } else { "添加表情回应" }),
    )
}

fn quick_picker(
    i18n: I18n,
    target: &ReactionTarget,
    saved: &[Reaction],
) -> Element<'static, Message> {
    column![
        emoji_grid(QUICK_TASK_REACTIONS.iter().copied(), target, saved),
        button(text(i18n.__("更多表情…")).size(13).align_x(Alignment::Center).width(Length::Fill))
            .width(Length::Fill)
            .padding([6, 8])
            .style(quiet_action)
            .on_press(event(Event::ExpandReactionPicker)),
    ]
    .spacing(5)
    .into()
}

fn expanded_picker(
    i18n: I18n,
    picker: &ReactionPicker,
    saved: &[Reaction],
) -> Element<'static, Message> {
    let query = picker.query.trim().to_lowercase().replace('_', " ");
    let mut tabs = row![group_tab(
        icon_svg(Icon::Clock, 15.0).style(super::muted_icon),
        i18n.__("常用表情"),
        None,
        query.is_empty() && picker.group.is_none(),
    )]
    .spacing(3);
    for (index, group) in TASK_REACTION_GROUPS.iter().enumerate() {
        if let Some((glyph, _)) = group.emoji.first() {
            tabs = tabs.push(group_tab(
                emoji_label(glyph, 16.0),
                i18n.__(group.label),
                Some(index),
                query.is_empty() && picker.group == Some(index),
            ));
        }
    }

    let mut items = column![].spacing(7);
    let mut shown = false;
    if query.is_empty() && picker.group.is_none() {
        items = items.push(muted(i18n.__("常用表情"))).push(emoji_grid(
            QUICK_TASK_REACTIONS.iter().copied(),
            &picker.target,
            saved,
        ));
        shown = true;
    }
    for (index, group) in TASK_REACTION_GROUPS.iter().enumerate() {
        if query.is_empty() && picker.group.is_some_and(|selected| selected != index) {
            continue;
        }
        let matches = group
            .emoji
            .iter()
            .filter_map(|(glyph, keywords)| {
                query
                    .split_whitespace()
                    .all(|part| glyph.contains(part) || keywords.contains(part))
                    .then_some(*glyph)
            })
            .collect::<Vec<_>>();
        if !matches.is_empty() {
            items = items.push(muted(i18n.__(group.label))).push(emoji_grid(
                matches,
                &picker.target,
                saved,
            ));
            shown = true;
        }
    }
    if !shown {
        items = items.push(muted(i18n.__("没有匹配的表情")));
    }

    let results = container(
        scrollable(container(items).width(Length::Fill).padding([0, 7]))
            .id(REACTION_SCROLL_ID)
            .height(Length::Shrink)
            .direction(scrollable::Direction::Vertical(
                scrollable::Scrollbar::new().width(4).scroller_width(4),
            )),
    )
    .max_height(295);
    column![
        tabs.wrap(),
        settings_divider(),
        settings_text_input(i18n.__("搜索表情"), &picker.query)
            .id(REACTION_SEARCH_ID)
            .width(Length::Fill)
            .on_input(|query| event(Event::FilterReactions(query))),
        results,
    ]
    .spacing(7)
    .into()
}

fn group_tab(
    content: impl Into<Element<'static, Message>>,
    label: &'static str,
    group: Option<usize>,
    selected: bool,
) -> Element<'static, Message> {
    discussion::with_tooltip(
        button(container(content).center(Length::Fill))
            .width(32)
            .height(30)
            .padding(0)
            .style(move |theme, status| {
                let mut style = quiet_action(theme, status);
                if selected && status == button::Status::Active {
                    style.background = Some(theme.palette().primary.scale_alpha(0.14).into());
                }
                style
            })
            .on_press(event(Event::SelectReactionGroup(group))),
        label,
    )
}

fn emoji_grid(
    glyphs: impl IntoIterator<Item = &'static str>,
    target: &ReactionTarget,
    saved: &[Reaction],
) -> Element<'static, Message> {
    row(glyphs.into_iter().map(|glyph| {
        let reacted = saved.iter().any(|reaction| reaction.emoji == glyph && reaction.reacted);
        button(container(emoji_label(glyph, 19.0)).center(Length::Fill))
            .width(32)
            .height(32)
            .padding(0)
            .style(move |theme, status| {
                let mut style = quiet_action(theme, status);
                if reacted && status == button::Status::Active {
                    style.background = Some(theme.palette().primary.scale_alpha(0.14).into());
                }
                style
            })
            .on_press(reaction_event(target, glyph, !reacted))
            .into()
    }))
    .spacing(2)
    .wrap()
    .into()
}

fn emoji_label(glyph: &str, size: f32) -> iced::widget::Text<'static> {
    text(glyph.to_owned()).size(size).shaping(text::Shaping::Advanced)
}

fn reaction_event(target: &ReactionTarget, emoji: &str, reacted: bool) -> Message {
    event(Event::SetReaction { target: target.clone(), emoji: emoji.to_owned(), reacted })
}
