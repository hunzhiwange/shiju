mod clipboard;
mod context_menus;
pub(crate) mod file_menu;
mod editor_actions;
pub(crate) mod file_search;
mod shared;
mod slash_palette;
pub(crate) mod task_mode;
mod tool_detail;
#[cfg(not(target_arch = "wasm32"))]
mod workbench_task;

#[cfg(test)]
mod file_search_tests;
#[cfg(test)]
mod input_tests;
#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "media_shortcuts_tests.rs"]
mod media_shortcuts_tests;
#[cfg(test)]
mod shared_tests;
#[cfg(test)]
mod slash_palette_apply_tests;
#[cfg(test)]
mod slash_palette_tests;

pub(crate) use slash_palette::ranked_slash_palette_sections;
pub(crate) use tool_detail::handle_open_tool_detail;

use super::ChatMessage;
use super::ClipboardPastePayload;
use crate::app::components::chat_panel::message_measure::ChatMessageMeasurement;
use crate::app::state::WorkspaceMode;
use crate::app::{App, Message, message};
pub(crate) use file_search::FileSearchResult;
use iced::Task;
use std::time::Duration;

pub(crate) use desktop_session::message::chat::input::scroll::ChatScrollUpdateOutcome;

pub(super) fn focus_after_picker(app: &App) -> Task<Message> {
    shared::focus_input_editor(app)
}

pub(super) fn fill_recommended_prompt(app: &mut App, prompt: Option<&str>) -> Task<Message> {
    app.session_state.input_popovers.set_recommended_prompt(false);
    let fallback = app
        .current_session_runtime_ref()
        .is_none()
        .then(|| app.session_state.input_editor.clone());
    let runtime = app.current_session_runtime_mut();
    if let Some(editor) = fallback {
        runtime.input_editor = editor;
    }
    if let Some(draft) = desktop_chat_input::input_panel::quick_actions::fill_recommendation(
        &mut runtime.input_editor,
        prompt,
    ) {
        app.session_state.input_text = draft;
        shared::sync_global_input_editor_if_needed(app);
    }
    Task::none()
}

pub(crate) fn fill_new_chat_draft(app: &mut App, draft: String) -> Task<Message> {
    let runtime = app.current_session_runtime_mut();
    runtime.task_mode_enabled = false;
    runtime.workflow_mode_enabled = false;
    runtime.clear_input();
    runtime.input_editor = iced::widget::text_editor::Content::with_text(&draft);
    runtime.draft_media_prompt = None;
    runtime.pending_media_model = None;
    app.session_state.input_text = draft;
    shared::sync_global_input_editor_if_needed(app);
    shared::focus_input_editor(app)
}

pub(super) fn append_media_prompt(
    app: &mut App,
    prompt: String,
    selection: Option<desktop_session::message::chat::request::PendingMediaModel>,
    replace_prompt: Option<&str>,
) -> Task<Message> {
    use iced::widget::text_editor;

    app.session_state.input_popovers.set_media_shortcuts(false);
    app.input_suggestions.clear_files();
    app.input_suggestions.clear_slash();
    app.focus_area = crate::app::FocusArea::None;
    let fallback_editor = app
        .current_session_runtime_ref()
        .is_none()
        .then(|| app.session_state.input_editor.clone());
    let runtime = app.current_session_runtime_mut();
    if let Some(fallback) = fallback_editor {
        runtime.input_editor = fallback;
    }
    let editor = &mut runtime.input_editor;
    if let Some(previous) =
        replace_prompt.filter(|previous| !previous.is_empty() && editor.text().contains(*previous))
    {
        *editor = text_editor::Content::with_text(&editor.text().replacen(previous, &prompt, 1));
        editor.perform(text_editor::Action::Move(text_editor::Motion::DocumentEnd));
    } else if !prompt.is_empty() {
        desktop_chat_input::input_panel::quick_actions::apply_draft(editor, &prompt, false);
    }
    runtime.draft_media_prompt = None;
    runtime.pending_media_model = selection;
    app.session_state.input_text = editor.text().to_string();
    shared::sync_global_input_editor_if_needed(app);
    shared::focus_input_editor(app)
}

#[cfg(not(target_arch = "wasm32"))]
fn select_bundled_skill(
    app: &mut App,
    id: &str,
    prompt: String,
    replace_prompt: Option<&str>,
) -> Task<Message> {
    // The gateway qualifies bundled IDs when a local skill has the same name.
    let bundled_id = format!("bundled:{id}");
    let skill_id = if app.skills_settings.catalog.iter().any(|skill| skill.id == bundled_id) {
        bundled_id.as_str()
    } else {
        id
    };
    let focus = append_media_prompt(app, prompt, None, replace_prompt);
    app.current_session_runtime_mut().tool_selector.select_manual_skill(skill_id);
    focus
}

fn git_quick_action_path(app: &App) -> Option<String> {
    desktop_session::message::chat::input::interactions::git_quick_action_path(
        crate::app::components::git_panel::git_repo_path_for_app(app), app.navigation_tabs.project_path.as_deref(),
    )
}

pub(crate) fn employee_commands_available(app: &App) -> bool {
    app.current_session_runtime_ref().is_some_and(|runtime| {
        runtime.is_employee_chat()
            && (runtime.employee_target.is_some()
                || (app.session_state.active_session_id.is_some() && runtime.draft.is_none()))
    })
}

pub(crate) fn is_composer_event(message: &ChatMessage) -> bool {
    #[cfg(not(target_arch = "wasm32"))]
    if matches!(
        message,
        ChatMessage::SelectComputerControl
        | ChatMessage::SelectMemoCreate
        | ChatMessage::SelectStickyCreate
        | ChatMessage::CreateTaskPlan
        | ChatMessage::RunTaskPlan
        | ChatMessage::GitCommitChinese
        | ChatMessage::GitCommitEnglish
    ) {
        return true;
    }
    matches!(
        message,
        ChatMessage::InputChanged(_)
            | ChatMessage::ShortcutSearchChanged(_)
            | ChatMessage::Mention(_)
            | ChatMessage::InputEditorAction(_)
            | ChatMessage::FileSearchInputChanged(_)
            | ChatMessage::FileSearchRefreshDue
            | ChatMessage::FileSearchNavigateUp
            | ChatMessage::FileSearchNavigateDown
            | ChatMessage::FileSearchSelectCurrent
            | ChatMessage::FileSearchSelect(_)
            | ChatMessage::Media(_)
            | ChatMessage::MediaShortcutMenuChanged(_)
            | ChatMessage::WorkbenchTaskSchedulerPageChanged(_)
            | ChatMessage::WorkbenchTaskAgentsLoaded(_, _)
            | ChatMessage::WorkbenchTaskNative(_)
            | ChatMessage::WorkbenchTaskModelSelected(_)
            | ChatMessage::WorkbenchTaskTuiSelected(_)
            | ChatMessage::MediaPromptSelected(_)
            | ChatMessage::EmployeeCommandMenuChanged(_)
            | ChatMessage::EmployeeCommandSelected { needs_argument: true, .. }
            | ChatMessage::SelectVideoEditorSkill
            | ChatMessage::SelectKnowledgeBaseSkill
            | ChatMessage::SelectAppDevelopmentSkill
            | ChatMessage::SelectAppManagementSkill
            | ChatMessage::SelectSkillDevelopmentSkill
            | ChatMessage::SelectSkillManagementSkill
            | ChatMessage::OpenInputContextMenu { .. }
            | ChatMessage::CloseInputContextMenu
            | ChatMessage::CopyInputSelection
            | ChatMessage::CutInputSelection
            | ChatMessage::PasteIntoInput
            | ChatMessage::ClipboardPasteResolved(_)
            | ChatMessage::SelectAllInput
    )
}

pub fn update(app: &mut App, message: ChatMessage) -> Task<Message> {
    if matches!(
        message,
        ChatMessage::TaskModeToggled(true)
            | ChatMessage::WorkflowModeToggled(true)
            | ChatMessage::GoalModeToggled(true)
    ) && app.current_session_runtime_ref().is_some_and(|runtime| runtime.is_employee_chat())
    {
        return app.show_localized_toast(crate::app::state::ToastKind::Warning, "数字员工会话支持纯文本聊天", vec![]);
    }
    match message {
        ChatMessage::InputChanged(value) => {
            app.session_state.input_text = value;
            Task::none()
        }
        #[cfg(not(target_arch = "wasm32"))]
        ChatMessage::Media(event) => super::media_jobs::update(app, event),
        ChatMessage::MediaShortcutMenuChanged(open) => {
            app.popover_visibility.knowledge = false;
            app.session_state.input_popovers.set_media_shortcuts(open);
            #[cfg(not(target_arch = "wasm32"))]
            {
                super::media_jobs::close_model_picker(app);
                if open {
                    app.popover_visibility.model = false;
                    return crate::app::message::skill_hub::update(
                        app,
                        message::SkillHubMessage::EnsureInstalledSkillsLoaded,
                    );
                }
            }
            Task::none()
        }
        #[cfg(not(target_arch = "wasm32"))]
        ChatMessage::CreateTaskPlan | ChatMessage::RunTaskPlan => {
            let i18n = crate::app::i18n::I18n::new(app.general_settings.desktop_locale);
            let (id, prompt) = if matches!(message, ChatMessage::CreateTaskPlan) {
                ("create-task-plans", format!("{}\n", i18n.__("请输入你的计划：")))
            } else {
                ("run-task-plan-sessions", i18n.__("请贴出你的计划任务路径或者计划列表：").to_owned())
            };
            select_bundled_skill(app, id, prompt, None)
        }
        #[cfg(not(target_arch = "wasm32"))]
        ChatMessage::GitCommitChinese | ChatMessage::GitCommitEnglish => {
            let i18n = crate::app::i18n::I18n::new(app.general_settings.desktop_locale);
            let chinese = i18n.__("请使用中文提交，按照功能合理拆分。");
            let english = i18n.__("请使用英文提交，按照功能合理拆分。");
            let prompt = if matches!(message, ChatMessage::GitCommitChinese) { chinese } else { english };
            let previous = app.session_state.input_text.as_str();
            let replace = [chinese, english].into_iter().find(|value| *value == previous);
            select_bundled_skill(app, "git-commit", prompt.to_owned(), replace)
        }
        #[cfg(not(target_arch = "wasm32"))]
        ChatMessage::SelectComputerControl => {
            app.session_state.input_popovers.set_media_shortcuts(false);
            let runtime = app.current_session_runtime();
            if runtime.acp_agent.is_some() || runtime.is_employee_chat() {
                return Task::none();
            }
            app.computer_control_settings
                .reset_for_endpoint(&crate::app::gateway_client_endpoint());
            if app
                .computer_control_settings
                .status
                .as_ref()
                .is_some_and(|status| !status.native_apps.enabled)
            {
                return Task::done(Message::View(message::ViewMessage::OpenSystemSettingsTab(
                    desktop_settings_shell::SystemTab::ComputerControl,
                )));
            }

            let tool_id = config_tools::COMPUTER_CONTROL_TOOL_ID;
            if app
                .session_allowed_tools_for_request(&runtime)
                .is_some_and(|tools| !tools.iter().any(|id| id == tool_id))
            {
                return app.show_localized_toast(
                    crate::app::state::ToastKind::Warning,
                    "当前会话未启用电脑操控",
                    vec![],
                );
            }
            let selector = &mut app.current_session_runtime_mut().tool_selector;
            if !selector.is_manual_tool_selected(tool_id) {
                selector.toggle_manual_tool(tool_id);
            }
            shared::focus_input_editor(app)
        }
        #[cfg(not(target_arch = "wasm32"))]
        ChatMessage::SelectMemoCreate | ChatMessage::SelectStickyCreate => {
            app.session_state.input_popovers.set_media_shortcuts(false);
            let runtime = app.current_session_runtime();
            if runtime.acp_agent.is_some() || runtime.is_employee_chat() {
                return Task::none();
            }
            let (tool_id, disabled_notice) = if matches!(message, ChatMessage::SelectMemoCreate) {
                (config_tools::MEMO_CREATE_TOOL_ID, "当前会话未启用新建备忘录")
            } else {
                (config_tools::STICKY_CREATE_TOOL_ID, "当前会话未启用新建便签")
            };
            if app
                .session_allowed_tools_for_request(&runtime)
                .is_some_and(|tools| !tools.iter().any(|id| id == tool_id))
            {
                return app.show_localized_toast(
                    crate::app::state::ToastKind::Warning,
                    disabled_notice,
                    vec![],
                );
            }
            let selector = &mut app.current_session_runtime_mut().tool_selector;
            if !selector.is_manual_tool_selected(tool_id) {
                selector.toggle_manual_tool(tool_id);
            }
            shared::focus_input_editor(app)
        }
        #[cfg(not(target_arch = "wasm32"))]
        ChatMessage::WorkbenchTaskSchedulerPageChanged(page) => workbench_task::set_page(app, page),
        #[cfg(not(target_arch = "wasm32"))]
        ChatMessage::WorkbenchTaskAgentsLoaded(id, result) => workbench_task::agents_loaded(app, id, result),
        #[cfg(not(target_arch = "wasm32"))]
        ChatMessage::WorkbenchTaskNative(event) => workbench_task::native(app, event),
        #[cfg(not(target_arch = "wasm32"))]
        ChatMessage::WorkbenchTaskModelSelected(model) => workbench_task::select_model(app, model),
        #[cfg(not(target_arch = "wasm32"))]
        ChatMessage::WorkbenchTaskTuiSelected(app_id) => workbench_task::select_tui(app, &app_id),
        #[cfg(target_arch = "wasm32")]
        ChatMessage::WorkbenchTaskSchedulerPageChanged(_)
        | ChatMessage::WorkbenchTaskAgentsLoaded(_, _)
        | ChatMessage::WorkbenchTaskNative(_)
        | ChatMessage::WorkbenchTaskModelSelected(_)
        | ChatMessage::WorkbenchTaskTuiSelected(_) => Task::none(),
        ChatMessage::MediaPromptSelected(prompt) => append_media_prompt(app, prompt, None, None),
        #[cfg(not(target_arch = "wasm32"))]
        ChatMessage::SelectVideoEditorSkill
        | ChatMessage::SelectKnowledgeBaseSkill
        | ChatMessage::SelectAppDevelopmentSkill
        | ChatMessage::SelectAppManagementSkill
        | ChatMessage::SelectSkillDevelopmentSkill
        | ChatMessage::SelectSkillManagementSkill => {
            use crate::app::skill_hub::LoadState;

            let (slug, install_hint) = match message {
                ChatMessage::SelectKnowledgeBaseSkill => {
                    ("shiju-knowledge-base", "请在识矩技能中安装识矩知识库")
                }
                ChatMessage::SelectAppDevelopmentSkill => {
                    ("shiju-app", "请在识矩技能中安装识矩应用")
                }
                ChatMessage::SelectAppManagementSkill => {
                    ("shiju-app-admin", "请在识矩技能中安装识矩应用管理")
                }
                ChatMessage::SelectSkillDevelopmentSkill => {
                    ("skill-creator", "请在识矩技能中安装识矩业务技能创建器")
                }
                ChatMessage::SelectSkillManagementSkill => {
                    ("skill-publish", "请在识矩技能中安装识矩业务技能发布器")
                }
                _ => ("cutvideo", "请在识矩技能中安装识矩剪辑"),
            };
            app.session_state.input_popovers.set_media_shortcuts(false);
            let LoadState::Loaded(skills) = &app.expert_hub.installed else {
                return update(app, ChatMessage::ToggleShijuSkillMenu);
            };
            let mut matches = skills.iter().filter(|skill| skill.slug == slug);
            let Some(skill) = matches.next() else {
                return app.show_localized_toast(
                    crate::app::state::ToastKind::Info,
                    install_hint,
                    vec![],
                );
            };
            if matches.next().is_some() {
                return update(app, ChatMessage::ToggleShijuSkillMenu);
            }
            let skill_id = skill.skill_id;
            if app.current_session_runtime_ref().is_some_and(|runtime| {
                runtime.tool_selector.is_shiju_skill_selected(skill_id)
            }) {
                return Task::none();
            }
            let select = update(app, ChatMessage::SelectShijuSkill(skill_id));
            Task::batch([
                select,
                Task::done(Message::Account(message::AccountMessage::PrepareNativeShijuSkill)),
            ])
        }
        ChatMessage::QuickMessageSelected(index) => {
            app.session_state.input_popovers.quick_message_group = None;
            let Some(item) = app.general_settings.quick_messages.get(index).cloned() else {
                return Task::none();
            };
            use desktop_chat_input::input_panel::quick_actions::{self, Effect};
            let project = app.navigation_tabs.project_path.clone();
            let session = app.session_state.active_session_id.clone();
            let directory = session.as_deref().and_then(|id| app.known_session_directory(id));
            let git_path = git_quick_action_path(app);
            let has_git_changes = !app.git.git_changed_files.is_empty();
            let effect = quick_actions::apply(&item, quick_actions::Context {
                project: project.as_deref(), session: session.as_deref(), session_directory: directory.as_deref(),
                git_path: git_path.as_deref(), has_git_changes,
            });
            match effect {
                Effect::Draft { text, send } => {
                    if send && app.current_session_runtime_ref().is_some_and(|runtime| runtime.native_blocked()) {
                        return app.show_localized_toast(crate::app::state::ToastKind::Warning, "请等待原生选项确认或重新选择", vec![]);
                    }
                    quick_actions::apply_draft(&mut app.current_session_runtime_mut().input_editor, &text, send);
                    shared::sync_global_input_editor_if_needed(app);
                    if send { Task::done(Message::Chat(ChatMessage::SendPressed)) } else { Task::none() }
                },
                Effect::Warning(source) => app.show_localized_toast(crate::app::state::ToastKind::Warning, source, vec![]),
                Effect::CreateSession(path) => Task::done(Message::Project(message::ProjectMessage::ProjectCreateSession(path))),
                Effect::Compact { session, project } => Task::done(Message::Chat(ChatMessage::CompactSessionRequested { session_id: session, project_path: project })),
                Effect::RefreshGit => Task::done(Message::Project(message::ProjectMessage::FileManagerRefreshChanges)),
                Effect::SelectGit => Task::done(Message::Git(message::GitMessage::SelectAllVisibleFileLines(app.git.git_changed_files.clone()))),
                Effect::InvertGit => Task::done(Message::Git(message::GitMessage::InvertVisibleFileLines(app.git.git_changed_files.clone()))),
                Effect::StageGit => Task::done(Message::Git(message::GitMessage::StageAll)),
                Effect::CommitGit { project, stage_all } => Task::done(Message::Chat(ChatMessage::GenerateGitCommitMessage {
                    project_path: project, action: if stage_all { crate::app::state::QuickMessageGitCommitAction::StageAllAndCommit } else { crate::app::state::QuickMessageGitCommitAction::CommitSelected },
                })),
            }
        }
        ChatMessage::RecommendedPromptMenuChanged(open) => {
            app.session_state.input_popovers.set_recommended_prompt(open);
            Task::none()
        }
        ChatMessage::ShortcutSearchChanged(query) => {
            let popovers = &mut app.session_state.input_popovers;
            let opening = popovers.shortcut_search.is_none() && query.is_some()
                && (popovers.media_shortcuts || popovers.shiju_skill);
            popovers.shortcut_search = query;
            if opening {
                return iced::widget::operation::focus(
                    desktop_chat_input::input_panel::quick_messages::shortcut_search_id(),
                );
            }
            Task::none()
        }
        ChatMessage::QuickMessageGroupChanged(group) => {
            app.session_state.input_popovers.set_quick_message_group(group);
            if group == Some(config_ui::QuickMessageGroup::General) {
                return iced::widget::operation::focus(
                    desktop_chat_input::input_panel::quick_messages::shortcut_search_id(),
                );
            }
            Task::none()
        }
        ChatMessage::EmployeeCommandMenuChanged(open) => {
            let open = open && employee_commands_available(app);
            app.session_state.input_popovers.set_employee_commands(open);
            Task::none()
        }
        ChatMessage::EmployeeCommandSelected { input, needs_argument } => {
            use iced::widget::text_editor;

            app.session_state.input_popovers.set_employee_commands(false);
            if !employee_commands_available(app) {
                return Task::none();
            }
            let mut editor = text_editor::Content::with_text(input);
            editor.perform(text_editor::Action::Move(text_editor::Motion::DocumentEnd));
            let runtime = app.current_session_runtime_mut();
            let previous_editor = std::mem::replace(&mut runtime.input_editor, editor);
            let previous_collaboration = std::mem::take(&mut runtime.collaboration);
            let previous_media_model = runtime.pending_media_model.take();
            if needs_argument {
                app.input_suggestions.clear_files();
                app.input_suggestions.clear_slash();
                app.session_state.files.clear();
                app.session_state.input_text = input.to_owned();
                shared::sync_global_input_editor_if_needed(app);
                app.focus_area = crate::app::FocusArea::None;
                shared::focus_input_editor(app)
            } else {
                let previous_files = std::mem::take(&mut app.session_state.files);
                let task = super::session::update(app, ChatMessage::SendPressed);
                let runtime = app.current_session_runtime_mut();
                runtime.input_editor = previous_editor;
                runtime.collaboration = previous_collaboration;
                runtime.pending_media_model = previous_media_model;
                app.session_state.files = previous_files;
                shared::sync_global_input_editor_if_needed(app);
                task
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        ChatMessage::ToggleShijuSkillMenu => {
            if !app.session_state.input_popovers.toggle_shiju_skill() {
                return Task::none();
            }
            Task::batch([
                Task::done(Message::SkillHub(
                    message::SkillHubMessage::EnsureInstalledSkillsLoaded,
                )),
                Task::done(Message::Account(message::AccountMessage::PrepareNativeShijuSkill)),
            ])
        }
        #[cfg(not(target_arch = "wasm32"))]
        ChatMessage::SelectShijuSkill(skill_id) => {
            let selection = match &app.expert_hub.installed {
                crate::app::skill_hub::LoadState::Loaded(skills) => {
                    skills.iter().find(|skill| skill.skill_id == skill_id).map(|skill| {
                        crate::app::state::ShijuSkillSelection::new(
                            skill.skill_id,
                            skill.slug.clone(),
                            skill.name.clone(),
                        )
                    })
                }
                _ => None,
            };
            let Some(selection) = selection else {
                return Task::none();
            };

            app.current_session_runtime_mut().tool_selector.toggle_shiju_skill(selection);
            Task::none()
        }
        #[cfg(target_arch = "wasm32")]
        ChatMessage::ToggleShijuSkillMenu
        | ChatMessage::SelectShijuSkill(_)
        | ChatMessage::SelectVideoEditorSkill
        | ChatMessage::SelectKnowledgeBaseSkill
        | ChatMessage::SelectAppDevelopmentSkill
        | ChatMessage::SelectAppManagementSkill
        | ChatMessage::SelectSkillDevelopmentSkill
        | ChatMessage::SelectSkillManagementSkill => {
            app.show_localized_toast(crate::app::state::ToastKind::Warning, "识矩原生技能管理请使用桌面端", vec![])
        }
        ChatMessage::StopPlanRun(task_id) => {
            let task_id = task_id.trim().to_string();
            if task_id.is_empty() {
                return app.show_localized_toast(
                    crate::app::state::ToastKind::Warning,
                    "无法停止：plan-run task ID 为空",
                    vec![],
                );
            }
            let result_task_id = task_id.clone();
            Task::perform(
                async move {
                    desktop_session::session_gateway::gateway_task_plan_run_stop_async(crate::app::config::gateway_client_endpoint(), &task_id).await
                },
                move |result| {
                    Message::Chat(ChatMessage::StopPlanRunFinished {
                        task_id: result_task_id,
                        result,
                    })
                },
            )
        }
        ChatMessage::StopPlanRunFinished { task_id, result } => match result {
            Ok(status) if status.task_id == task_id => app.show_localized_toast(
                crate::app::state::ToastKind::Info,
                "已请求停止，正在等待运行状态收敛",
                vec![],
            ),
            Ok(status) => app.show_localized_toast(
                crate::app::state::ToastKind::Error,
                "停止 plan-run 失败：响应任务不匹配（请求 %s，响应 %s）",
                vec![task_id.into(), status.task_id.into()],
            ),
            Err(error) => app.show_localized_toast(
                crate::app::state::ToastKind::Error,
                "停止 plan-run 失败：%s",
                vec![format!("{}", error).into()],
            ),
        },
        ChatMessage::OpenInputContextMenu { x, y } => {
            context_menus::handle_open_input_context_menu(app, x, y)
        }
        ChatMessage::CloseInputContextMenu => context_menus::handle_close_input_context_menu(app),
        ChatMessage::CopyInputSelection => context_menus::handle_copy_input_selection(app),
        ChatMessage::CutInputSelection => context_menus::handle_cut_input_selection(app),
        ChatMessage::PasteIntoInput => context_menus::handle_paste_into_input(app),
        ChatMessage::ClipboardPasteResolved(payload) => {
            context_menus::handle_clipboard_paste_resolved(app, payload)
        }
        ChatMessage::SelectAllInput => context_menus::handle_select_all_input(app),
        ChatMessage::Mention(event) => file_search::handle_mention(app, event),
        ChatMessage::InputEditorAction(action) => {
            file_search::handle_input_editor_action(app, action)
        }
        ChatMessage::MessageEditorAction(idx, action) => {
            editor_actions::handle_message_editor_action(app, idx, action)
        }
        ChatMessage::SpecialTextEditorAction(msg_idx, text_idx, action) => {
            editor_actions::handle_special_text_editor_action(app, msg_idx, text_idx, action)
        }
        ChatMessage::ToolTextEditorAction(msg_idx, tool_idx, text_idx, action) => {
            editor_actions::handle_tool_text_editor_action(app, msg_idx, tool_idx, text_idx, action)
        }
        ChatMessage::MarkdownBlockEditorAction(msg_idx, text_idx, block_idx, action) => {
            editor_actions::handle_markdown_block_editor_action(
                app, msg_idx, text_idx, block_idx, action,
            )
        }
        ChatMessage::ThinkEditorAction(msg_idx, think_idx, action) => {
            editor_actions::handle_think_editor_action(app, msg_idx, think_idx, action)
        }
        ChatMessage::ScrollChanged { offset_y: rel_y, absolute_offset_y, viewport_h } => {
            let outcome = apply_chat_scroll_changed(app, rel_y, absolute_offset_y, viewport_h);
            let history_task = if rel_y <= 0.08 {
                app.session_state.active_session_id.clone().and_then(
                    |session_id| {
                        let directory = app.known_session_directory(&session_id)
                            .filter(|path| !path.trim().is_empty())
                            .or_else(|| app.navigation_tabs.project_path.clone())?;
                        let request = app.session_state.paged_chat_timeline.as_mut().and_then(|timeline| {
                            let cursor = timeline.before_cursor()?.to_owned();
                            timeline.begin_prepend(&cursor).then(|| (timeline.generation(), cursor))
                        });
                        request.map(|(generation, cursor)| {
                            crate::app::message::project::helpers::load_session_history_page_task(
                                directory,
                                session_id,
                                generation,
                                cursor,
                            )
                        })
                    },
                )
            } else {
                None
            };
            let chunk_task = if !outcome.pending_chunk_starts.is_empty()
                && let Some(session_id) = app.session_state.active_session_id.clone()
            {
                app.mark_chat_ui_chunks_preparing(&outcome.pending_chunk_starts);
                Some(crate::app::message::project::prepare_session_ui_chunks_task(
                    session_id,
                    app.active_shared_chat_messages(),
                    outcome.pending_chunk_starts,
                    None,
                    app.general_settings.dialogue_flow_show_reasoning_summary,
                ))
            } else {
                None
            };
            let measure_task = outcome.measure_visible_messages
                .then(|| super::measure_visible_chat_messages_task(app));

            let tasks =
                [history_task, chunk_task, measure_task].into_iter().flatten().collect::<Vec<_>>();
            if tasks.is_empty() { Task::none() } else { Task::batch(tasks) }
        }
        ChatMessage::VisibleMessageMeasurements(measurements) => {
            let before = app.chat_view.chat_virtualizer.window();
            if apply_chat_message_measurements(app, measurements) {
                let after = app.chat_view.chat_virtualizer.window();
                if after.render_start_idx < before.render_start_idx
                    || after.render_end_idx > before.render_end_idx
                {
                    return super::measure_visible_chat_messages_task(app);
                }
            }
            Task::none()
        }
        ChatMessage::ScrollToBottom => super::scroll_chat_to_bottom_task(app),
        ChatMessage::FollowupScrollToBottom { session_id, generation } => {
            if app.session_state.active_session_id != session_id
                || app.chat_interaction.chat_autoscroll_generation != generation
                || !app.chat_view.chat_auto_scroll
            {
                return Task::none();
            }
            iced::widget::operation::snap_to(
                app.chat_view.chat_scroll_id.clone(),
                iced::widget::scrollable::RelativeOffset { x: Some(0.0), y: Some(1.0) },
            )
            .map(|_: ()| Message::CopyDone)
        }
        ChatMessage::LocateChatMessage(message_id) => shared::locate_chat_message(app, &message_id),
        ChatMessage::LocateChatMessageIndex(target_idx) => {
            shared::locate_chat_message_index(app, target_idx)
        }
        ChatMessage::ToggleFullscreen => {
            match app.navigation_mode.workspace_mode {
                WorkspaceMode::Code => {
                    app.chat_interaction.chat_panel_fullscreen = !app.chat_interaction.chat_panel_fullscreen;
                    app.chat_interaction.chat_panel_half_fullscreen = false;
                    if app.chat_interaction.chat_panel_fullscreen {
                        app.git.git_diff_fullscreen = false;
                        app.git.git_diff_half_fullscreen = false;
                    }
                }
                WorkspaceMode::Work => {
                    app.navigation_workspace.work_chat_fullscreen = !app.navigation_workspace.work_chat_fullscreen;
                    app.navigation_workspace.work_chat_half_fullscreen = false;
                    if app.navigation_workspace.work_chat_fullscreen {
                        app.navigation_workspace.work_resource_fullscreen = false;
                        app.navigation_workspace.work_resource_half_fullscreen = false;
                    }
                }
            }
            finish_chat_layout_toggle(app)
        }
        ChatMessage::ToggleHalfFullscreen => {
            match app.navigation_mode.workspace_mode {
                WorkspaceMode::Code => {
                    app.chat_interaction.chat_panel_half_fullscreen = !app.chat_interaction.chat_panel_half_fullscreen;
                    app.chat_interaction.chat_panel_fullscreen = false;
                    if app.chat_interaction.chat_panel_half_fullscreen {
                        app.git.git_diff_fullscreen = false;
                        app.git.git_diff_half_fullscreen = false;
                    }
                }
                WorkspaceMode::Work => {
                    app.navigation_workspace.work_chat_half_fullscreen = !app.navigation_workspace.work_chat_half_fullscreen;
                    app.navigation_workspace.work_chat_fullscreen = false;
                    if app.navigation_workspace.work_chat_half_fullscreen {
                        app.navigation_workspace.work_resource_fullscreen = false;
                        app.navigation_workspace.work_resource_half_fullscreen = false;
                    }
                }
            }
            finish_chat_layout_toggle(app)
        }
        ChatMessage::FullscreenOverlayEntered => {
            app.chat_interaction.show_chat_fullscreen_overlay = true;
            Task::none()
        }
        ChatMessage::FullscreenOverlayExited => {
            app.chat_interaction.show_chat_fullscreen_overlay = false;
            Task::none()
        }
        ChatMessage::ToggleUserMessage(idx) | ChatMessage::ToggleThreads(idx) => {
            use crate::app::models::ChatRole;
            let role = if matches!(message, ChatMessage::ToggleThreads(_)) {
                ChatRole::Assistant
            } else {
                ChatRole::User
            };
            if !app.chat_view.chat.get(idx).is_some_and(|entry| entry.role == role) {
                return Task::none();
            }
            desktop_session::message::chat::input::interactions::toggle_user_message(&mut app.chat_view.chat_message_expanded, idx);
            app.chat_view.chat_message_measured_heights.remove(&idx);
            app.chat_view.chat_virtualizer.preserve_current_anchor_around();
            app.refine_chat_message_estimated_heights(idx, idx.saturating_add(1));
            super::measure_visible_chat_messages_task(app)
        }
        ChatMessage::ToggleThink(msg_idx, think_idx, default_expanded) => {
            let next_expanded = desktop_session::message::chat::input::interactions::toggle_think(
                &mut app.chat_view.chat_think_expanded, &mut app.chat_view.chat_think_collapsed,
                msg_idx, think_idx, default_expanded,
            );

            if app.chat_view.chat_auto_scroll {
                app.refine_chat_message_estimated_heights(msg_idx, msg_idx.saturating_add(1));
                if next_expanded {
                    return super::scroll_chat_to_bottom_with_followups(app);
                }
                app.chat_view.chat_virtualizer.snap_to_tail();
                app.sync_chat_virtualizer_compat_fields();
            } else {
                app.chat_view.chat_virtualizer.preserve_current_anchor_around();
                app.refine_chat_message_estimated_heights(msg_idx, msg_idx.saturating_add(1));
            }

            super::measure_visible_chat_messages_task(app)
        }
        ChatMessage::ThinkHover(msg_idx, think_idx) => {
            let key = desktop_session::message::chat::input::interactions::block_key(msg_idx, think_idx);
            app.chat_interaction.chat_think_hovered_idx = Some(key);
            Task::none()
        }
        ChatMessage::ThinkHoverLeave => {
            app.chat_interaction.chat_think_hovered_idx = None;
            Task::none()
        }
        ChatMessage::ToggleToolFile(msg_idx, tool_idx, path) => {
            desktop_session::message::chat::input::interactions::toggle_tool_file(
                &mut app.chat_view.chat_tool_file_expanded, msg_idx, tool_idx, &path,
            );
            app.chat_view.chat_message_measured_heights.remove(&msg_idx);
            if app.chat_view.chat_auto_scroll {
                app.refine_chat_message_estimated_heights(msg_idx, msg_idx.saturating_add(1));
                app.chat_view.chat_virtualizer.snap_to_tail();
                app.sync_chat_virtualizer_compat_fields();
            } else {
                app.chat_view.chat_virtualizer.preserve_current_anchor_around();
                app.refine_chat_message_estimated_heights(msg_idx, msg_idx.saturating_add(1));
            }
            super::measure_visible_chat_messages_task(app)
        }
        ChatMessage::ToggleTool(msg_idx, tool_idx) => {
            desktop_session::message::chat::input::interactions::toggle_tool_block(
                &mut app.chat_view.chat_tool_expanded, msg_idx, tool_idx,
            );
            app.chat_view.chat_message_measured_heights.remove(&msg_idx);
            if app.chat_view.chat_auto_scroll {
                app.refine_chat_message_estimated_heights(msg_idx, msg_idx.saturating_add(1));
                app.chat_view.chat_virtualizer.snap_to_tail();
                app.sync_chat_virtualizer_compat_fields();
            } else {
                app.chat_view.chat_virtualizer.preserve_current_anchor_around();
                app.refine_chat_message_estimated_heights(msg_idx, msg_idx.saturating_add(1));
            }
            super::measure_visible_chat_messages_task(app)
        }
        ChatMessage::ToolFileHover(key) => {
            app.chat_interaction.chat_tool_file_hovered = Some(key);
            Task::none()
        }
        ChatMessage::ToolFileHoverLeave => {
            app.chat_interaction.chat_tool_file_hovered = None;
            Task::none()
        }
        ChatMessage::ToolHover(msg_idx, tool_idx) => {
            let key = desktop_session::message::chat::input::interactions::block_key(msg_idx, tool_idx);
            app.chat_interaction.chat_tool_hovered_idx = Some(key);
            Task::none()
        }
        ChatMessage::ToolHoverLeave => {
            app.chat_interaction.chat_tool_hovered_idx = None;
            app.chat_interaction.chat_tool_file_hovered = None;
            Task::none()
        }
        ChatMessage::ToggleExploreSummary(msg_idx, tool_idx) => {
            desktop_session::message::chat::input::interactions::toggle_tool_block(
                &mut app.chat_view.chat_explore_expanded, msg_idx, tool_idx,
            );
            Task::none()
        }
        ChatMessage::OpenToolDetail(msg_idx, tool_idx, raw) => {
            handle_open_tool_detail(app, msg_idx, tool_idx, raw, None)
        }
        ChatMessage::CopyToolDetail(kind) => tool_detail::handle_copy_tool_detail(app, kind),
        ChatMessage::ToolDetailCopyFinished(request, succeeded) => {
            tool_detail::handle_tool_detail_copy_finished(app, request, succeeded)
        }
        ChatMessage::ToolDetailCopyExpired(request) => {
            tool_detail::handle_tool_detail_copy_expired(app, request)
        }
        ChatMessage::ToolDetailEditorAction(action) => {
            tool_detail::handle_tool_detail_editor_action(app, action)
        }
        ChatMessage::ToolDetailUndo => tool_detail::handle_tool_detail_undo(app),
        ChatMessage::ToolDetailRedo => tool_detail::handle_tool_detail_redo(app),
        ChatMessage::ToolDetailOpenContextMenu { x, y } => {
            tool_detail::handle_tool_detail_open_context_menu(app, x, y)
        }
        ChatMessage::ToolDetailCloseContextMenu => {
            tool_detail::handle_tool_detail_close_context_menu(app)
        }
        ChatMessage::ToolDetailContextMenuCopy => {
            tool_detail::handle_tool_detail_context_menu_copy(app)
        }
        ChatMessage::ToolDetailContextMenuCut => {
            tool_detail::handle_tool_detail_context_menu_cut(app)
        }
        ChatMessage::ToolDetailContextMenuPaste => {
            tool_detail::handle_tool_detail_context_menu_paste(app)
        }
        ChatMessage::ToolDetailContextMenuDelete => {
            tool_detail::handle_tool_detail_context_menu_delete(app)
        }
        ChatMessage::ToolDetailEditorWheelScrolled { delta, viewport_height } => {
            tool_detail::handle_tool_detail_editor_wheel_scrolled(app, delta, viewport_height)
        }
        ChatMessage::ToolDetailScrollbarChanged { top_line, viewport_height } => {
            tool_detail::handle_tool_detail_scrollbar_changed(app, top_line, viewport_height)
        }
        ChatMessage::CloseToolDetail => tool_detail::handle_close_tool_detail(app),
        ChatMessage::ToggleTodoPanel => {
            if desktop_session::message::chat::input::interactions::toggle_todo_panel(
                &mut app.todo_state.chat_todo_expanded, &mut app.todo_state.chat_todo_anim,
            ) {
                message::after(Duration::from_millis(16), Message::Chat(ChatMessage::TodoAnimTick))
            } else {
                Task::none()
            }
        }

        ChatMessage::SetTodoPanelPlacement(placement) => {
            app.todo_state.chat_todo_placement = placement;
            desktop_session::message::chat::input::interactions::show_todo_panel(&mut app.todo_state.chat_todo_expanded, &mut app.todo_state.chat_todo_anim);
            Task::none()
        }
        ChatMessage::TodoAnimTick => {
            if desktop_session::message::chat::input::interactions::tick_todo_panel(
                app.todo_state.chat_todo_expanded, &mut app.todo_state.chat_todo_anim,
            ) {
                message::after(Duration::from_millis(16), Message::Chat(ChatMessage::TodoAnimTick))
            } else {
                Task::none()
            }
        }

        ChatMessage::FileSearchInputChanged(value) => {
            file_search::handle_file_search_input_changed(app, value)
        }
        ChatMessage::FileSearchRefreshDue => file_search::handle_file_search_refresh_due(app),
        ChatMessage::FileSearchNavigateUp => file_search::handle_file_search_navigate_up(app),
        ChatMessage::FileSearchNavigateDown => file_search::handle_file_search_navigate_down(app),
        ChatMessage::FileSearchSelectCurrent => file_search::handle_file_search_select_current(app),
        ChatMessage::FileSearchSelect(path) => file_search::handle_file_search_select(app, path),
        ChatMessage::SlashPaletteClosed => slash_palette::handle_slash_palette_closed(app),
        ChatMessage::SlashPaletteNavigateUp => slash_palette::handle_slash_palette_navigate_up(app),
        ChatMessage::SlashPaletteNavigateDown => {
            slash_palette::handle_slash_palette_navigate_down(app)
        }
        ChatMessage::SlashPaletteSelectCurrent => {
            slash_palette::handle_slash_palette_select_current(app)
        }
        ChatMessage::SlashPaletteSelect { kind, id } => {
            slash_palette::handle_slash_palette_select(app, kind, id)
        }
        ChatMessage::SlashPaletteExpandKind(kind) => {
            slash_palette::handle_slash_palette_expand_kind(app, kind)
        }
        ChatMessage::RemoveFileReference(file_path) => {
            file_search::handle_remove_file_reference(app, file_path)
        }
        ChatMessage::FileReferenceHoverChanged(value) => {
            app.input_suggestions.file_ref_hovered_index = value;
            Task::none()
        }
        ChatMessage::ToolFilesFilterChanged(value) => {
            app.input_suggestions.tool_files_filter = value;
            Task::none()
        }
        ChatMessage::TaskModeToggled(value) => task_mode::handle_task_mode_toggled(app, value),
        ChatMessage::WorkflowModeToggled(value) => {
            task_mode::handle_workflow_mode_toggled(app, value)
        }
        ChatMessage::GoalModeToggled(value) => task_mode::handle_goal_mode_toggled(app, value),
        ChatMessage::TaskModePriorityChanged(value) => {
            task_mode::handle_task_mode_priority_changed(app, value)
        }
        ChatMessage::TaskModeModelChanged(model) => {
            task_mode::handle_task_mode_model_changed(app, model)
        }
        ChatMessage::TaskModeExecutorChanged(executor) => {
            task_mode::handle_task_mode_executor_changed(app, executor)
        }
        ChatMessage::TaskModeReasoningEffortChanged(reasoning_effort) => {
            task_mode::handle_task_mode_reasoning_effort_changed(app, reasoning_effort)
        }
        ChatMessage::InputAreaDragDrop => file_search::handle_input_area_drag_drop(app),
        ChatMessage::InputAreaDragHoverChanged(value) => {
            app.file_tree_interaction.input_drop_hovered = value;
            Task::none()
        }
        ChatMessage::OpenFileMenu(request) => file_menu::open(app, request),
        ChatMessage::FileMenuAction(action) => file_menu::apply(app, action),
        ChatMessage::FileMenuFinished(generation, result) => file_menu::finish(app, generation, result),
        ChatMessage::OpenMessageContextMenu { target, x, y, text } => {
            context_menus::handle_open_message_context_menu(app, target, x, y, text)
        }
        ChatMessage::OpenChatMessageContextMenu { target, x, y, session_id, message_idx } => {
            if app.session_state.active_session_id.as_deref() != Some(session_id.as_str()) {
                return Task::none();
            }
            let Some(text) =
                crate::app::components::chat_panel::message_view::chat_message_action_text(
                    app,
                    message_idx,
                    true,
                )
            else {
                return Task::none();
            };
            context_menus::handle_open_message_context_menu(app, target, x, y, text)
        }
        ChatMessage::CloseMessageContextMenu => {
            context_menus::handle_close_message_context_menu(app)
        }
        ChatMessage::OpenForkSessionDialog(anchor) => {
            context_menus::handle_open_fork_session_dialog(app, anchor)
        }
        ChatMessage::CloseForkSessionDialog => context_menus::handle_close_fork_session_dialog(app),
        ChatMessage::ToggleResetMenu(msg_idx) => {
            context_menus::handle_toggle_reset_menu(app, msg_idx)
        }
        ChatMessage::CloseResetMenu => context_menus::handle_close_reset_menu(app),
        ChatMessage::CopyContextMenuText => context_menus::handle_copy_context_menu_text(app),
        ChatMessage::AppendContextMenuText => context_menus::handle_append_context_menu_text(app),
        ChatMessage::AddContextMenuTextToMemos => {
            context_menus::handle_add_context_menu_text_to_memos(app)
        }
        ChatMessage::AddContextMenuTextToStickies => {
            context_menus::handle_add_context_menu_text_to_stickies(app)
        }
        ChatMessage::SearchContextMenuWithBaidu => {
            context_menus::handle_search_context_menu_with_baidu(app)
        }
        ChatMessage::SearchContextMenuWithGoogle => {
            context_menus::handle_search_context_menu_with_google(app)
        }
        ChatMessage::SearchContextMenuWithBing => {
            context_menus::handle_search_context_menu_with_bing(app)
        }
        _ => Task::none(),
    }
}

fn chat_layout_scroll_target(app: &App) -> f32 {
    if app.chat_view.chat_auto_scroll {
        1.0
    } else {
        app.chat_view.chat_virtualizer.relative_y()
    }
}

fn finish_chat_layout_toggle(app: &mut App) -> Task<Message> {
    app.fullscreen_layout_settling = true;
    let settled = message::after(
        Duration::from_millis(180),
        Message::View(message::ViewMessage::FullscreenLayoutSettled),
    );
    if app.chat_view.chat.is_empty() {
        return settled;
    }

    // Switching panel parents can rebuild the scrollable. Restore it on the
    // new tree immediately so the settle timer cannot undo a later user scroll.
    let restore = iced::widget::operation::snap_to(
        app.chat_view.chat_scroll_id.clone(),
        iced::widget::scrollable::RelativeOffset {
            x: None,
            y: Some(chat_layout_scroll_target(app)),
        },
    )
    .map(|_: ()| Message::CopyDone);
    Task::batch([restore, super::measure_visible_chat_messages_task(app), settled])
}

pub(crate) fn apply_chat_scroll_changed(
    app: &mut App,
    rel_y: f32,
    absolute_offset_y: f32,
    viewport_h: f32,
) -> ChatScrollUpdateOutcome {
    if app.chat_view.chat_virtualizer.len() != app.chat_view.chat.len() {
        app.sync_chat_message_estimated_heights_len();
    }
    let outcome = desktop_chat_view::scroll_update::apply_scroll_changed(
        &mut app.chat_view.chat_virtualizer, &mut app.chat_view.chat_auto_scroll, &mut app.chat_interaction.chat_autoscroll_generation,
        app.chat_interaction.chat_autoscroll_hold_until_ms, rel_y, absolute_offset_y, viewport_h, super::now_ms,
    );
    app.sync_chat_scroll_compat_fields();
    let visible_range = outcome.visible_range;
    let pending_chunk_starts = if outcome.visible_range_changed || outcome.viewport_changed {
        app.prune_chat_heavy_editor_caches(visible_range.0, visible_range.1);
        app.pending_chat_ui_chunk_starts(visible_range.0, visible_range.1, true)
    } else {
        Vec::new()
    };

    ChatScrollUpdateOutcome {
        visible_range,
        pending_chunk_starts,
        measure_visible_messages: outcome.measure_visible_messages,
        viewport_or_offset_changed: outcome.viewport_or_offset_changed,
    }
}

pub(crate) fn apply_chat_message_measurements(
    app: &mut App,
    measurements: Vec<ChatMessageMeasurement>,
) -> bool {
    if measurements.is_empty() {
        return false;
    }

    if app.chat_view.chat_virtualizer.len() != app.chat_view.chat.len() {
        app.sync_chat_message_estimated_heights_len();
    }

    let changed = desktop_chat_view::scroll_update::apply_targeted_message_measurements(
        &mut app.chat_view.chat_virtualizer, &mut app.chat_view.chat_message_measured_heights, app.chat_view.chat.len(),
        app.session_state.paged_chat_timeline.as_ref(), measurements,
    );

    if changed {
        app.sync_chat_virtualizer_compat_fields();
    }

    changed
}
