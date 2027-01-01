use crate::app::{App, Message, message};
use desktop_chat_input::input_panel::quick_messages as domain;
pub(super) fn input<'a>(app: &'a App, pane: super::ComposerPane<'a>) -> domain::QuickInput<'a> {
    let key = pane.runtime.and_then(|r| r.agent.as_deref()).unwrap_or(crate::app::state::MAIN_AGENT_KEY);
    let menus = pane.focused.then_some(&app.session_state.input_popovers);
    domain::QuickInput {
        i18n: crate::app::i18n::I18n::new(app.general_settings.desktop_locale),
        quick_messages: &app.general_settings.quick_messages,
        shortcut_search: menus.and_then(|m| m.shortcut_search.as_deref()),
        quick_message_group: menus.and_then(|m| m.quick_message_group),
        employee_commands: crate::app::message::chat::input::employee_commands_for(pane.runtime, pane.session)
            .then_some(menus.is_some_and(|m| m.employee_commands)),
        category_menu_open: menus.is_some_and(|m| m.category_menu_open),
        recommended_prompt: menus.is_some_and(|m| m.recommended_prompt),
        recommended_prompts: app.agents_settings.entries.iter().find(|e| e.key == key).map(|e| e.recommended_prompts.as_slice()),
        project_is_git_repo: pane.git_context(app),
        recent_projects: &app.workspace_state.recent_projects,
        recent_projects_edits: &app.workspace_state.recent_projects_edits,
        project_path: pane.project,
        work_space_picker_open: pane.focused && app.navigation_sidebar.work_space_picker_open,
        workspace_query: if pane.focused { &app.navigation_sidebar.work_space_picker_query } else { "" },
        #[cfg(not(target_arch = "wasm32"))]
        shiju_skill: menus.is_some_and(|m| m.shiju_skill),
        #[cfg(not(target_arch = "wasm32"))]
        media_shortcuts: pane.runtime
            .is_none_or(|runtime| runtime.acp_agent.is_none() && !runtime.is_employee_chat())
            .then_some(menus.is_some_and(|m| m.media_shortcuts)),
        #[cfg(not(target_arch = "wasm32"))]
        knowledge_open: pane.focused && app.popover_visibility.knowledge,
        #[cfg(not(target_arch = "wasm32"))]
        workbench_task_scheduler: menus.and_then(|m| m.workbench_task_scheduler.as_ref()).map(|page| {
            desktop_chat_input::input_panel::workbench_task_shortcut::Scheduler {
                page,
                models: &app.model_settings,
            }
        }),
        #[cfg(not(target_arch = "wasm32"))]
        media_models: menus.and_then(|_| crate::app::message::chat::media_jobs::model_picker(app)),
        #[cfg(not(target_arch = "wasm32"))]
        selected_media_model: pane.runtime
            .and_then(|runtime| runtime.pending_media_model.as_ref())
            .map(|pending| pending.display_name.as_str()),
        #[cfg(not(target_arch = "wasm32"))]
        installed: &app.expert_hub.installed,
        #[cfg(not(target_arch = "wasm32"))]
        package_status: &app.expert_hub.package_status,
        #[cfg(not(target_arch = "wasm32"))]
        tool_selector: pane.runtime.map(|r| &r.tool_selector),
    }
}
pub(super) fn map_message(msg: desktop_chat_input::input_panel::quick_message::Message) -> Message {
    use desktop_chat_input::input_panel::quick_message::Message as Local;
    match msg {
        Local::ShortcutSearchChanged(query) => Message::Chat(Box::new(message::ChatMessage::ShortcutSearchChanged(query))),
        Local::QuickMessageSelected(value) => Message::Chat(Box::new(message::ChatMessage::QuickMessageSelected(value))),
        Local::QuickMessageGroupChanged(value) => Message::Chat(Box::new(message::ChatMessage::QuickMessageGroupChanged(value))),
        Local::EmployeeCommandMenuChanged(open) => Message::Chat(Box::new(message::ChatMessage::EmployeeCommandMenuChanged(open))),
        Local::EmployeeCommandSelected { input, needs_argument } =>
            Message::Chat(Box::new(message::ChatMessage::EmployeeCommandSelected { input, needs_argument })),
        #[cfg(not(target_arch = "wasm32"))]
        Local::MediaShortcutMenuChanged(open) => Message::Chat(Box::new(message::ChatMessage::MediaShortcutMenuChanged(open))),
        #[cfg(not(target_arch = "wasm32"))]
        Local::Knowledge(event) => Message::Chat(Box::new(message::ChatMessage::SessionKnowledge(event))),
        #[cfg(not(target_arch = "wasm32"))]
        Local::SelectComputerControl => Message::Chat(Box::new(message::ChatMessage::SelectComputerControl)),
        #[cfg(not(target_arch = "wasm32"))]
        Local::SelectMemoCreate => Message::Chat(Box::new(message::ChatMessage::SelectMemoCreate)),
        #[cfg(not(target_arch = "wasm32"))]
        Local::SelectStickyCreate => Message::Chat(Box::new(message::ChatMessage::SelectStickyCreate)),
        #[cfg(not(target_arch = "wasm32"))]
        Local::CreateTaskPlan => Message::Chat(Box::new(message::ChatMessage::CreateTaskPlan)),
        #[cfg(not(target_arch = "wasm32"))]
        Local::RunTaskPlan => Message::Chat(Box::new(message::ChatMessage::RunTaskPlan)),
        #[cfg(not(target_arch = "wasm32"))]
        Local::GitCommitChinese => Message::Chat(Box::new(message::ChatMessage::GitCommitChinese)),
        #[cfg(not(target_arch = "wasm32"))]
        Local::GitCommitEnglish => Message::Chat(Box::new(message::ChatMessage::GitCommitEnglish)),
        #[cfg(not(target_arch = "wasm32"))]
        Local::WorkbenchTaskSchedulerPageChanged(page) => {
            Message::Chat(Box::new(message::ChatMessage::WorkbenchTaskSchedulerPageChanged(page)))
        }
        #[cfg(not(target_arch = "wasm32"))]
        Local::WorkbenchTaskNative(event) => Message::Chat(Box::new(message::ChatMessage::WorkbenchTaskNative(event))),
        #[cfg(not(target_arch = "wasm32"))]
        Local::WorkbenchTaskModelSelected(model) => {
            Message::Chat(Box::new(message::ChatMessage::WorkbenchTaskModelSelected(model)))
        }
        #[cfg(not(target_arch = "wasm32"))]
        Local::WorkbenchTaskTuiSelected(app_id) => {
            Message::Chat(Box::new(message::ChatMessage::WorkbenchTaskTuiSelected(app_id)))
        }
        #[cfg(not(target_arch = "wasm32"))]
        Local::MediaPromptSelected(prompt) => Message::Chat(Box::new(message::ChatMessage::MediaPromptSelected(prompt))),
        #[cfg(not(target_arch = "wasm32"))]
        Local::OpenMediaModelPicker(operation) => crate::app::message::chat::media_jobs::message(
            crate::app::message::chat::media_jobs::Event::OpenModelPicker(operation),
        ),
        #[cfg(not(target_arch = "wasm32"))]
        Local::BackFromMediaModelPicker => crate::app::message::chat::media_jobs::message(
            crate::app::message::chat::media_jobs::Event::BackFromModelPicker,
        ),
        #[cfg(not(target_arch = "wasm32"))]
        Local::MediaModelPicked { operation, selection } =>
            crate::app::message::chat::media_jobs::message(
                crate::app::message::chat::media_jobs::Event::ModelPicked { operation, selection },
            ),
        #[cfg(not(target_arch = "wasm32"))]
        Local::SelectVideoEditorSkill => Message::Chat(Box::new(message::ChatMessage::SelectVideoEditorSkill)),
        #[cfg(not(target_arch = "wasm32"))]
        Local::SelectKnowledgeBaseSkill => Message::Chat(Box::new(message::ChatMessage::SelectKnowledgeBaseSkill)),
        #[cfg(not(target_arch = "wasm32"))]
        Local::SelectAppDevelopmentSkill => Message::Chat(Box::new(message::ChatMessage::SelectAppDevelopmentSkill)),
        #[cfg(not(target_arch = "wasm32"))]
        Local::SelectAppManagementSkill => Message::Chat(Box::new(message::ChatMessage::SelectAppManagementSkill)),
        #[cfg(not(target_arch = "wasm32"))]
        Local::SelectSkillDevelopmentSkill => Message::Chat(Box::new(message::ChatMessage::SelectSkillDevelopmentSkill)),
        #[cfg(not(target_arch = "wasm32"))]
        Local::SelectSkillManagementSkill => Message::Chat(Box::new(message::ChatMessage::SelectSkillManagementSkill)),
        #[cfg(not(target_arch = "wasm32"))]
        Local::SelectShijuSkill(value) => Message::Chat(Box::new(message::ChatMessage::SelectShijuSkill(value))),
        Local::AgentRecommendedPromptSelected(value) => Message::Chat(Box::new(message::ChatMessage::AgentRecommendedPromptSelected(value))),
        Local::RecommendedPromptMenuChanged(value) => Message::Chat(Box::new(message::ChatMessage::RecommendedPromptMenuChanged(value))),
        Local::ComposerCategoryMenuChanged(open) =>
            Message::Chat(Box::new(message::ChatMessage::ComposerCategoryMenuChanged(open))),
        Local::ComposerCategorySelected(scene, category) =>
            Message::Chat(Box::new(message::ChatMessage::ComposerCategorySelected(scene, category))),
        Local::ComposerPromptSelected(scene, category, index) =>
            Message::Chat(Box::new(message::ChatMessage::ComposerPromptSelected(scene, category, index))),
        Local::SwitchWorkSpacePressed(value) => Message::Project(Box::new(message::ProjectMessage::SwitchWorkSpacePressed(value))),
        #[cfg(not(target_arch = "wasm32"))]
        Local::ToggleShijuSkillMenu => Message::Chat(Box::new(message::ChatMessage::ToggleShijuSkillMenu)),
        #[cfg(not(target_arch = "wasm32"))]
        Local::RefreshInstalledSkills => Message::SkillHub(Box::new(message::SkillHubMessage::RefreshInstalledSkills)),
        #[cfg(not(target_arch = "wasm32"))]
        Local::OpenInstalledShijuSkills => Message::SkillHub(Box::new(message::SkillHubMessage::OpenInstalledShijuSkills)),
        #[cfg(not(target_arch = "wasm32"))]
        Local::PrepareNativeShijuSkill => Message::Account(Box::new(message::AccountMessage::PrepareNativeShijuSkill)),
        Local::WorkSpacePickerClosed => Message::View(Box::new(message::ViewMessage::WorkSpacePickerClosed)),
        Local::WorkSpacePickerToggled => Message::View(Box::new(message::ViewMessage::WorkSpacePickerToggled)),
        Local::WorkSpacePickerQueryChanged(query) => Message::View(Box::new(message::ViewMessage::WorkSpacePickerQueryChanged(query))),
        Local::OpenFolderPressed => Message::Project(Box::new(message::ProjectMessage::OpenFolderPressed)),
        Local::Batch(messages) => Message::Batch(messages.into_iter().map(map_message).collect()),
    }
}
pub(super) fn view<'a>(
    input: domain::QuickInput<'a>,
    pane: super::ComposerPane<'a>,
) -> iced::Element<'a, Message> {
    let starter = (pane.phase == super::PanelPhase::Empty).then_some((pane.scene, pane.category));
    domain::view(input, starter).map(map_message)
}

pub(super) fn recommendations<'a>(
    input: domain::QuickInput<'a>,
    pane: super::ComposerPane<'a>,
) -> Option<iced::Element<'a, Message>> {
    if pane.phase == super::PanelPhase::Empty {
        return Some(
            domain::starter_recommendations(input, pane.scene, pane.category)
                .map(map_message),
        );
    }
    let indices = domain::recommended_indices(input);
    (!indices.is_empty()).then(|| domain::recommendations_menu(input, &indices).map(map_message))
}

pub(super) fn workspace<'a>(app: &'a App, input: domain::QuickInput<'a>) -> iced::Element<'a, Message> {
    let style = crate::app::components::system_settings_projects::workspace_project_style(app);
    domain::workspace_menu(input, Some(style)).map(map_message)
}

pub(crate) fn fixed_project<'a>(
    app: &App,
    name: &str,
    path: &'a str,
) -> iced::Element<'a, Message> {
    let avatar = crate::app::components::system_settings_projects::project_avatar_for_path(
        app, name, path, 20.0,
    );
    let pinned = app.project_order.order().is_some_and(|order| order.is_pinned(path));
    domain::fixed_workspace(name, path, avatar, pinned)
}
