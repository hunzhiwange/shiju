use super::{
    ActiveRunner, HOOK_CATALOG_SURFACE, HOST_MESSAGE_BUDGET, HostMessage, TryRecvError,
    V3DisplayEvent, V3GatewayApp, WORKSPACE_FILES_SURFACE, push_runner_error,
    spawn_interaction_refresh, spawn_session_bootstrap,
};

mod directory;
mod workflow;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) struct DrainOutcome {
    pub(crate) changed: bool,
    pub(crate) work_remaining: bool,
}

impl ActiveRunner {
    pub(crate) fn drain(&mut self, app: &mut V3GatewayApp) -> bool {
        self.drain_with_activity(app).work_remaining
    }

    pub(crate) fn drain_with_activity(&mut self, app: &mut V3GatewayApp) -> DrainOutcome {
        let rev_before = app.widget().transcript_revision();
        // Paste bursts and history navigation can change the query outside a key action.
        let query = app.widget().search_query();
        if self.file_search_query.as_deref() != query
            || (app.widget().needs_agent_catalog() && !self.catalog_requested)
        {
            self.start_file_search(app, query.map(str::to_owned));
        } else if !app.widget().needs_agent_catalog() {
            self.catalog_requested = false;
        }
        // Permission requests can arrive without a chat frame while the gateway waits.
        if self.collaboration_request_id().is_some()
            && !self.interaction_in_flight
            && app.state.overlays.active().is_none()
            && let Some(turn) = self.collaboration.as_mut()
            && turn.owns(app)
            && turn.started
            && turn.view.terminal().is_none()
            && std::time::Instant::now() >= turn.next_interaction_poll
        {
            turn.next_interaction_poll = std::time::Instant::now() + super::Duration::from_secs(2);
            app.request_interaction_refresh();
        }
        if app.take_interaction_refresh_requested() {
            self.request_interaction_refresh(app);
        }
        let host = self.drain_host_messages_with_activity(app);
        let stream = self.drain_active_stream_with_activity(app);
        if app.take_interaction_refresh_requested() {
            self.request_interaction_refresh(app);
        }
        DrainOutcome {
            changed: host.changed
                || stream.changed
                || app.widget().transcript_revision() != rev_before,
            work_remaining: host.work_remaining || stream.work_remaining,
        }
    }

    pub(crate) fn request_session_bootstrap(&mut self, app: &mut V3GatewayApp) {
        if self.session_bootstrap_in_flight || app.runtime().session_id().is_none() {
            return;
        }
        self.session_bootstrap_in_flight = true;
        app.widget_mut().push_history(V3DisplayEvent::System {
            text: "正在加载指定会话…".to_string(),
        });
        spawn_session_bootstrap(app.runtime().clone(), self.host_sender.clone());
    }

    pub(crate) fn request_interaction_refresh(&mut self, app: &mut V3GatewayApp) {
        if self.interaction_in_flight {
            app.request_interaction_refresh();
            return;
        }
        let Some(session_id) = app.state().session.session_id.clone() else {
            return;
        };
        self.interaction_in_flight = true;
        spawn_interaction_refresh(
            app.runtime().clone(),
            self.collaboration_request_id().map(str::to_owned),
            session_id,
            self.host_sender.clone(),
        );
    }

    fn collaboration_request_id(&self) -> Option<&str> {
        self.active_stream
            .as_ref()
            .filter(|s| s.kind == super::ActiveStreamKind::Collaboration)
            .map(|s| s.request_id.as_str())
    }

    pub(crate) fn drain_host_messages(&mut self, app: &mut V3GatewayApp) -> bool {
        self.drain_host_messages_with_activity(app).work_remaining
    }

    pub(crate) fn drain_host_messages_with_activity(
        &mut self,
        app: &mut V3GatewayApp,
    ) -> DrainOutcome {
        let mut processed = 0usize;
        for _ in 0..HOST_MESSAGE_BUDGET {
            let message = match self.host_receiver.try_recv() {
                Ok(message) => {
                    processed += 1;
                    message
                }
                Err(TryRecvError::Empty | TryRecvError::Disconnected) => {
                    return DrainOutcome { changed: processed > 0, work_remaining: false };
                }
            };
            match message {
                HostMessage::SessionTitleLoaded { directory, session_id, request_id, title } => {
                    if self.title_request_id.as_deref() == Some(request_id.as_str())
                        && app.runtime().directory() == directory
                        && app.runtime().session_id() == Some(session_id.as_str())
                        && app.state.session.title.trim().is_empty()
                    {
                        app.set_server_title(title);
                    }
                }
                HostMessage::SessionBootstrapFinished(result) => {
                    self.session_bootstrap_in_flight = false;
                    match result {
                        Ok(state) => app.commit_initial_session_state(*state),
                        Err(error) => {
                            push_runner_error(
                                app,
                                format!("failed to load session history: {error}"),
                            );
                        }
                    }
                }
                HostMessage::DirectorySwitchFinished {
                    generation,
                    source_directory,
                    recovery_draft,
                    result,
                } => {
                    self.finish_directory_switch(
                        app,
                        generation,
                        source_directory,
                        recovery_draft,
                        result,
                    );
                }
                HostMessage::EditorFinished(result) => {
                    self.editor_in_flight = false;
                    match result {
                        Ok(Some(text)) if app.widget().draft() == text => {}
                        Ok(Some(text)) => {
                            let mut message = app.widget().snapshot_message();
                            if let Some((draft, bindings)) = &mut message.editor
                                && !bindings.is_empty()
                            {
                                if draft.apply_external_edit(&text) {
                                    message.text = text;
                                    app.widget_mut().restore_message(message);
                                } else {
                                    push_runner_error(
                                        app,
                                        "Edit overlaps bound tags. Original draft kept. Edit tags in the composer.",
                                    );
                                }
                            } else {
                                app.widget_mut().replace_draft(text.as_str());
                            }
                        }
                        Ok(None) => {}
                        Err(error) => {
                            push_runner_error(app, format!("external editor failed: {error}"));
                        }
                    }
                }
                HostMessage::CollaborationStop { request_id, result } => {
                    if let Err(error) = result
                        && self.active_stream.as_ref().is_some_and(|s| s.request_id == request_id)
                        && let Some(turn) =
                            self.collaboration.as_mut().filter(|turn| turn.owns(app))
                    {
                        turn.stopping = false;
                        push_runner_error(app, format!("Collaboration stop failed: {error}"));
                    }
                }
                HostMessage::StopFinished { request_id, result } => match result {
                    Ok(true) => {}
                    Ok(false) => push_runner_error(
                        app,
                        format!("gateway did not stop active stream {request_id}"),
                    ),
                    Err(error) => push_runner_error(
                        app,
                        format!("failed to stop active stream {request_id}: {error}"),
                    ),
                },
                HostMessage::PlanRunStopFinished { request_id, task_id, result } => match result {
                    Ok(true) => {}
                    Ok(false) => push_runner_error(
                        app,
                        format!(
                            "gateway did not stop owned plan-run request {request_id} task {task_id}"
                        ),
                    ),
                    Err(error) => push_runner_error(
                        app,
                        format!(
                            "failed to stop owned plan-run request {request_id} task {task_id}: {error}"
                        ),
                    ),
                },
                HostMessage::InteractionsRefreshed { directory, collaboration_request, result } => {
                    self.interaction_in_flight = false;
                    if directory != app.runtime().directory()
                        || collaboration_request.as_deref() != self.collaboration_request_id()
                    {
                        continue;
                    }
                    match result {
                        Ok(snapshot) => app.apply_interaction_snapshot(snapshot),
                        Err(error) => app.record_interaction_error(format!(
                            "failed to refresh pending interactions: {error}"
                        )),
                    }
                }
                HostMessage::PermissionReplyFinished { request_id, result } => {
                    self.interaction_in_flight = false;
                    match result {
                        Ok(()) => app.complete_permission(request_id.as_str()),
                        Err(error) => {
                            app.record_interaction_error(format!(
                                "failed to reply to permission {request_id}: {error}"
                            ));
                            app.show_next_interaction();
                        }
                    }
                }
                HostMessage::QuestionReplyFinished { request_id, result } => {
                    self.interaction_in_flight = false;
                    match result {
                        Ok(()) => app.complete_question(request_id.as_str()),
                        Err(error) => {
                            app.record_interaction_error(format!(
                                "failed to reply to question {request_id}: {error}"
                            ));
                            app.show_next_interaction();
                        }
                    }
                }
                HostMessage::WorkflowResumeFinished { pause_request_id, result } => {
                    self.finish_workflow_resume(app, pause_request_id, result);
                }
                HostMessage::AgentCatalogFinished { generation, directory, result } => {
                    if generation != self.file_search_generation
                        || directory != app.runtime().directory()
                        || self.file_search_query.as_deref() != app.widget().search_query()
                    {
                        continue;
                    }
                    match result {
                        Ok(agents) => {
                            if let Some(query) = self.file_search_query.as_deref() {
                                app.widget_mut().set_agent_matches(query, &agents);
                            }
                            if app.widget().needs_agent_catalog()
                                && !app.widget_mut().revalidate_agents(&agents)
                            {
                                push_runner_error(
                                    app,
                                    "Selected agents are unavailable. Remove or reselect the tags.",
                                );
                            }
                        }
                        Err(_) if app.widget().needs_agent_catalog() => {
                            push_runner_error(
                                app,
                                "Agent catalog unavailable. Reselect the tags to retry.",
                            );
                        }
                        Err(_) => {}
                    }
                }
                HostMessage::FileSearchFinished { generation, query, result } => {
                    if generation != self.file_search_generation
                        || self.file_search_query.as_deref() != Some(query.as_str())
                    {
                        continue;
                    }
                    match result {
                        Ok(matches) => {
                            app.widget_mut().set_file_search_matches(query.as_str(), matches);
                        }
                        Err(error) => app.widget_mut().set_file_search_error(
                            query.as_str(),
                            format!("file search unavailable: {error}"),
                        ),
                    }
                }
                HostMessage::SessionCandidatesFinished {
                    generation,
                    directory,
                    session_id,
                    result,
                } => {
                    if self.session_picker_in_flight == Some(generation) {
                        self.session_picker_in_flight = None;
                    }
                    if generation != self.session_picker_generation
                        || directory.as_path() != app.runtime().directory()
                        || session_id.as_deref() != app.runtime().session_id()
                        || app.widget().selection_surface()
                            != Some(
                                super::sessions::session_picker_loading_surface(generation)
                                    .as_str(),
                            )
                    {
                        continue;
                    }
                    match result {
                        Ok(candidates) => {
                            let empty = candidates.is_empty();
                            app.widget_mut().show_selection_overlay(
                                super::SESSION_RESUME_SURFACE,
                                if empty {
                                    "恢复会话 · 没有可恢复的会话（Esc 关闭）"
                                } else {
                                    "恢复会话 · 输入关键词搜索"
                                },
                                super::session_resume_items(&candidates),
                            );
                        }
                        Err(error) => super::sessions::show_session_picker_retry(app, &error),
                    }
                }
                HostMessage::SessionDiffFinished { generation, session_id, result } => {
                    if generation != self.session_diff_generation
                        || session_id.as_deref() != app.runtime().session_id()
                    {
                        continue;
                    }
                    match result {
                        Ok(diff) if diff.files.is_empty() => {
                            app.widget_mut().push_history(V3DisplayEvent::System {
                                text: "当前会话没有文件变化。".to_string(),
                            });
                        }
                        Ok(diff) => {
                            app.widget_mut().push_history(V3DisplayEvent::FileDiff { diff });
                        }
                        Err(error) => {
                            push_runner_error(app, format!("failed to load session diff: {error}"));
                        }
                    }
                }
                HostMessage::DoctorFinished { generation, directory, result } => {
                    if generation != self.doctor_generation
                        || directory.as_path() != app.runtime().directory()
                    {
                        continue;
                    }
                    match result {
                        Ok(report) => {
                            app.widget_mut().push_history(V3DisplayEvent::System {
                                text: report.render_text(),
                            });
                        }
                        Err(error) => push_runner_error(
                            app,
                            format!("failed to load Gateway diagnostics: {error}"),
                        ),
                    }
                }
                HostMessage::CronDetailFinished { generation, directory, job_id, result } => {
                    if generation != self.cron_generation
                        || directory.as_path() != app.runtime().directory()
                    {
                        continue;
                    }
                    match result {
                        Ok(detail) => app
                            .widget_mut()
                            .push_history(V3DisplayEvent::System { text: detail.render_text() }),
                        Err(error) => push_runner_error(
                            app,
                            format!("failed to load Cron detail {job_id}: {error}"),
                        ),
                    }
                }
                HostMessage::TaskDetailFinished { generation, directory, task_id, result } => {
                    if generation != self.task_detail_generation
                        || directory.as_path() != app.runtime().directory()
                    {
                        continue;
                    }
                    match result {
                        Ok(detail) => app
                            .widget_mut()
                            .push_history(V3DisplayEvent::System { text: detail.render_text() }),
                        Err(error) => push_runner_error(
                            app,
                            format!("failed to load Scheduler task detail {task_id}: {error}"),
                        ),
                    }
                }
                HostMessage::WorkspaceFilesFinished {
                    generation,
                    directory,
                    requested_path,
                    result,
                } => {
                    if generation != self.workspace_files_generation
                        || directory.as_path() != app.runtime().directory()
                    {
                        continue;
                    }
                    match result {
                        Ok(listing) if listing.path() == requested_path => {
                            app.widget_mut().show_selection_overlay(
                                WORKSPACE_FILES_SURFACE,
                                format!("浏览文件：{}", listing.path()),
                                listing.into_items(),
                            );
                        }
                        Ok(_) => push_runner_error(
                            app,
                            "workspace file listing did not match the current request",
                        ),
                        Err(error) => push_runner_error(
                            app,
                            format!("failed to browse workspace files: {error}"),
                        ),
                    }
                }
                HostMessage::WorkspaceFileReadFinished {
                    generation,
                    directory,
                    requested_path,
                    result,
                } => {
                    if generation != self.workspace_files_generation
                        || directory.as_path() != app.runtime().directory()
                    {
                        continue;
                    }
                    match result {
                        Ok(text) if text.path() == requested_path => {
                            app.widget_mut()
                                .push_history(V3DisplayEvent::System { text: text.render_text() });
                        }
                        Ok(_) => push_runner_error(
                            app,
                            "workspace file response did not match the current request",
                        ),
                        Err(error) => push_runner_error(
                            app,
                            format!("failed to read workspace file: {error}"),
                        ),
                    }
                }
                HostMessage::HookCatalogFinished { generation, directory, result } => {
                    if generation != self.hooks_generation
                        || directory.as_path() != app.runtime().directory()
                    {
                        continue;
                    }
                    match result {
                        Ok(catalog) => {
                            self.hook_catalog_directory = Some(directory);
                            self.hook_catalog = Some(catalog.clone());
                            app.widget_mut().show_selection_overlay(
                                HOOK_CATALOG_SURFACE,
                                "Hook 目录",
                                catalog.into_selection_items(),
                            );
                        }
                        Err(error) => {
                            push_runner_error(app, format!("failed to load Hook catalog: {error}"));
                        }
                    }
                }
                HostMessage::HookAuditFinished { generation, directory, result } => {
                    if generation != self.hooks_generation
                        || directory.as_path() != app.runtime().directory()
                    {
                        continue;
                    }
                    match result {
                        Ok(audit) => app
                            .widget_mut()
                            .push_history(V3DisplayEvent::System { text: audit.render_text() }),
                        Err(error) => {
                            push_runner_error(app, format!("failed to load Hook audit: {error}"));
                        }
                    }
                }
                HostMessage::HookMutationFinished {
                    generation,
                    directory,
                    plugin_id,
                    hook_hash,
                    trusted,
                    result,
                } => {
                    if generation != self.hooks_generation {
                        continue;
                    }
                    let Some(active) = self.hook_mutation.take() else {
                        continue;
                    };
                    if active.plugin_id != plugin_id
                        || active.hook_hash != hook_hash
                        || active.trusted != trusted
                    {
                        push_runner_error(
                            app,
                            "Hook mutation response did not match the active request",
                        );
                        continue;
                    }
                    if directory.as_path() != app.runtime().directory() {
                        continue;
                    }
                    match result {
                        Ok(refresh) => {
                            self.hook_catalog_directory = Some(directory);
                            self.hook_catalog = Some(refresh.catalog.clone());
                            app.widget_mut().push_history(V3DisplayEvent::System {
                                text: format!(
                                    "Hook {}: {plugin_id} {hook_hash}",
                                    if trusted { "已信任" } else { "已撤销信任" }
                                ),
                            });
                            app.widget_mut().push_history(V3DisplayEvent::System {
                                text: refresh.audit.render_text(),
                            });
                            app.widget_mut().show_selection_overlay(
                                HOOK_CATALOG_SURFACE,
                                "Hook 目录",
                                refresh.catalog.into_selection_items(),
                            );
                        }
                        Err(error) => push_runner_error(
                            app,
                            format!(
                                "failed to {} Hook {plugin_id} {hook_hash}: {error}",
                                if trusted { "trust" } else { "revoke" }
                            ),
                        ),
                    }
                }
            }
        }
        DrainOutcome { changed: true, work_remaining: true }
    }
}

#[cfg(test)]
#[path = "../workflow_req_05_tests.rs"]
mod workflow_req_05_tests;
