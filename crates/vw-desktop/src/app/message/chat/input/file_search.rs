mod references;
pub(crate) use references::file as open_reference;

#[cfg(not(target_arch = "wasm32"))]
mod picker;
#[cfg(not(target_arch = "wasm32"))]
pub(in crate::app::message::chat) mod workbench;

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

pub(super) fn composer_directory(app: &App) -> Option<&str> {
    app.current_session_runtime_ref()
        .and_then(|r| r.draft.as_ref())
        .filter(|d| Some(&d.project_path) == app.navigation_tabs.project_path.as_ref())
        .map(|d| d.directory.as_str())
        .filter(|d| !d.is_empty())
        .or_else(|| app.chat_file_directory())
}

pub(crate) fn scope(app: &App, sequence: u64) -> MentionRequest {
    let root = app.navigation_tabs.project_path.clone();
    let directory = composer_directory(app).unwrap_or_default().to_owned();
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

pub(super) fn next_request(app: &App) -> MentionRequest {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    scope(app, NEXT.fetch_add(1, Ordering::Relaxed))
}

fn visible_in_picker(agent: &vw_api_session::CollaborationAgent) -> bool {
    matches!(agent.runtime.as_str(), "native" | "acp")
        && agent.unavailable_reason != Some(vw_api_session::CollaborationError::InsufficientCapability)
}

pub(crate) fn retain_picker_agents(agents: &mut Vec<vw_api_session::CollaborationAgent>) {
    agents.retain(visible_in_picker);
    agents.sort_by_key(|a| a.unavailable_reason.is_some());
}

pub(super) fn load_catalog(request: &MentionRequest) -> Task<Catalog> {
    if request.directory.is_empty() {
        return Task::done(Catalog::MissingProject);
    }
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
        std::convert::identity,
    )
}

fn load(app: &mut App) -> Task<Message> {
    let request = next_request(app);
    app.input_suggestions.workbench = None;
    app.input_suggestions.mention_picker = None;
    if request.directory.is_empty() {
        app.input_suggestions.mentions = Some((request, Catalog::MissingProject));
        return Task::none();
    }
    app.input_suggestions.mentions = Some((request.clone(), Catalog::Loading));
    #[cfg(not(target_arch = "wasm32"))]
    let standalone = picker::load(request.clone());
    let agents = load_catalog(&request).map(move |result| {
        Message::Chat(Box::new(message::ChatMessage::Mention(MentionEvent::Loaded(request.clone(), result))))
    });
    #[cfg(not(target_arch = "wasm32"))]
    let agents = Task::batch([agents, standalone]);
    agents
}

pub(crate) fn agent_icon(app: &App, key: &str) -> Icon {
    use desktop_ui_controls::agent_icons::{find, native_default};
    if let Some(entry) = app.agents_settings.entries.iter().find(|entry| entry.key == key) {
        if let Some(icon) = entry.icon.as_deref().and_then(find) {
            return icon;
        }
        if let config_agent_profile::AgentRuntime::Acp { backend } = &entry.runtime {
            return app
                .acp_settings
                .icons
                .get(backend)
                .and_then(|id| find(id))
                .unwrap_or(Icon::HddNetwork);
        }
    }
    native_default(key)
}

pub(crate) fn rows(app: &App, catalog: &Catalog) -> Vec<MenuRow> {
    let i18n = crate::app::i18n::I18n::new(app.general_settings.desktop_locale);
    let heading = |label: &'static str| MenuRow {
        icon: None,
        label: i18n.__(label).to_owned(),
        detail: None,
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
            let visible = agents.iter().filter(|agent| visible_in_picker(agent));
            for agent in visible.filter(|a| {
                // A workbench profile exposes all of its supported modes in one row.
                #[cfg(not(target_arch = "wasm32"))]
                if a.runtime == "acp" && picker::has_profile(app, &a.key) {
                    return false;
                }
                matches(&a.key, &a.display_name)
                    || matches(&a.runtime, a.effective_model.as_deref().unwrap_or_default())
            }) {
                let detail = match agent.unavailable_reason {
                    Some(reason) => {
                        let code = serde_json::to_value(reason).unwrap_or_default();
                        error(code.as_str().unwrap_or_default())
                    }
                    None => agent.effective_model.clone().unwrap_or_else(|| i18n.__("继承").into()),
                };
                rows.push(MenuRow {
                    icon: Some(agent_icon(app, &agent.key)),
                    label: format!("@{} · {}", agent.display_name, agent.key),
                    detail: Some(detail),
                    choice: agent
                        .unavailable_reason
                        .is_none()
                        .then(|| Choice::Agent(agent.key.clone())),
                });
            }
        }
        Catalog::Loading => {}
        Catalog::Denied => rows.push(heading("无权委派此智能体，请选择有权限的智能体")),
        Catalog::MissingProject => rows.push(heading("请先选择协作项目")),
        Catalog::Failed => {
            rows.push(heading("加载失败"));
            rows.push(MenuRow {
                icon: Some(Icon::ArrowRepeat),
                label: i18n.__("重试").to_owned(),
                detail: None,
                choice: Some(Choice::Retry),
            });
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    picker::append_rows(app, &mut rows, &query, i18n);
    if rows.len() == 1 {
        if query.is_empty() && matches!(catalog, Catalog::Ready(_)) {
            rows.push(heading("没有可用的协作智能体，请检查项目的委派设置"));
        } else {
            rows.clear();
        }
    }
    // Settings can explain why a built-in is missing, but only the project
    // catalog can grant a selectable role.
    if let Catalog::Ready(agents) = catalog {
        let mut disabled = app
            .agents_settings
            .entries
            .iter()
            .filter(|entry| {
                !entry.enabled
                    && entry.builtin
                    && entry.allow_as_subagent
                    && matches!(entry.runtime, config_agent_profile::AgentRuntime::Native)
                    && matches(&entry.key, &entry.label)
                    && !agents.iter().any(|agent| agent.key == entry.key)
            })
            .peekable();
        if disabled.peek().is_some() {
            rows.push(heading("已停用"));
            rows.extend(disabled.map(|entry| MenuRow {
                icon: Some(agent_icon(app, &entry.key)),
                label: format!("@{} · {}", entry.label, entry.key),
                detail: None,
                choice: None,
            }));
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
            detail: None,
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
            detail: None,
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
    apply_edit(app, event, None)
}

pub(super) fn paste_clipboard(app: &mut App, content: String) -> Task<Message> {
    let (plain, context) = super::clipboard::parse_context(app, content);
    let paste = text_editor::Edit::Paste(std::sync::Arc::new(plain));
    apply_edit(app, AgentEdit::Action(text_editor::Action::Edit(paste)), Some(context))
}

fn apply_edit(
    app: &mut App,
    mut event: AgentEdit,
    paste: Option<super::clipboard::PastedContext>,
) -> Task<Message> {
    use text_editor::{Action, Edit};
    app.input_suggestions.mention_picker = None;
    app.focus_area = FocusArea::None;
    close_input_context_menu(app);
    let edited = matches!(
        event,
        AgentEdit::Action(text_editor::Action::Edit(_))
            | AgentEdit::InlineCursor { delete: true, .. }
            | AgentEdit::Undo
            | AgentEdit::Redo
    );
    // Landing on the edge of a completed reference (including after removing
    // its trailing space) must not turn it back into a search query.
    let update_query = app.input_suggestions.show_file_search
        || matches!(
            event,
            AgentEdit::Action(text_editor::Action::Edit(
                text_editor::Edit::Insert(_) | text_editor::Edit::Paste(_)
            ))
        );
    let runtime = app.current_session_runtime_mut();
    runtime.sync_collaboration();
    let selector = &mut runtime.tool_selector;
    let replacing = matches!(event, AgentEdit::Action(Action::Edit(_)));
    let remove = if replacing { selector.selected_tags().to_vec() } else { Vec::new() };
    if !remove.is_empty()
        && runtime.input_editor.cursor().selection.is_none()
        && matches!(event, AgentEdit::Action(Action::Edit(Edit::Backspace | Edit::Delete)))
    {
        // Zero-width tag selection must not eat a neighbouring character.
        event = AgentEdit::Action(Action::Edit(Edit::Paste(Default::default())));
    }
    match &event {
        AgentEdit::InlineCursor { next, selected, .. } => {
            selector.set_context_after_cursor(next.clone());
            selector.select_tags(selected.clone());
        }
        AgentEdit::Action(Action::SelectAll) => {
            selector.set_context_after_cursor(None);
            selector.select_tags(
                selector.context_entries().iter().map(|(key, _)| key.clone()).collect(),
            );
        }
        AgentEdit::Action(Action::Scroll { .. }) => {}
        _ => selector.select_tags(Vec::new()),
    }
    let draft = &mut runtime.collaboration;
    let result = event.apply(draft, &mut runtime.input_editor);
    if result.is_ok() {
        for item in remove {
            selector.remove_manual_context_item(item);
        }
        if let Some(context) = paste.as_ref() {
            let caret = desktop_session::session::agent::cursor_byte(
                draft.body(),
                runtime.input_editor.cursor().position,
            );
            context.restore(selector, draft.body(), caret);
        }
    }
    let query = (update_query && paste.is_none())
        .then(|| query_at_cursor(draft))
        .flatten()
        .map(|(range, caret)| draft.body()[range.start + 1..caret].to_owned());
    let slash = super::slash_palette::slash_token(draft)
        .map(|r| draft.body()[r.start + 1..r.end].to_owned());
    sync_global_input_editor_if_needed(app);
    if result.is_err() {
        app.input_suggestions.clear_files();
        return app.show_localized_toast(
            crate::app::state::ToastKind::Error,
            "智能体身份已变更，请刷新列表并重新点名",
            vec![],
        );
    }
    if !edited
        && !app.input_suggestions.show_file_search
        && !app.input_suggestions.show_slash_palette
        && query.is_none()
    {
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

fn query_at_cursor(
    draft: &session_ui_types::CollaborationDraft,
) -> Option<(std::ops::Range<usize>, usize)> {
    let range = mention_token(draft)?;
    let caret = draft.char_to_byte(draft.selection_chars().start)?;
    Some((range, caret))
}

fn choices(app: &App) -> Vec<Choice> {
    if app.input_suggestions.mention_picker.is_some() {
        return Vec::new();
    }
    current_menu(app)
        .map(|(_, catalog)| rows(app, catalog).into_iter().filter_map(|r| r.choice).collect())
        .unwrap_or_default()
}

fn refresh_choices(
    app: &mut App,
    update: impl FnOnce(&mut desktop_chat_input::input_panel::suggestions::State),
) {
    let index = app.input_suggestions.file_search_selected_index;
    let previous = (index > 0).then(|| choices(app).into_iter().nth(index)).flatten();
    update(&mut app.input_suggestions);
    app.input_suggestions.file_search_selected_index =
        previous.and_then(|p| choices(app).iter().position(|c| *c == p)).unwrap_or_default();
}

pub(super) fn handle_mention(app: &mut App, event: MentionEvent) -> Task<Message> {
    match event {
        MentionEvent::OpenFile(path) => open_reference(app, path, composer_directory(app)),
        MentionEvent::OpenSkill(id) => references::skill(app, id),
        MentionEvent::ReferenceResolved(request, result) => references::open(app, request, result),
        MentionEvent::Select(r) => edit(app, AgentEdit::Select(r)),
        MentionEvent::InlineCursor { cursor, delete, next, selected } => {
            edit(app, AgentEdit::InlineCursor { cursor, delete, next, selected })
        }
        MentionEvent::Undo => edit(app, AgentEdit::Undo),
        MentionEvent::Redo => edit(app, AgentEdit::Redo),
        #[cfg(not(target_arch = "wasm32"))]
        MentionEvent::WorkbenchLoaded(request, result) => {
            if !matches!(current_menu(app), Some((r, _)) if r == &request)
                || app.input_suggestions.workbench.is_some()
            {
                return Task::none();
            }
            refresh_choices(app, |state| {
                state.workbench = Some(result.map(picker::group_profiles));
            });
            Task::none()
        }
        #[cfg(not(target_arch = "wasm32"))]
        MentionEvent::Model(request, generation, action) => {
            picker::update(app, request, generation, action)
        }
        MentionEvent::Loaded(request, mut catalog) => {
            if !matches!(current_menu(app),Some((r,Catalog::Loading)) if r==&request) {
                return Task::none();
            }
            if let Catalog::Ready(agents) = &mut catalog {
                retain_picker_agents(agents);
            }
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
                    if snapshot.workbench.contains_key(&m.start) {
                        return true;
                    }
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
            refresh_choices(app, |state| state.mentions = Some((request, catalog)));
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
            let selected = match (choice, catalog) {
                (Choice::Retry, _) => return load(app),
                #[cfg(not(target_arch = "wasm32"))]
                (Choice::Workbench(index), _) => {
                    return picker::choose_group(app, &request, index);
                }
                (Choice::Agent(key), Catalog::Ready(agents)) => {
                    let Some(agent) =
                        agents.iter().find(|a| a.key == key && a.unavailable_reason.is_none())
                    else {
                        return Task::none();
                    };
                    #[cfg(not(target_arch = "wasm32"))]
                    {
                        use desktop_session::message::chat::input::popovers::MentionTarget;
                        let target = MentionTarget::Project(agent.clone());
                        return picker::choose(app, vec![target]);
                    }
                    #[cfg(target_arch = "wasm32")]
                    Insertion::Agent(agent.clone())
                }
                (Choice::File(path), _) => {
                    Insertion::File(path_token(request.root.as_deref(), &path))
                }
                (Choice::Skill(id), _) => Insertion::Skill(id),
                _ => return Task::none(),
            };
            insert(app, selected)
        }
    }
}

enum Insertion {
    Agent(vw_api_session::CollaborationAgent),
    #[cfg(not(target_arch = "wasm32"))]
    Workbench(desktop_session::message::chat::input::popovers::WorkbenchCandidate),
    File(String),
    Skill(String),
}

fn insert(app: &mut App, selected: Insertion) -> Task<Message> {
    let query = app.input_suggestions.file_search_query.clone();
    let runtime = app.current_session_runtime_mut();
    let draft = &mut runtime.collaboration;
    let Some((mut range, caret)) = query_at_cursor(draft) else { return Task::none() };
    if draft.body() != runtime.input_editor.text() || draft.body()[range.start + 1..caret] != query
    {
        return Task::none();
    }
    // Only file completion replaces the remainder of a path. Other
    // choices preserve the sentence following the caret.
    if !matches!(selected, Insertion::File(_)) {
        range.end = caret;
    }
    let (Some(start), Some(end)) = (draft.byte_to_char(range.start), draft.byte_to_char(range.end))
    else {
        return Task::none();
    };
    if draft.select_chars(start..end).is_err() {
        return Task::none();
    }
    let result = match &selected {
        Insertion::Agent(agent) => draft.insert_agent(agent),
        #[cfg(not(target_arch = "wasm32"))]
        Insertion::Workbench(agent) => {
            draft.insert_workbench(&agent.key, &agent.label, agent.target.clone())
        }
        Insertion::File(token) => draft.paste(token),
        Insertion::Skill(_) => draft.paste(""),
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
    if let Insertion::Skill(id) = selected {
        return Task::batch([
            focus,
            super::super::session::update(app, message::ChatMessage::SessionSkillSelected(id)),
        ]);
    }
    focus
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
    message::after(delay, Message::Chat(Box::new(message::ChatMessage::FileSearchRefreshDue)))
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
    if effects.refresh_skills { tasks.push(Task::done(Message::Settings(Box::new(crate::app::message::SettingsMessage::SkillsRefresh)))); }
    Task::batch(tasks)
}
