use super::{
    ParsedChatBlock,
    assistant_body::final_assistant_turn_start,
    parse::owned_blocks_from_raw,
    render_snapshot::{Action, MessageViewSnapshot},
    tool_summaries::collect_tool_card_source,
};
use crate::render_cache::{ChatRenderCacheEntry, ToolCardTextSource};
use desktop_assets::assets::Icon;
use desktop_chat_tools::{
    card_style::simplified_code_block_style,
    threads::{ThreadRow, collect, merge, status},
};
use desktop_i18n::I18n;
use desktop_ui_controls::{
    single_line_label::SingleLineLabel,
    system_settings_common::{icon_svg, icons::icon_btn_svg_style},
};
use iced::{
    Alignment, Element, Fill, Theme,
    widget::{button, column, container, row, rule, svg, text},
};

use session_ui_types::ChatRole;

const COLLAPSED: usize = 3;
const TASK_TITLE_SIZE: f32 = 14.0;

pub(super) fn thread_rows(sources: &[ToolCardTextSource]) -> Vec<ThreadRow> {
    let mut rows = Vec::new();
    for source in sources {
        collect(&mut rows, &source.tool_name, &source.value);
    }
    rows
}

pub fn sidebar_states(
    cache: &std::collections::HashMap<usize, ChatRenderCacheEntry>,
) -> std::collections::HashMap<&str, (usize, &str)> {
    let mut states = std::collections::HashMap::new();
    for (&idx, entry) in cache {
        for task in &entry.thread_rows {
            let last = states.entry(task.id.as_str()).or_insert((idx, task.state.as_str()));
            if idx > last.0 {
                *last = (idx, task.state.as_str());
            }
        }
    }
    states
}

pub fn sidebar_icon<M: 'static>(state: &str, theme: &Theme) -> Element<'static, M> {
    let (icon, _, color) = status(state, theme);
    icon_svg(icon, 14.).style(move |_, _| svg::Style { color: Some(color) }).into()
}

pub(super) fn list_row_style(
    first: bool,
    last: bool,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |theme, status| {
        let border = simplified_code_block_style(theme).border;
        let radius = border.radius.top_left - border.width;
        let corners = iced::border::Radius::default()
            .top(if first { radius } else { 0.0 })
            .bottom(if last { radius } else { 0.0 });
        let ink = theme.palette().text;
        let alpha = match status {
            button::Status::Hovered => 0.06,
            button::Status::Pressed => 0.11,
            _ => 0.0,
        };
        button::Style {
            background: Some(ink.scale_alpha(alpha).into()),
            text_color: ink,
            border: iced::border::rounded(corners),
            ..Default::default()
        }
    }
}

pub(super) fn card<'a, M: Clone + 'static>(
    app: &MessageViewSnapshot<'a, M>,
    idx: usize,
    current: &ChatRenderCacheEntry,
) -> Option<Element<'a, M>> {
    if app.read_only {
        return None;
    }
    let start = final_assistant_turn_start(app.chat, idx)?;
    let mut rows = Vec::new();
    for i in start + 1..=idx {
        let msg = &app.chat[i];
        if !matches!(msg.role, ChatRole::Assistant | ChatRole::Tool) {
            continue;
        }
        let cached = if i == idx { Some(current) } else { app.chat_render_cache.get(&i) };
        if let Some(entry) = cached {
            for task in &entry.thread_rows {
                merge(&mut rows, task.clone());
            }
        } else if msg.content.contains("_thread") {
            // Earlier tool messages can be outside the virtualized render cache.
            let sources = owned_blocks_from_raw(&msg.content)
                .into_iter()
                .filter_map(|b| match b {
                    ParsedChatBlock::Tool { raw } => collect_tool_card_source(&raw),
                    _ => None,
                })
                .collect::<Vec<_>>();
            for task in thread_rows(&sources) {
                merge(&mut rows, task);
            }
        }
    }
    if rows.is_empty() {
        return None;
    }
    let theme = app.theme();
    let muted = theme.palette().text.scale_alpha(0.72);
    let i18n = I18n::new(app.desktop_locale);
    let expanded = app.chat_message_expanded.contains(&idx);
    let total = rows.len();
    let mut list = column![].width(Fill);
    for (index, task) in rows.into_iter().take(if expanded { total } else { COLLAPSED }).enumerate()
    {
        if index > 0 {
            list = list.push(rule::horizontal(1));
        }
        let (icon, label, color) = status(&task.state, &theme);
        let title = task.title.unwrap_or_else(|| format!("{} {}", i18n.__("任务"), index + 1));
        let mut content = row![
            icon_svg(icon, TASK_TITLE_SIZE).style(move |_, _| svg::Style { color: Some(color) }),
            SingleLineLabel::new(title, TASK_TITLE_SIZE),
        ]
        .align_y(Alignment::Center)
        .spacing(12);
        if let Some(detail) = task.detail {
            content = content.push(SingleLineLabel::new(detail, 13.).color_maybe(Some(muted)));
        }
        let content = content.push(
            SingleLineLabel::new(i18n.__(label).to_owned(), 12.).shrink().color_maybe(Some(color)),
        );
        list = list.push(
            button(content)
                .padding([11, 14])
                .width(Fill)
                .style(list_row_style(index == 0, total <= COLLAPSED && index + 1 == total))
                .on_press((app.emit)(Action::OpenThread(task.id))),
        );
    }
    if total > COLLAPSED {
        let (icon, label) = if expanded {
            (Icon::ChevronUp, i18n.__("收起任务").to_owned())
        } else {
            (
                Icon::ChevronDown,
                i18n.__("再显示 %s 项任务").replace("%s", &(total - COLLAPSED).to_string()),
            )
        };
        list = list.push(rule::horizontal(1)).push(
            button(
                row![icon_svg(icon, 16.).style(icon_btn_svg_style), text(label).size(13)]
                    .spacing(12)
                    .align_y(Alignment::Center),
            )
            .width(Fill)
            .padding([11, 15])
            .style(list_row_style(false, true))
            .on_press((app.emit)(Action::ToggleThreads(idx))),
        );
    }
    Some(
        container(list)
            .padding(simplified_code_block_style(&theme).border.width)
            .width(Fill)
            .style(simplified_code_block_style)
            .into(),
    )
}
