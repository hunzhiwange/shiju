use crate::app::{App, Message, message};
use desktop_chat_tools::{
    selector_input::{Message as LocalMessage, SelectorInput},
    state::SessionToolSelectorTab,
};
use iced::Element;

fn map_message(local: LocalMessage) -> Message {
    use message::{ChatMessage, ViewMessage};

    Message::Chat(match local {
        LocalMessage::SessionToolSelectorTabSelected(tab) => {
            ChatMessage::SessionToolSelectorTabSelected(tab)
        }
        LocalMessage::SessionToolSelectorSearchChanged(query) => {
            ChatMessage::SessionToolSelectorSearchChanged(query)
        }
        LocalMessage::SessionToolSelectorSkillDirectoryScopeChanged(scope) => {
            ChatMessage::SessionToolSelectorSkillDirectoryScopeChanged(scope)
        }
        LocalMessage::SessionAgentSelected(agent) => ChatMessage::SessionAgentSelected(agent),
        LocalMessage::SessionToolGroupCollapsedToggled(group) => {
            ChatMessage::SessionToolGroupCollapsedToggled(group)
        }
        LocalMessage::SessionManualToolSelected(tool) => {
            ChatMessage::SessionManualToolSelected(tool)
        }
        LocalMessage::SessionSkillSelected(skill) => ChatMessage::SessionSkillSelected(skill),
        LocalMessage::OpenAgentSettings => {
            return Message::Batch(vec![
                Message::View(ViewMessage::ClosePopovers),
                Message::View(ViewMessage::OpenAgentManagement(None)),
            ]);
        }
    })
}

pub(crate) fn session_tool_selector_popover(
    app: &App,
    tab: SessionToolSelectorTab,
) -> Element<'static, Message> {
    let i18n = crate::app::i18n::I18n::new(app.general_settings.desktop_locale);
    let placeholder = match tab {
        SessionToolSelectorTab::Agent => "搜索智能体",
        SessionToolSelectorTab::Tools => "搜索工具",
        SessionToolSelectorTab::Skills => "搜索技能",
    };
    let picker = session_tool_selector_picker(app, tab, i18n.__(placeholder), false);
    use desktop_chat_tools::tool_selector::{agent_picker_panel, picker_panel};
    if tab == SessionToolSelectorTab::Agent {
        agent_picker_panel(i18n, picker, map_message(LocalMessage::OpenAgentSettings))
    } else {
        picker_panel(None, picker)
    }
}

pub(crate) fn session_tool_selector_picker(
    app: &App,
    tab: SessionToolSelectorTab,
    placeholder: &'static str,
    experts: bool,
) -> Element<'static, Message> {
    selector(app, tab, Some((placeholder, experts)))
}

pub(crate) fn combined_selector(app: &App, tab: SessionToolSelectorTab) -> Element<'static, Message> {
    selector(app, tab, None)
}

fn selector(
    app: &App,
    tab: SessionToolSelectorTab,
    picker: Option<(&'static str, bool)>,
) -> Element<'static, Message> {
    let experts = picker.is_some_and(|(_, experts)| experts);
    let runtime = app.current_session_runtime();
    let show_tools = runtime.acp_agent.is_none();
    let expert_skills = experts.then(|| expert_skills(app));
    let input = SelectorInput {
        i18n: crate::app::i18n::I18n::new(app.general_settings.desktop_locale),
        show_tools,
        active_tab: tab,
        tool_selector: &runtime.tool_selector,
        base_tools: if show_tools && tab == SessionToolSelectorTab::Tools {
            app.session_tool_inventory(&runtime).base_tools
        } else {
            Vec::new()
        },
        mcp_tools: app.session_mcp_tools(&runtime),
        selected_agent_key: runtime.agent.as_deref().unwrap_or(crate::app::state::MAIN_AGENT_KEY),
        main_agent_key: crate::app::state::MAIN_AGENT_KEY,
        agents: &app.agents_settings.entries,
        skills: expert_skills.as_deref().unwrap_or(&app.skills_settings.catalog),
        skills_loading: app.skills_settings.loading,
        inventory_empty: app.agents_settings.available_tools.is_empty(),
        started: app.current_session_has_started(),
        acp_installed: &app.acp_settings.installed,
        acp_icons: &app.acp_settings.icons,
    };
    match picker {
        Some((placeholder, experts)) => {
            desktop_chat_tools::tool_selector::session_tool_selector_picker(input, placeholder, experts)
        }
        None => desktop_chat_tools::tool_selector::session_tool_selector_popover(input),
    }
    .map(map_message)
}

pub(crate) fn expert_skills(app: &App) -> Vec<desktop_settings_skills::types::SkillsCatalogItem> {
    app.skills_settings.catalog.iter()
        .filter(|skill| skill.installed && skill.enabled && app.skills_settings.expert_skill_ids.contains(&skill.id))
        .cloned()
        .collect()
}
