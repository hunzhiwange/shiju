use super::composer::Picker;
use desktop_chat_tools::{selector_style::popover_style, state::KnowledgeSelection};
use desktop_i18n::I18n;
use desktop_session::message::chat::selection::{KnowledgeMessage as Action, KnowledgeUnavailable};
use desktop_ui_controls::system_settings_common::{
    SETTINGS_CONTROL_PADDING, SETTINGS_CONTROL_TEXT_SIZE, primary_action_btn_style,
    rounded_action_btn_style, settings_text_input_style,
};
use iced::{
    Element, Length,
    widget::{button, column, container, row, scrollable, text, text_input},
};

pub const SEARCH_ID: &str = "chat-knowledge-search";

/// Returns whether the session preference needs saving.
pub fn apply_edit(state: &mut KnowledgeSelection, action: Action) -> bool {
    match action {
        Action::Search(query) => {
            state.query = query;
            return false;
        }
        Action::Toggle(id) => state.toggle(&id),
        Action::Clear => state.clear(),
        _ => return false,
    }
    true
}

fn control<'a>(label: impl Into<String>, action: Action) -> Element<'a, Action> {
    button(text(label.into()).size(12))
        .padding([4, 8])
        .style(rounded_action_btn_style)
        .on_press(action)
        .into()
}

pub fn view<'a>(
    i18n: I18n,
    state: &KnowledgeSelection,
    open: bool,
    unavailable: Option<KnowledgeUnavailable>,
    width: f32,
) -> Element<'a, Action> {
    let ids = state.snapshot();
    let title = format!("{} ({})", i18n.__("本地知识库"), ids.len());
    let trigger = control(title, if open { Action::Close } else { Action::Open });
    let reason = unavailable.map(|mode| match mode {
        KnowledgeUnavailable::Employee => i18n.__("数字员工对话不使用所选知识库"),
        KnowledgeUnavailable::ExternalAcp => i18n.__("外部 ACP 不使用所选知识库"),
        KnowledgeUnavailable::Workflow => i18n.__("工作流不使用所选知识库"),
        KnowledgeUnavailable::Media => i18n.__("媒体生成不使用所选知识库"),
        KnowledgeUnavailable::Task => i18n.__("任务模式不使用所选知识库"),
    });
    let hint = reason.unwrap_or_else(|| i18n.__("模型可能收到所选知识库的相关片段"));
    let panel = open.then(|| {
        let search = text_input(i18n.__("搜索名称或描述"), &state.query)
            .id(SEARCH_ID)
            .on_input(Action::Search)
            .style(settings_text_input_style)
            .padding(SETTINGS_CONTROL_PADDING)
            .size(SETTINGS_CONTROL_TEXT_SIZE);
        let entries = state.visible();
        let mut list = column![].spacing(3);
        if state.refreshing() {
            list = list.push(text(i18n.__("加载中…")).size(12));
        } else if state.refresh_failed {
            list = list.push(text(i18n.__("知识库列表加载失败")).size(12));
        } else if entries.is_empty() {
            list = list.push(
                text(if state.query.trim().is_empty() {
                    i18n.__("暂无知识库")
                } else {
                    i18n.__("没有匹配的知识库")
                })
                .size(12),
            );
        }
        for entry in entries {
            let selected = state.is_selected(&entry.id);
            let mark = if selected { "✓ " } else { "" };
            let recent = if state.recent(&entry.id) { i18n.__("最近使用") } else { "" };
            let stats = format!(
                "{} {} · {} {}  {}",
                i18n.__("文档"),
                entry.document_count,
                i18n.__("索引片段"),
                entry.chunk_count,
                recent
            );
            let item =
                column![text(format!("{mark}{}", entry.name)).size(14), text(stats).size(12)]
                    .spacing(2);
            list = list.push(
                button(item)
                    .width(Length::Fill)
                    .padding([6, 7])
                    .style(move |theme, status| {
                        super::panel::popover_item_style(theme, status, selected)
                    })
                    .on_press(Action::Toggle(entry.id.clone())),
            );
        }
        let list = scrollable(container(list).width(Length::Fill).padding([0, 7])).direction(
            scrollable::Direction::Vertical(
                scrollable::Scrollbar::new().width(4).scroller_width(4),
            ),
        );
        let actions = row![
            control(
                if state.refresh_failed { i18n.__("重试") } else { i18n.__("刷新") },
                Action::Refresh
            ),
            control(i18n.__("清空"), Action::Clear),
            control(i18n.__("管理"), Action::Manage),
            button(text(i18n.__("新建")).size(12))
                .padding([4, 8])
                .style(primary_action_btn_style)
                .on_press(Action::Create),
        ]
        .spacing(4)
        .wrap();
        container(
            column![search, text(hint).size(12), container(list).max_height(224), actions]
                .spacing(8),
        )
        .width((width - 32.).clamp(160., 340.))
        .padding(10)
        .style(popover_style)
        .into()
    });
    let trigger = Picker::new(panel, Action::Close).view(trigger);
    let mut tags = row![].spacing(4);
    for id in &ids {
        tags = tags.push(control(format!("{} ×", state.label(id)), Action::Toggle(id.clone())));
    }
    let mut content = column![trigger].spacing(3);
    if !ids.is_empty() {
        let tags = scrollable(container(tags.wrap()).width(Length::Fill).padding([0, 7]))
            .direction(scrollable::Direction::Vertical(
                scrollable::Scrollbar::new().width(4).scroller_width(4),
            ));
        content = content.push(container(tags).max_height(72)).push(text(hint).size(12));
    }
    container(content).padding([4, 12]).into()
}
