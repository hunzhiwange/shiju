use super::shared::{
    close_input_context_menu, focus_input_editor, sync_global_input_editor_if_needed,
};
use crate::app::{App, FocusArea, Message, message};
use iced::time::{Duration, Instant};
use iced::{Task, widget::operation, widget::text_editor};

use desktop_assets::assets::Icon;
use desktop_chat_input::input_panel::{
    file_search::{MenuRow, display_file_search_path},
    input_editor::{AgentEdit, agent_tags::sync_content},
    suggestions::Effects,
};
use desktop_session::message::chat::input::popovers::{
    MentionCatalog as Catalog, MentionChoice as Choice, MentionEvent, MentionRequest,
};
use std::sync::atomic::{AtomicU64, Ordering};

pub(crate) fn scope(app: &App, sequence: u64) -> MentionRequest {
    let root = app.navigation_tabs.project_path.clone();
    let directory = app
        .current_session_runtime_ref()
        .and_then(|r| r.draft.as_ref())
        .filter(|d| Some(&d.project_path) == root.as_ref())
        .map(|d| d.directory.as_str())
        .filter(|d| !d.is_empty())
        .or_else(|| app.chat_file_directory())
        .unwrap_or_default()
        .to_owned();
    MentionRequest {
        window: app.main_window_id,
        account: app.session_state.gateway_user_generation,
        navigation: app.session_state.session_view_cache.navigation_generation,
        project: app.workspace_state.project_id.clone(),
        root,
        directory,
        session: app.session_state.active_session_id.clone(),
        sequence,
    }
}

pub(crate) fn current_menu(app: &App) -> Option<(&MentionRequest, &Catalog)> {
    let (request, catalog) = app.input_suggestions.mentions.as_ref()?;
    (app.input_suggestions.show_file_search && *request == scope(app, request.sequence))
        .then_some((request, catalog))
}

fn load(app: &mut App) -> Task<Message> {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    let request = scope(app, NEXT.fetch_add(1, Ordering::Relaxed));
    if request.directory.is_empty() {
        app.input_suggestions.mentions = Some((request, Catalog::MissingProject));
        return Task::none();
    }
    app.input_suggestions.mentions = Some((request.clone(), Catalog::Loading));
    let client = crate::app::gateway_client();
    let directory = request.directory.clone();
    Task::perform(
        async move {
            use gateway_session::{CollaborationClientError as Error, GatewaySessionClient};
            use vw_api_session::CollaborationError;
            let Ok(client) = client else { return Catalog::Failed };
            match GatewaySessionClient::new(client.transport().clone())
                .collaboration_agents(Some(&directory))
                .await
            {
                Ok(catalog) => Catalog::Ready(catalog.agents),
                Err(Error::Http(401 | 403) | Error::Business(CollaborationError::Denied)) => {
                    Catalog::Denied
                }
                Err(Error::Business(CollaborationError::NoCandidates)) => Catalog::Ready(vec![]),
                Err(Error::Business(CollaborationError::MissingProject)) => Catalog::MissingProject,
                Err(_) => Catalog::Failed,
            }
        },
        move |result| {
            Message::Chat(message::ChatMessage::Mention(MentionEvent::Loaded(
                request.clone(),
                result,
            )))
        },
    )
}

pub(crate) fn rows(app: &App, catalog: &Catalog) -> Vec<MenuRow> {
    let i18n = crate::app::i18n::I18n::new(app.general_settings.desktop_locale);
    let heading = |label: &'static str| MenuRow {
        icon: None,
        label: i18n.__(label).to_owned(),
        choice: None,
    };
    let error = |code: &str| {
        desktop_i18n::input::collaboration_error(code)
            .and_then(|msg| msg.render(i18n).ok())
            .unwrap_or_else(|| i18n.__("不可用").to_owned())
    };
    let query = app.input_suggestions.file_search_query.to_lowercase();
    let matches = |key: &str, name: &str| {
        key.to_lowercase().contains(&query) || name.to_lowercase().contains(&query)
    };
    let mut rows = vec![heading("智能体")];
    match catalog {
        Catalog::Ready(agents) => {
            if agents.is_empty() {
                rows.push(heading("没有可用的协作智能体，请检查项目的委派设置"));
            }
            for agent in agents.iter().filter(|a| matches(&a.key, &a.display_name)) {
                let model = agent.effective_model.as_deref().unwrap_or_else(|| i18n.__("继承"));
                let mut label = format!(
                    "{} · {}\n{} · {}",
                    agent.display_name, agent.key, agent.runtime, model
                );
                if let Some(reason) = agent.unavailable_reason {
                    let code = serde_json::to_value(reason).unwrap_or_default();
                    label.push_str(&format!("\n{}", error(code.as_str().unwrap_or_default())));
                }
                rows.push(MenuRow {
                    icon: Some(Icon::Robot),
                    label,
                    choice: agent
                        .unavailable_reason
                        .is_none()
                        .then(|| Choice::Agent(agent.key.clone())),
                });
            }
            if rows.len() == 1 {
                rows.push(heading("没有匹配的代理。"));
            }
        }
        Catalog::Loading => rows.push(heading("加载中...")),
        Catalog::Denied => rows.push(heading("无权委派此智能体，请选择有权限的智能体")),
        Catalog::MissingProject => rows.push(heading("请先选择协作项目")),
        Catalog::Failed => {
            rows.push(heading("加载失败"));
            rows.push(MenuRow {
                icon: Some(Icon::Robot),
                label: i18n.__("重试").to_owned(),
                choice: Some(Choice::Retry),
            });
        }
    }
    rows.push(heading("文件"));
    if app.input_suggestions.file_search_waiting() {
        rows.push(heading("搜索中..."));
    } else if app.cached_file_search_entries().is_empty() {
        rows.push(heading("没有匹配的文件"));
    } else {
        rows.extend(app.cached_file_search_entries().iter().map(|e| MenuRow {
            icon: Some(if e.is_dir { Icon::FolderOpen } else { Icon::FileText }),
            label: display_file_search_path(&e.path, app.navigation_tabs.project_path.as_deref()),
            choice: Some(Choice::File(e.path.clone())),
        }));
    }
    rows.push(heading("技能"));
    for skill in app
        .skills_settings
        .catalog
        .iter()
        .filter(|s| s.enabled && s.installed && matches(&s.id, &s.title))
    {
        rows.push(MenuRow {
            icon: Some(Icon::Star),
            label: format!("{} · {}", skill.title, skill.id),
            choice: Some(Choice::Skill(skill.id.clone())),
        });
    }
    if rows.last().is_some_and(|r| r.icon.is_none()) {
        rows.push(heading(if app.skills_settings.loading {
            "加载中..."
        } else {
            "没有匹配的技能"
        }));
    }
    rows
}

pub(super) fn handle_input_editor_action(app: &mut App, act: text_editor::Action) -> Task<Message> {
    edit(app, AgentEdit::Action(act))
}

fn edit(app: &mut App, event: AgentEdit) -> Task<Message> {
    app.focus_area = FocusArea::None;
    close_input_context_menu(app);
    let edited = matches!(
        event,
        AgentEdit::Action(text_editor::Action::Edit(_)) | AgentEdit::Undo | AgentEdit::Redo
    );
    let runtime = app.current_session_runtime_mut();
    runtime.sync_collaboration();
    let draft = &mut runtime.collaboration;
    let result = event.apply(draft, &mut runtime.input_editor);
    let query = mention_token(draft).map(|r| draft.body()[r.start + 1..r.end].to_owned());
    let slash =
        desktop_session::message::chat::input::slash_palette::active_slash_query(draft.body())
            .map(str::to_owned);
    sync_global_input_editor_if_needed(app);
    if result.is_err() {
        app.input_suggestions.clear_files();
        return app.show_localized_toast(
            crate::app::state::ToastKind::Error,
            "智能体身份已变更，请刷新列表并重新点名",
            vec![],
        );
    }
    if !edited && !app.input_suggestions.show_file_search && query.is_none() {
        return Task::none();
    }
    let empty = app.skills_settings.catalog.is_empty();
    let loading = app.skills_settings.loading;
    if let Some(query) = query {
        let opening = current_menu(app).is_none();
        let state = &mut app.input_suggestions;
        state.clear_slash();
        if !opening && state.file_search_query == query {
            return Task::none();
        }
        state.show_file_search = true;
        state.file_search_query = query;
        state.file_search_selected_index = 0;
        let files = apply_suggestion_effects(
            app,
            Effects {
                refresh_files: true,
                refresh_skills: opening && empty && !loading,
                ..Default::default()
            },
        );
        return if opening { Task::batch([files, load(app)]) } else { files };
    }
    app.input_suggestions.clear_files();
    if let Some(query) = slash {
        let effects = app.input_suggestions.open_slash(&query, empty, loading);
        return apply_suggestion_effects(app, effects);
    }
    app.input_suggestions.clear_slash();
    Task::none()
}

fn choices(app: &App) -> Vec<Choice> {
    current_menu(app)
        .map(|(_, catalog)| rows(app, catalog).into_iter().filter_map(|r| r.choice).collect())
        .unwrap_or_default()
}

pub(super) fn handle_mention(app: &mut App, event: MentionEvent) -> Task<Message> {
    match event {
        MentionEvent::Select(r) => edit(app, AgentEdit::Select(r)),
        MentionEvent::Undo => edit(app, AgentEdit::Undo),
        MentionEvent::Redo => edit(app, AgentEdit::Redo),
        MentionEvent::Loaded(request, catalog) => {
            if !matches!(current_menu(app),Some((r,Catalog::Loading)) if r==&request) {
                return Task::none();
            }
            let index = app.input_suggestions.file_search_selected_index;
            let previous = (index > 0).then(|| choices(app).into_iter().nth(index)).flatten();
            let mut stale = false;
            let authorized = match &catalog {
                Catalog::Ready(agents) => Some(agents.as_slice()),
                Catalog::Denied | Catalog::MissingProject => Some(&[][..]),
                _ => None,
            };
            if let Some(agents) = authorized {
                let runtime = app.current_session_runtime_mut();
                let mut snapshot = runtime.collaboration.snapshot();
                snapshot.mentions.retain(|m| {
                    if agents.iter().any(|a| {
                        a.unavailable_reason.is_none()
                            && a.key == m.key
                            && m.label.strip_prefix('@') == Some(a.display_name.as_str())
                    }) {
                        return true;
                    }
                    snapshot.unresolved.push(m.start..m.end);
                    stale = true;
                    false
                });
                if stale {
                    snapshot.unresolved.sort_by_key(|r| r.start);
                    if let Ok(restored) = session_ui_types::CollaborationDraft::restore(snapshot) {
                        runtime.collaboration = restored;
                        runtime.sync_collaboration();
                    }
                }
            }
            app.input_suggestions.mentions = Some((request, catalog));
            app.input_suggestions.file_search_selected_index = previous
                .and_then(|p| choices(app).iter().position(|c| *c == p))
                .unwrap_or_default();
            if stale {
                return app.show_localized_toast(
                    crate::app::state::ToastKind::Error,
                    "智能体身份已变更，请刷新列表并重新点名",
                    vec![],
                );
            }
            Task::none()
        }
        MentionEvent::Choose(request, choice) => {
            let Some((current, catalog)) = current_menu(app) else { return Task::none() };
            if *current != request || !choices(app).contains(&choice) {
                return Task::none();
            }
            if choice == Choice::Retry {
                return load(app);
            }
            let agent = match (&choice, catalog) {
                (Choice::Agent(key), Catalog::Ready(agents)) => {
                    agents.iter().find(|a| &a.key == key && a.unavailable_reason.is_none()).cloned()
                }
                _ => None,
            };
            let query = app.input_suggestions.file_search_query.clone();
            let runtime = app.current_session_runtime_mut();
            let draft = &mut runtime.collaboration;
            let Some(range) = mention_token(draft) else { return Task::none() };
            if draft.body() != runtime.input_editor.text()
                || draft.body()[range.start + 1..range.end] != query
            {
                return Task::none();
            }
            let (Some(start), Some(end)) =
                (draft.byte_to_char(range.start), draft.byte_to_char(range.end))
            else {
                return Task::none();
            };
            if draft.select_chars(start..end).is_err() {
                return Task::none();
            }
            let result = match &choice {
                Choice::Agent(_) => agent
                    .as_ref()
                    .ok_or(session_ui_types::DraftError::InvalidInput)
                    .and_then(|agent| draft.insert_agent(agent)),
                Choice::File(path) => draft.paste(&path_token(request.root.as_deref(), path)),
                Choice::Skill(_) => draft.paste(""),
                Choice::Retry => unreachable!(),
            };
            sync_content(draft, &mut runtime.input_editor);
            sync_global_input_editor_if_needed(app);
            app.input_suggestions.clear_files();
            if result.is_err() {
                return app.show_localized_toast(
                    crate::app::state::ToastKind::Error,
                    "智能体身份已变更，请刷新列表并重新点名",
                    vec![],
                );
            }
            let focus = focus_input_editor(app);
            if let Choice::Skill(id) = choice {
                return Task::batch([
                    focus,
                    super::super::session::update(
                        app,
                        message::ChatMessage::SessionSkillSelected(id),
                    ),
                ]);
            }
            focus
        }
    }
}

pub(super) fn handle_file_search_input_changed(app: &mut App, value: String) -> Task<Message> {
    if value.is_empty() {
        app.input_suggestions.clear_files();
        return focus_input_editor(app);
    }
    let effects = app.input_suggestions.change_files(value);
    apply_suggestion_effects(app, effects)
}

fn file_search_timer(delay: Duration) -> Task<Message> {
    message::after(delay, Message::Chat(message::ChatMessage::FileSearchRefreshDue))
}

pub(super) fn handle_file_search_refresh_due(app: &mut App) -> Task<Message> {
    let Some(delay) = app.input_suggestions.poll_file_search(Instant::now()) else {
        return Task::none();
    };
    if !delay.is_zero() {
        return file_search_timer(delay);
    }
    let index = app.input_suggestions.file_search_selected_index;
    let selected = choices(app).into_iter().nth(index);
    app.refresh_file_search_cache();
    if let Some(choice) = selected {
        let refreshed = choices(app);
        if let Some(position) = refreshed.iter().position(|c| *c == choice) {
            app.input_suggestions.file_search_selected_index = position;
            return scroll_file_search_to_selected(app, refreshed.len());
        }
    }
    scroll_file_search_to_top(app)
}

pub(super) fn handle_file_search_navigate_up(app: &mut App) -> Task<Message> {
    if app.input_suggestions.mentions.is_some() {
        let total = choices(app).len();
        let index = &mut app.input_suggestions.file_search_selected_index;
        *index = index.saturating_sub(1).min(total.saturating_sub(1));
        return scroll_file_search_to_selected(app, total);
    }
    if app.input_suggestions.file_search_waiting() {
        return Task::none();
    }
    let total = app.cached_file_search_entries().len();
    app.input_suggestions.navigate_file(false, total);
    scroll_file_search_to_selected(app, total)
}

pub(super) fn handle_file_search_navigate_down(app: &mut App) -> Task<Message> {
    if app.input_suggestions.mentions.is_some() {
        let total = choices(app).len();
        let index = &mut app.input_suggestions.file_search_selected_index;
        *index = index.saturating_add(1).min(total.saturating_sub(1));
        return scroll_file_search_to_selected(app, total);
    }
    if app.input_suggestions.file_search_waiting() {
        return Task::none();
    }
    let total = app.cached_file_search_entries().len();
    app.input_suggestions.navigate_file(true, total);
    scroll_file_search_to_selected(app, total)
}

pub(super) fn handle_file_search_select_current(app: &mut App) -> Task<Message> {
    if !app.input_suggestions.show_file_search && app.input_suggestions.file_search_query.is_empty()
    {
        return Task::none();
    }
    if app.input_suggestions.file_search_waiting() {
        let index = app.input_suggestions.file_search_selected_index;
        let selected = choices(app).into_iter().nth(index);
        app.refresh_file_search_cache();
        if let Some(choice) = selected {
            let Some(position) = choices(app).iter().position(|c| *c == choice) else {
                return Task::none();
            };
            app.input_suggestions.file_search_selected_index = position;
        }
    }
    if app.input_suggestions.mentions.is_some() {
        let Some((request, _)) = current_menu(app) else { return Task::none() };
        let Some(choice) =
            choices(app).into_iter().nth(app.input_suggestions.file_search_selected_index)
        else {
            return Task::none();
        };
        let event = MentionEvent::Choose(request.clone(), choice);
        return handle_mention(app, event);
    }
    if let Some(path) = app.input_suggestions.current_file() {
        return select_file_search_path(app, &path);
    }
    Task::none()
}

pub(super) fn handle_file_search_select(app: &mut App, path: String) -> Task<Message> {
    if app.input_suggestions.mentions.is_some() || !app.input_suggestions.show_file_search {
        return Task::none();
    }
    if app.input_suggestions.file_search_waiting() {
        return Task::none();
    }
    select_file_search_path(app, &path)
}

pub(super) fn handle_remove_file_reference(app: &mut App, file_path: String) -> Task<Message> {
    use desktop_editor::components::input_mention_highlighter::{file_mention, mention_ranges};
    let runtime = app.current_session_runtime_mut();
    runtime.sync_collaboration();
    let draft = &mut runtime.collaboration;
    let scan = draft.file_scan_body();
    let pattern = file_mention(&file_path);
    for range in mention_ranges(&scan).into_iter().rev() {
        if scan[range.clone()] != pattern {
            continue;
        }
        let end = range.end
            + draft.body()[range.end..]
                .chars()
                .take_while(|c| c.is_whitespace())
                .map(char::len_utf8)
                .sum::<usize>();
        if let (Some(start), Some(end)) = (draft.byte_to_char(range.start), draft.byte_to_char(end))
        {
            if draft.select_chars(start..end).is_ok() {
                let _ = draft.paste("");
            }
        }
    }
    sync_content(draft, &mut runtime.input_editor);
    sync_global_input_editor_if_needed(app);
    app.input_suggestions.file_ref_hovered_index = None;
    Task::none()
}

pub(super) fn handle_input_area_drag_drop(app: &mut App) -> Task<Message> {
    app.file_tree_interaction.input_drop_hovered = false;
    let mentions = drop_mention_paths(app);
    if !mentions.is_empty() {
        let runtime = app.current_session_runtime_mut();
        runtime.sync_collaboration();
        let paste = text_editor::Edit::Paste(std::sync::Arc::new(join_drop_mentions(&mentions)));
        let _ = AgentEdit::Action(text_editor::Action::Edit(paste))
            .apply(&mut runtime.collaboration, &mut runtime.input_editor);
        app.input_suggestions.clear_files();

        sync_global_input_editor_if_needed(app);
        clear_drag_drop_state(app);
        app.focus_area = FocusArea::None;
        return focus_input_editor(app);
    }

    app.file_tree_interaction.pending_drop_file_paths.clear();
    app.file_tree_interaction.pending_drop_file_position = None;
    Task::none()
}

fn select_file_search_path(app: &mut App, path: &str) -> Task<Message> {
    let root = app.navigation_tabs.project_path.clone();
    let mut state = std::mem::take(&mut app.input_suggestions);
    let effects = state.select_file(
        &mut app.current_session_runtime_mut().input_editor,
        root.as_deref(),
        path,
    );
    app.input_suggestions = state;
    sync_global_input_editor_if_needed(app);
    app.focus_area = FocusArea::None;
    apply_suggestion_effects(app, effects)
}

fn drop_mention_paths(app: &App) -> Vec<String> {
    let dropped_paths = collect_dropped_paths(app);
    if dropped_paths.is_empty() {
        return Vec::new();
    }

    let drop_position = if dropped_paths.len() == 1 {
        app.file_tree_interaction.dragging_file_position.or(app.file_tree_interaction.pending_drop_file_position)
    } else {
        None
    };

    format_drop_mentions(app.navigation_tabs.project_path.as_deref(), &dropped_paths, drop_position)
}

fn collect_dropped_paths(app: &App) -> Vec<DroppedPath> {
    let source_paths = if !app.file_tree_interaction.dragging_file_paths.is_empty() {
        &app.file_tree_interaction.dragging_file_paths
    } else {
        &app.file_tree_interaction.pending_drop_file_paths
    };

    source_paths
        .iter()
        .map(|path| DroppedPath { path: path.clone(), is_dir: std::path::Path::new(path).is_dir() })
        .collect()
}

fn clear_drag_drop_state(app: &mut App) {
    app.file_tree_interaction.dragging_file_paths.clear();
    app.file_tree_interaction.dragging_file_position = None;
    app.file_tree_interaction.pending_drop_file_paths.clear();
    app.file_tree_interaction.pending_drop_file_position = None;
}

fn scroll_file_search_to_top(app: &App) -> Task<Message> {
    iced::widget::operation::snap_to(
        app.file_search_scroll_id.clone(),
        iced::widget::scrollable::RelativeOffset { x: Some(0.0), y: Some(0.0) },
    )
    .map(|_: ()| Message::None)
}

fn scroll_file_search_to_selected(app: &App, total: usize) -> Task<Message> {
    if total == 0 {
        return Task::none();
    }

    let y = if total <= 1 {
        0.0
    } else {
        (app.input_suggestions.file_search_selected_index.min(total.saturating_sub(1)) as f32) / ((total - 1) as f32)
    };

    operation::snap_to(
        app.file_search_scroll_id.clone(),
        iced::widget::scrollable::RelativeOffset { x: Some(0.0), y: Some(y) },
    )
    .map(|_: ()| Message::None)
}

pub(crate) use desktop_session::message::chat::input::file_search::*;

pub(super) fn apply_suggestion_effects(
    app: &mut App,
    effects: desktop_chat_input::input_panel::suggestions::Effects,
) -> Task<Message> {
    let mut tasks = Vec::new();
    if effects.refresh_files {
        if app.input_suggestions.file_search_query.is_empty()
            || !app.input_suggestions.file_search_waiting()
        {
            app.refresh_file_search_cache();
            tasks.push(scroll_file_search_to_top(app));
        } else if let Some(delay) = app.input_suggestions.schedule_file_search(Instant::now()) {
            tasks.push(file_search_timer(delay));
        }
    }
    if effects.focus { tasks.push(focus_input_editor(app)); }
    if effects.scroll_slash_to_top { tasks.push(super::slash_palette::scroll_slash_palette_to_top(app)); }
    if effects.refresh_skills { tasks.push(Task::done(Message::Settings(crate::app::message::SettingsMessage::SkillsRefresh))); }
    Task::batch(tasks)
}
