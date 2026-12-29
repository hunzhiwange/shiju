use super::*;
use iced::futures::SinkExt;
use session_ui_types::{CollaborationUpdate, CollaborationView};
use vw_api_session::{CollaborationMode, CollaborationSnapshot};
use vw_api_types::cli_workbench::{
    CliWorkbenchDraft, CliWorkbenchMessageState, CliWorkbenchProcessState, SendCliWorkbenchMessage,
};
use vw_gateway_client::{GatewayChatStreamRequest, GatewayClient, GatewayStreamResume};

pub(in crate::app::cli_workbench) struct Run {
    pub(in crate::app::cli_workbench) request: String,
    pub(in crate::app::cli_workbench) body: GatewayChatStreamRequest,
    pub(in crate::app::cli_workbench) ticket: Id,
    pub(in crate::app::cli_workbench) pending: bool,
    pub(in crate::app::cli_workbench) view: CollaborationView,
}

impl Editor {
    pub(super) fn new_request(&self) -> Option<GatewayChatStreamRequest> {
        let catalog = self.catalog.as_ref()?.as_ref().ok()?;
        let mode = if self.draft.mentions().is_empty() {
            CollaborationMode::Plan
        } else {
            CollaborationMode::Direct
        };
        if self.error
            || !catalog.modes.contains(&mode)
            || !catalog.agents.iter().any(|a| disabled(catalog, a).is_none())
            || self.draft.mentions().iter().any(|m| {
                !catalog.agents.iter().any(|a| a.key == m.key && disabled(catalog, a).is_none())
            })
        {
            return None;
        }
        let intent = self.draft.intent(mode, &catalog.agents).ok()?;
        let mut end = 0;
        let mut has_text = false;
        for mention in self.draft.mentions() {
            has_text |= !intent.body[end..mention.start].trim().is_empty();
            end = mention.end;
        }
        if !has_text && intent.body[end..].trim().is_empty() {
            return None;
        }
        // Never attach the ACP reply session. The gateway binds the independent
        // parent to this request id, including retries before first acceptance.
        let mut body = GatewayChatStreamRequest {
            agent: Some("main".into()),
            messages: vec![serde_json::json!({"role":"user","content":intent.body})],
            ..Default::default()
        };
        body.set_collaboration(&intent).ok()?;
        // An interrupted request keeps its original retry path. Only a distinct
        // edited draft may start another request before a terminal result.
        if self
            .run
            .as_ref()
            .is_some_and(|run| run.pending || (run.view.terminal().is_none() && run.body == body))
        {
            return None;
        }
        Some(body)
    }

    pub(super) fn start(&mut self, key: Key, client: GatewayClient, retry: bool) -> Task<Message> {
        if retry {
            let Some(run) = self.run.as_mut() else { return Task::none() };
            if run.pending || run.view.terminal().is_some() {
                return Task::none();
            }
            run.ticket = Id::unique();
            run.pending = true;
            if let Some(snapshot) = run.view.snapshot() {
                let parent = snapshot.run.parent_session_id.clone();
                let id = snapshot.run.run_id.clone();
                let ticket = run.ticket.clone();
                let directory = key.directory.clone();
                return Task::perform(
                    async move {
                        client.collaboration_snapshot(&parent, &id, Some(&directory)).await.ok()
                    },
                    move |snapshot| {
                        update::response(
                            key.window,
                            key.scope,
                            Work::Collaboration(Action::Progress(
                                key.clone(),
                                ticket.clone(),
                                snapshot,
                                true,
                            )),
                        )
                    },
                );
            }
        } else {
            let Some(body) = self.new_request() else { return Task::none() };
            let Ok(request) = ordered_id::ascending(ordered_id::Prefix::Message, None) else {
                self.error = true;
                return Task::none();
            };
            self.reset_selection(None);
            self.run = Some(Run {
                request,
                body,
                ticket: Id::unique(),
                pending: true,
                view: CollaborationView::default(),
            });
        }
        let run = self.run.as_ref().unwrap();
        let ticket = run.ticket.clone();
        let body = run.body.clone();
        let resume = GatewayStreamResume { request_id: run.request.clone(), last_event_id: None };
        let mut view = run.view.clone();
        let source = key.clone();
        Task::run(
            iced::stream::channel(64, async move |mut out| {
                if authorize(&client, &source, None).await.is_some() {
                    let directory = Some(source.directory.as_str());
                    let mut identity = view
                        .snapshot()
                        .map(|s| (s.run.parent_session_id.clone(), s.run.run_id.clone()));
                    let _ = GatewayClient::stream_chat_resumable(
                        client.endpoint(),
                        directory,
                        &body,
                        &resume,
                        |frame| {
                            let delta =
                                match vw_gateway_client::decode_collaboration_event(&frame.event) {
                                    Ok(Some(delta)) => delta,
                                    Ok(None) => return true,
                                    Err(_) => return false,
                                };
                            let pair =
                                (delta.run.parent_session_id.clone(), delta.run.run_id.clone());
                            if delta.run.request_id != resume.request_id
                                || identity.as_ref().is_some_and(|id| id != &pair)
                            {
                                return false;
                            }
                            identity = Some(pair);
                            match view.apply_delta(delta) {
                                CollaborationUpdate::Applied => {
                                    out.try_send((view.snapshot().cloned(), false)).is_ok()
                                }
                                CollaborationUpdate::RequestSnapshot => false,
                                _ => true,
                            }
                        },
                    )
                    .await;
                    if view.terminal().is_none()
                        && let Some((parent, run)) = identity
                        && let Ok(snapshot) =
                            client.collaboration_snapshot(&parent, &run, directory).await
                        && snapshot.run.request_id == resume.request_id
                        && snapshot.run.parent_session_id == parent
                        && snapshot.run.run_id == run
                    {
                        view.apply_snapshot(snapshot);
                    }
                }
                let _ = out.send((view.snapshot().cloned(), true)).await;
            }),
            move |(snapshot, done)| {
                update::response(
                    key.window,
                    key.scope,
                    Work::Collaboration(Action::Progress(
                        key.clone(),
                        ticket.clone(),
                        snapshot,
                        done,
                    )),
                )
            },
        )
    }

    pub(super) fn progress(
        &mut self,
        ticket: Id,
        snapshot: Option<CollaborationSnapshot>,
        done: bool,
    ) {
        let Some(run) = self.run.as_mut().filter(|r| r.ticket == ticket) else { return };
        if let Some(snapshot) = snapshot {
            if snapshot.run.request_id != run.request {
                return;
            }
            run.view.apply_snapshot(snapshot);
        }
        if done || run.view.terminal().is_some() {
            run.pending = false;
        }
    }
}

// A directory from a tab or chat is only a lookup hint. Recheck membership
// with the base gateway client, including the bound session when present.
pub(super) async fn authorize(
    client: &GatewayClient,
    key: &Key,
    draft: Option<&CliWorkbenchTarget>,
) -> Option<String> {
    if client.cli_workbench_registered_project(&key.directory).await.ok()?? != key.project {
        return None;
    }
    if let Source::Chat(Some(session)) = &key.source {
        let data =
            client.session_ui_get_without_raw(session, Some(&key.directory)).await.ok()??;
        if data.session.id != *session || draft.is_some() {
            return None;
        }
        // Only the same visible prose used by the chat reader, never raw blocks.
        return Some(
            data.session
                .messages
                .last()
                .filter(|m| matches!(m.role, session_ui_types::ChatRole::Assistant))
                .map(|m| desktop_chat_view::message_view::parse::assistant_speech_text(&m.content))
                .unwrap_or_default(),
        );
    }
    let Source::Gateway(Some(session)) = &key.source else {
        return draft.is_none().then(String::new);
    };
    let sessions = client.cli_workbench_list(&key.project).await.ok()?;
    sessions
        .iter()
        .any(|s| {
            s.id == *session
                && s.directory == key.directory
                && s.project_id == key.project
                && draft.is_none_or(|target| {
                    s.target == *target
                        && matches!(
                            target,
                            CliWorkbenchTarget::NativeCli { .. }
                                | CliWorkbenchTarget::ManagedCodex { .. }
                        )
                        && s.state == CliWorkbenchProcessState::Running
                        && s.capabilities.available
                        && s.capabilities.terminal
                        && s.capabilities.delivery == CliWorkbenchDeliveryCapability::Draft
                })
        })
        .then(String::new)
}

pub(in crate::app::cli_workbench) struct Preview {
    pub(super) dialog: Id,
    pub(in crate::app::cli_workbench) id: Id,
    pub(super) target: CliWorkbenchTarget,
    pub(super) text: String,
    pub(in crate::app::cli_workbench) request: String,
    pub(in crate::app::cli_workbench) pending: bool,
    pub(super) failed: bool,
}

impl Preview {
    pub(super) fn send(&mut self, key: Key, client: GatewayClient) -> Task<Message> {
        let Source::Gateway(Some(session)) = key.source.clone() else { return Task::none() };
        if self.pending {
            return Task::none();
        }
        self.pending = true;
        self.failed = false;
        let target = self.target.clone();
        let payload =
            SendCliWorkbenchMessage { request_id: self.request.clone(), text: self.text.clone() };
        let ticket = self.id.clone();
        let source = key.clone();
        Task::perform(
            async move {
                authorize(&client, &source, Some(&target)).await?;
                let result =
                    client.cli_workbench_send(&source.project, &session, &payload).await.ok()?;
                if !result.manual_submission
                    || result.state != CliWorkbenchMessageState::PendingSubmission
                    || result.id.request_id != payload.request_id
                    || result.id.target_session_id != session
                {
                    return None;
                }
                Some(CliWorkbenchDraft { id: result.id, text: payload.text })
            },
            move |draft| {
                update::response(
                    key.window,
                    key.scope,
                    Work::Collaboration(Action::Created(key.clone(), ticket.clone(), draft)),
                )
            },
        )
    }
}
