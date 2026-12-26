use crate::app::{App, Message, message};
use desktop_chat_input::input_panel::quick_messages as domain;
fn input(app: &App) -> domain::QuickInput<'_> {
    let key = app.current_session_runtime_ref().and_then(|r| r.agent.as_deref()).unwrap_or(crate::app::state::MAIN_AGENT_KEY);
    domain::QuickInput {
        i18n: crate::app::i18n::I18n::new(app.general_settings.desktop_locale),
        quick_messages: &app.general_settings.quick_messages,
        shortcut_search: app.session_state.input_popovers.shortcut_search.as_deref(),
        quick_message_group: app.session_state.input_popovers.quick_message_group,
        employee_commands: crate::app::message::chat::input::employee_commands_available(app)
            .then_some(app.session_state.input_popovers.employee_commands),
        category_menu_open: app.session_state.input_popovers.category_menu_open,
        recommended_prompt: app.session_state.input_popovers.recommended_prompt,
        recommended_prompts: app.agents_settings.entries.iter().find(|e| e.key == key).map(|e| e.recommended_prompts.as_slice()),
        project_is_git_repo: app.workspace_state.project_is_git_repo,
        recent_projects: &app.workspace_state.recent_projects,
        recent_projects_edits: &app.workspace_state.recent_projects_edits,
        project_path: app.navigation_tabs.project_path.as_deref(),
        work_space_picker_open: app.navigation_sidebar.work_space_picker_open,
        workspace_query: &app.navigation_sidebar.work_space_picker_query,
        #[cfg(not(target_arch = "wasm32"))]
        shiju_skill: app.session_state.input_popovers.shiju_skill,
        #[cfg(not(target_arch = "wasm32"))]
        media_shortcuts: app
            .current_session_runtime_ref()
            .is_none_or(|runtime| runtime.acp_agent.is_none() && !runtime.is_employee_chat())
            .then_some(app.session_state.input_popovers.media_shortcuts),
        #[cfg(not(target_arch = "wasm32"))]
        knowledge_open: app.popover_visibility.knowledge,
        #[cfg(not(target_arch = "wasm32"))]
        workbench_task_scheduler: app.session_state.input_popovers.workbench_task_scheduler.as_ref().map(|page| {
            desktop_chat_input::input_panel::workbench_task_shortcut::Scheduler {
                page,
                models: &app.model_settings,
            }
        }),
        #[cfg(not(target_arch = "wasm32"))]
        media_models: crate::app::message::chat::media_jobs::model_picker(app),
        #[cfg(not(target_arch = "wasm32"))]
        selected_media_model: app.current_session_runtime_ref()
            .and_then(|runtime| runtime.pending_media_model.as_ref())
            .map(|pending| pending.display_name.as_str()),
        #[cfg(not(target_arch = "wasm32"))]
        installed: &app.expert_hub.installed,
        #[cfg(not(target_arch = "wasm32"))]
        package_status: &app.expert_hub.package_status,
        #[cfg(not(target_arch = "wasm32"))]
        tool_selector: app.current_session_runtime_ref().map(|r| &r.tool_selector),
    }
}
pub(super) fn map_message(msg: desktop_chat_input::input_panel::quick_message::Message) -> Message {
    use desktop_chat_input::input_panel::quick_message::Message as Local;
    match msg {
        Local::ShortcutSearchChanged(query) => Message::Chat(message::ChatMessage::ShortcutSearchChanged(query)),
        Local::QuickMessageSelected(value) => Message::Chat(message::ChatMessage::QuickMessageSelected(value)),
        Local::QuickMessageGroupChanged(value) => Message::Chat(message::ChatMessage::QuickMessageGroupChanged(value)),
        Local::EmployeeCommandMenuChanged(open) => Message::Chat(message::ChatMessage::EmployeeCommandMenuChanged(open)),
        Local::EmployeeCommandSelected { input, needs_argument } =>
            Message::Chat(message::ChatMessage::EmployeeCommandSelected { input, needs_argument }),
        #[cfg(not(target_arch = "wasm32"))]
        Local::MediaShortcutMenuChanged(open) => Message::Chat(message::ChatMessage::MediaShortcutMenuChanged(open)),
        #[cfg(not(target_arch = "wasm32"))]
        Local::Knowledge(event) => Message::Chat(message::ChatMessage::SessionKnowledge(event)),
        #[cfg(not(target_arch = "wasm32"))]
        Local::SelectComputerControl => Message::Chat(message::ChatMessage::SelectComputerControl),
        #[cfg(not(target_arch = "wasm32"))]
        Local::SelectMemoCreate => Message::Chat(message::ChatMessage::SelectMemoCreate),
        #[cfg(not(target_arch = "wasm32"))]
        Local::SelectStickyCreate => Message::Chat(message::ChatMessage::SelectStickyCreate),
        #[cfg(not(target_arch = "wasm32"))]
        Local::CreateTaskPlan => Message::Chat(message::ChatMessage::CreateTaskPlan),
        #[cfg(not(target_arch = "wasm32"))]
        Local::RunTaskPlan => Message::Chat(message::ChatMessage::RunTaskPlan),
        #[cfg(not(target_arch = "wasm32"))]
        Local::GitCommitChinese => Message::Chat(message::ChatMessage::GitCommitChinese),
        #[cfg(not(target_arch = "wasm32"))]
        Local::GitCommitEnglish => Message::Chat(message::ChatMessage::GitCommitEnglish),
        #[cfg(not(target_arch = "wasm32"))]
        Local::WorkbenchTaskSchedulerPageChanged(page) => {
            Message::Chat(message::ChatMessage::WorkbenchTaskSchedulerPageChanged(page))
        }
        #[cfg(not(target_arch = "wasm32"))]
        Local::WorkbenchTaskNative(event) => Message::Chat(message::ChatMessage::WorkbenchTaskNative(event)),
        #[cfg(not(target_arch = "wasm32"))]
        Local::WorkbenchTaskModelSelected(model) => {
            Message::Chat(message::ChatMessage::WorkbenchTaskModelSelected(model))
        }
        #[cfg(not(target_arch = "wasm32"))]
        Local::WorkbenchTaskTuiSelected(app_id) => {
            Message::Chat(message::ChatMessage::WorkbenchTaskTuiSelected(app_id))
        }
        #[cfg(not(target_arch = "wasm32"))]
        Local::MediaPromptSelected(prompt) => Message::Chat(message::ChatMessage::MediaPromptSelected(prompt)),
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
        Local::SelectVideoEditorSkill => Message::Chat(message::ChatMessage::SelectVideoEditorSkill),
        #[cfg(not(target_arch = "wasm32"))]
        Local::SelectKnowledgeBaseSkill => Message::Chat(message::ChatMessage::SelectKnowledgeBaseSkill),
        #[cfg(not(target_arch = "wasm32"))]
        Local::SelectAppDevelopmentSkill => Message::Chat(message::ChatMessage::SelectAppDevelopmentSkill),
        #[cfg(not(target_arch = "wasm32"))]
        Local::SelectAppManagementSkill => Message::Chat(message::ChatMessage::SelectAppManagementSkill),
        #[cfg(not(target_arch = "wasm32"))]
        Local::SelectSkillDevelopmentSkill => Message::Chat(message::ChatMessage::SelectSkillDevelopmentSkill),
        #[cfg(not(target_arch = "wasm32"))]
        Local::SelectSkillManagementSkill => Message::Chat(message::ChatMessage::SelectSkillManagementSkill),
        #[cfg(not(target_arch = "wasm32"))]
        Local::SelectShijuSkill(value) => Message::Chat(message::ChatMessage::SelectShijuSkill(value)),
        Local::AgentRecommendedPromptSelected(value) => Message::Chat(message::ChatMessage::AgentRecommendedPromptSelected(value)),
        Local::RecommendedPromptMenuChanged(value) => Message::Chat(message::ChatMessage::RecommendedPromptMenuChanged(value)),
        Local::ComposerCategoryMenuChanged(open) =>
            Message::Chat(message::ChatMessage::ComposerCategoryMenuChanged(open)),
        Local::ComposerCategorySelected(scene, category) =>
            Message::Chat(message::ChatMessage::ComposerCategorySelected(scene, category)),
        Local::ComposerPromptSelected(scene, category, index) =>
            Message::Chat(message::ChatMessage::ComposerPromptSelected(scene, category, index)),
        Local::SwitchWorkSpacePressed(value) => Message::Project(message::ProjectMessage::SwitchWorkSpacePressed(value)),
        #[cfg(not(target_arch = "wasm32"))]
        Local::ToggleShijuSkillMenu => Message::Chat(message::ChatMessage::ToggleShijuSkillMenu),
        #[cfg(not(target_arch = "wasm32"))]
        Local::RefreshInstalledSkills => Message::SkillHub(message::SkillHubMessage::RefreshInstalledSkills),
        #[cfg(not(target_arch = "wasm32"))]
        Local::OpenInstalledShijuSkills => Message::SkillHub(message::SkillHubMessage::OpenInstalledShijuSkills),
        #[cfg(not(target_arch = "wasm32"))]
        Local::PrepareNativeShijuSkill => Message::Account(message::AccountMessage::PrepareNativeShijuSkill),
        Local::WorkSpacePickerClosed => Message::View(message::ViewMessage::WorkSpacePickerClosed),
        Local::WorkSpacePickerToggled => Message::View(message::ViewMessage::WorkSpacePickerToggled),
        Local::WorkSpacePickerQueryChanged(query) => Message::View(message::ViewMessage::WorkSpacePickerQueryChanged(query)),
        Local::OpenFolderPressed => Message::Project(message::ProjectMessage::OpenFolderPressed),
        Local::Batch(messages) => Message::Batch(messages.into_iter().map(map_message).collect()),
    }
}
pub(super) fn view(
    app: &App,
    show_categories: bool,
) -> iced::Element<'_, Message> {
    let popovers = &app.session_state.input_popovers;
    let starter = show_categories.then_some((popovers.scene, popovers.category));
    domain::view(input(app), starter).map(map_message)
}

pub(super) fn recommendations(app: &App, is_new_chat: bool) -> Option<iced::Element<'_, Message>> {
    let input = input(app);
    if is_new_chat {
        let popovers = &app.session_state.input_popovers;
        return Some(
            domain::starter_recommendations(input, popovers.scene, popovers.category)
                .map(map_message),
        );
    }
    let indices = domain::recommended_indices(input);
    (!indices.is_empty()).then(|| domain::recommendations_menu(input, &indices).map(map_message))
}

pub(super) fn workspace(app: &App) -> iced::Element<'_, Message> {
    let style = crate::app::components::system_settings_projects::workspace_project_style(app);
    domain::workspace_menu(input(app), Some(style)).map(map_message)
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
