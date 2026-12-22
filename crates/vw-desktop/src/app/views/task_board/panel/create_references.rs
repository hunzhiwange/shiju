use crate::app::Message;
use crate::app::i18n::I18n;
use desktop_chat_input::input_panel::{
    attachment::{menu_row, reference_trigger, selection_menu},
    composer::{Picker, focusable_trigger},
    panel::{
        AgentPickerAction, selected_context_card, selected_context_summary, session_tool_tab_picker,
    },
};
use desktop_chat_tools::{
    state::SessionToolSelectorTab,
    tool_selector::{picker_panel, picker_search, selector_list, skill_option, tool_option},
};
use desktop_task_board::creation::{
    ADD_REFERENCE_ID, AiEvent, AiReferenceAction as Action, AiState, REFERENCE_RESULTS_ID,
    REFERENCE_SEARCH_ID,
};
use desktop_task_board::detail::reply::{ReferenceKind, ReferencePicker};
use desktop_ui_controls::composer_icons::ComposerIcon;
use iced::Element;
use iced::keyboard::{Key, key::Named};
use iced::widget::{Id, column, text};

const CATEGORIES: [(ReferenceKind, ComposerIcon, &str); 3] = [
    (ReferenceKind::Tool, ComposerIcon::Tools, "工具"),
    (ReferenceKind::Skill, ComposerIcon::Skill, "技能"),
    (ReferenceKind::Mcp, ComposerIcon::Connector, "MCP 工具"),
];

fn action(action: Action) -> Message {
    super::message(AiEvent::Reference(action))
}

pub(super) fn add<'a>(
    i18n: I18n,
    ai: &'a AiState,
    has_project: bool,
    attachment: Option<Message>,
) -> Element<'a, Message> {
    let categories = match ai.references.picker {
        Some(ReferencePicker::Categories(category)) => Some(category),
        _ => None,
    };
    let open = categories.is_some();
    let toggle =
        action(if open { Action::Close } else { Action::Open(ReferencePicker::Categories(None)) });
    let trigger = focusable_trigger(
        reference_trigger(i18n, open, toggle.clone()),
        ADD_REFERENCE_ID.into(),
        toggle,
    );
    let popup = categories.map(|category| {
        let agent: Option<Element<'a, Message>> = ai.directory.is_some().then(|| {
            menu_row(
                i18n,
                ComposerIcon::Agent,
                "智能体",
                false,
                false,
                super::message(AiEvent::AgentPicker(AgentPickerAction::Open)),
            )
            .into()
        });
        let file: Option<Element<'a, Message>> = attachment.map(|attachment| {
            menu_row(
                i18n,
                ComposerIcon::Attachment,
                "添加文件",
                false,
                false,
                Message::Batch(vec![action(Action::Close), attachment]),
            )
            .into()
        });
        let footer = (agent.is_some() || file.is_some())
            .then(|| column![].extend(agent).extend(file).spacing(3).into());
        selection_menu(
            i18n,
            CATEGORIES,
            category,
            |kind| action(Action::Category(Some(kind))),
            |kind| options(i18n, ai, has_project, kind),
            footer,
        )
    });
    picker(ai, popup).view(trigger)
}

pub(super) fn direct(
    i18n: I18n,
    ai: &AiState,
    has_project: bool,
    kind: ReferenceKind,
    tab: SessionToolSelectorTab,
) -> Element<'_, Message> {
    let open = ai.references.picker == Some(ReferencePicker::Direct(kind));
    let toggle =
        action(if open { Action::Close } else { Action::Open(ReferencePicker::Direct(kind)) });
    session_tool_tab_picker(
        i18n,
        tab,
        open,
        String::new(),
        None,
        None,
        toggle,
        picker(ai, open.then(|| options(i18n, ai, has_project, kind))),
        Some(Id::from(format!("task-create-draft-{tab:?}"))),
    )
}

pub(super) fn context_card(
    i18n: I18n,
    ai: &AiState,
    chrome: &desktop_theme::ChromeStyleOverrides,
) -> Option<Element<'static, Message>> {
    let mut tools = Vec::new();
    let mut skills = Vec::new();
    for item in ai.references.catalog.items.iter().filter(|item| ai.references.contains(item)) {
        if item.kind == ReferenceKind::Skill {
            skills.push(item.label(i18n));
        } else {
            tools.push(item.label(i18n));
        }
    }
    let kind = if !skills.is_empty() {
        ReferenceKind::Skill
    } else if !ai.references.selection.tool_ids.is_empty() {
        ReferenceKind::Tool
    } else {
        ReferenceKind::Mcp
    };
    selected_context_summary(i18n, &tools, &skills, &[]).map(|summary| {
        let picker = if kind == ReferenceKind::Mcp {
            ReferencePicker::Categories(Some(kind))
        } else {
            ReferencePicker::Direct(kind)
        };
        selected_context_card(
            i18n,
            summary,
            chrome,
            action(Action::Open(picker)),
            action(Action::Clear),
        )
    })
}

fn picker<'a>(ai: &AiState, popup: Option<Element<'a, Message>>) -> Picker<'a, Message> {
    let active = ai.references.picker;
    let highlighted = ai.references.highlighted;
    Picker::new(popup, action(Action::Close)).on_key_press(move |key| {
        Some(action(match key {
            Key::Named(Named::ArrowDown) => Action::Navigate(true),
            Key::Named(Named::ArrowUp) => Action::Navigate(false),
            Key::Named(Named::Enter | Named::ArrowRight)
                if active == Some(ReferencePicker::Categories(None)) =>
            {
                Action::Category(ReferenceKind::ALL.get(highlighted).copied())
            }
            Key::Named(Named::ArrowLeft)
                if matches!(active, Some(ReferencePicker::Categories(Some(_)))) =>
            {
                Action::Category(None)
            }
            Key::Named(Named::Enter) => Action::Choose,
            _ => return None,
        }))
    })
}

fn options(
    i18n: I18n,
    ai: &AiState,
    has_project: bool,
    kind: ReferenceKind,
) -> Element<'_, Message> {
    let references = &ai.references;
    let status = if !has_project {
        Some("请先选择项目")
    } else if ai.directory_request.is_some() {
        Some("加载中…")
    } else if ai.directory.is_none() || references.catalog.unavailable.contains(&kind) {
        Some("加载失败")
    } else {
        None
    };
    if let Some(status) = status {
        return picker_panel(None, text(i18n.__(status)).size(12).into());
    }
    let search = picker_search(
        i18n.__(match kind {
            ReferenceKind::Tool => "搜索工具",
            ReferenceKind::Skill => "搜索技能",
            ReferenceKind::Mcp => "搜索当前列表",
        }),
        &references.query,
        Some(REFERENCE_SEARCH_ID.into()),
        |query| action(Action::Search(query)),
    );
    let visible = references.visible(i18n, kind);
    let list = if visible.is_empty() {
        text(i18n.__("没有可选引用")).size(12).into()
    } else {
        let results = column(visible.into_iter().enumerate().map(|(index, (item, label))| {
            let checked = references.contains(item);
            let highlighted = index == references.highlighted;
            let toggle = action(Action::Toggle(item.id.clone()));
            let option = if kind == ReferenceKind::Skill {
                let subtitle =
                    if item.description.trim().is_empty() { &item.id } else { &item.description };
                skill_option(
                    ComposerIcon::Skill,
                    label,
                    subtitle.clone(),
                    checked,
                    highlighted,
                    toggle,
                )
            } else {
                tool_option(label, checked, highlighted, toggle)
            };
            option.into()
        }))
        .spacing(2);
        selector_list(results, true, Some(REFERENCE_RESULTS_ID.into()))
    };
    picker_panel(None, column![search, list].spacing(8).into())
}
