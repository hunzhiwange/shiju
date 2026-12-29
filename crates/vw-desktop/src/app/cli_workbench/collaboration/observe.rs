use super::*;
use session_ui_types::{CollaborationDetail, CollaborationView};
use vw_api_session::{CollaborationAction as Permission, CollaborationRun};
use vw_gateway_client::GatewayClient;

#[derive(Default)]
pub(super) struct Observer {
    pub(super) page: Vec<CollaborationRun>,
    pub(super) cursor: Option<String>,
    pub(super) listing: Option<Id>,
    pub(super) selected: Option<RunRef>,
    history: CollaborationView,
    pub(super) reading: Option<Id>,
    pub(super) failed: bool,
    pub(super) stopping: bool,
    pub(super) expanded: bool,
    pub(super) child: Option<(Id, Option<String>)>,
}

// Page history must never retain a report, actions or a request body.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct RunRef {
    parent: String,
    message: String,
    request: String,
    id: String,
}

impl From<&CollaborationRun> for RunRef {
    fn from(run: &CollaborationRun) -> Self {
        Self {
            parent: run.parent_session_id.clone(),
            message: run.parent_message_id.clone(),
            request: run.request_id.clone(),
            id: run.run_id.clone(),
        }
    }
}

impl RunRef {
    fn matches(&self, run: &CollaborationRun) -> bool {
        self.parent == run.parent_session_id
            && self.message == run.parent_message_id
            && self.id == run.run_id
            && self.request == run.request_id
    }
}

// A permission change can redact details without advancing the persisted sequence.
fn reconcile(view: &mut CollaborationView, snapshot: CollaborationSnapshot) {
    if let Some(old) = view.snapshot()
        && old.run.seq == snapshot.run.seq
    {
        if old == &snapshot || old.run.status != snapshot.run.status {
            return;
        }
        *view = CollaborationView::default();
    }
    view.apply_snapshot(snapshot);
}

fn response(key: &Key, action: Action) -> Message {
    update::response(key.window, key.scope, Work::Collaboration(action))
}

impl Editor {
    pub(in crate::app::cli_workbench) fn selected_view(&self) -> Option<&CollaborationView> {
        if self.observer.selected.is_some() {
            Some(&self.observer.history)
        } else {
            self.run.as_ref().map(|r| &r.view)
        }
    }

    pub(in crate::app::cli_workbench) fn identity(&self) -> Option<RunRef> {
        self.observer
            .selected
            .clone()
            .or_else(|| Some(RunRef::from(&self.run.as_ref()?.view.snapshot()?.run)))
    }

    pub(in crate::app::cli_workbench) fn reset_selection(&mut self, selected: Option<RunRef>) {
        self.detail = None;
        self.observer.child = None;
        self.observer.selected = selected;
        self.observer.history = Default::default();
        self.observer.expanded = true;
        self.observer.failed = false;
        self.observer.reading = None;
        self.observer.stopping = false;
    }

    pub(super) fn read(
        &mut self,
        key: Key,
        client: GatewayClient,
        stop: Option<u64>,
        delay: bool,
    ) -> Task<Message> {
        let Some(run) = self.identity() else { return Task::none() };
        let ticket = Id::unique();
        self.observer.reading = Some(ticket.clone());
        self.observer.stopping = stop.is_some();
        let directory = key.directory.clone();
        Task::perform(
            async move {
                if delay {
                    tokio::time::sleep(std::time::Duration::from_secs(2)).await;
                }
                let parent = &run.parent;
                let id = &run.id;
                let directory = Some(directory.as_str());
                let result = match stop {
                    Some(seq) => client.stop_collaboration(parent, id, directory, seq).await,
                    None => client.collaboration_snapshot(parent, id, directory).await,
                };
                result.ok().filter(|s| run.matches(&s.run))
            },
            move |snapshot| response(&key, Action::Read(key.clone(), ticket.clone(), snapshot)),
        )
    }

    pub(super) fn received(&mut self, ticket: Id, snapshot: Option<CollaborationSnapshot>) {
        if self.observer.reading.as_ref() != Some(&ticket) {
            return;
        }
        self.observer.reading = None;
        self.observer.stopping = false;
        let Some(snapshot) =
            snapshot.filter(|s| self.identity().is_some_and(|r| r.matches(&s.run)))
        else {
            self.observer.failed = true;
            self.observer.page.clear();
            self.observer.cursor = None;
            self.observer.child = None;
            self.detail = None;
            return;
        };
        self.observer.failed = false;
        if let Some(Target::Details(n)) = &self.detail {
            let old = self.selected_view().and_then(|view| view.detail(&n.step, n.attempt));
            let new = snapshot
                .attempts
                .iter()
                .find(|a| a.step_id == n.step && a.attempt == n.attempt)
                .filter(|a| a.actions.contains(&Permission::OpenSession))
                .and_then(|a| a.child_session_id.as_deref())
                .map(CollaborationDetail::ChildSession);
            if old != new {
                self.observer.child = None;
            }
        }
        if let Some(run) = self.run.as_mut()
            && run.view.snapshot().is_some_and(|s| RunRef::from(&s.run).matches(&snapshot.run))
        {
            reconcile(&mut run.view, snapshot.clone());
            if run.view.terminal().is_some() {
                run.pending = false;
            }
        }
        if self.observer.selected.is_some() {
            reconcile(&mut self.observer.history, snapshot);
        }
    }

    pub(super) fn list(
        &mut self,
        key: Key,
        token: Id,
        client: GatewayClient,
        next: bool,
    ) -> Task<Message> {
        if self.observer.listing.is_some() || (next && self.observer.cursor.is_none()) {
            return Task::none();
        }
        let ticket = Id::unique();
        self.observer.listing = Some(ticket.clone());
        let cursor = if next { self.observer.cursor.clone() } else { None };
        let directory = key.directory.clone();
        Task::perform(
            async move {
                client
                    .collaboration_runs(Some(&directory), cursor.as_deref(), 10)
                    .await
                    .ok()
                    .map(|p| (p.runs, p.next_cursor))
            },
            move |page| response(&key, Action::Page(token.clone(), ticket.clone(), page)),
        )
    }

    pub(super) fn graph(
        &mut self,
        key: Key,
        client: GatewayClient,
        parent: &str,
        seq: u64,
        click: GraphAction,
    ) -> Task<Message> {
        let Some(view) = self.selected_view() else { return Task::none() };
        if self.observer.stopping
            || self.observer.failed
            || !view.snapshot().is_some_and(|s| {
                s.run.parent_session_id == parent
                    && s.run.run_id == click.run_id
                    && s.run.seq == seq
            })
        {
            return Task::none();
        }
        match &click.target {
            Target::Expand(value) => self.observer.expanded = *value,
            Target::Stop if view.actions().contains(&Permission::Stop) => {
                return self.read(key, client, Some(seq), false);
            }
            Target::Stop => {}
            target => {
                let child = match target {
                    Target::Details(n) => match view.detail(&n.step, n.attempt) {
                        Some(CollaborationDetail::ChildSession(id)) => Some(id.to_owned()),
                        Some(CollaborationDetail::Step { .. }) => None,
                        None => return Task::none(),
                    },
                    Target::Evidence(n)
                        if !view
                            .node_actions(&n.step, n.attempt)
                            .contains(&Permission::ViewEvidence) =>
                    {
                        return Task::none();
                    }
                    Target::Summary if !view.actions().contains(&Permission::ViewDetails) => {
                        return Task::none();
                    }
                    _ => None,
                };
                self.detail = (self.detail.as_ref() != Some(target)).then(|| target.clone());
                self.observer.child = None;
                if self.detail.is_some()
                    && let Some(child) = child
                {
                    let ticket = Id::unique();
                    self.observer.child = Some((ticket.clone(), None));
                    let directory = key.directory.clone();
                    return Task::perform(
                        async move {
                            let data = client
                                .session_ui_get_without_raw(&child, Some(&directory))
                                .await
                                .ok()??;
                            if data.session.id != child {
                                return None;
                            }
                            let last = data.session.messages.last().filter(|m| {
                                matches!(m.role, session_ui_types::ChatRole::Assistant)
                            })?;
                            Some(desktop_chat_view::message_view::parse::assistant_speech_text(
                                &last.content,
                            ))
                        },
                        move |report| {
                            response(&key, Action::Report(key.clone(), ticket.clone(), report))
                        },
                    );
                }
            }
        }
        Task::none()
    }

    pub(super) fn details(&self, view: &CollaborationView, ui: View) -> Option<String> {
        let value = match self.detail.as_ref()? {
            Target::Summary if view.actions().contains(&Permission::ViewDetails) => {
                view.snapshot()?.run.summary.clone()
            }
            Target::Details(n) => {
                let node = view.node(&n.step, n.attempt)?;
                match view.detail(&n.step, n.attempt)? {
                    CollaborationDetail::ChildSession(child) => {
                        let report = self
                            .observer
                            .child
                            .as_ref()
                            .and_then(|(_, r)| r.as_deref())
                            .filter(|r| !r.trim().is_empty())
                            .unwrap_or(ui.label("缺少交付证据，请查看步骤详情"));
                        format!("{child} · {}\n{report}", node.summary)
                    }
                    CollaborationDetail::Step { turn } => turn.map_or_else(
                        || node.summary.clone(),
                        |t| format!("#{t} · {}", node.summary),
                    ),
                }
            }
            Target::Evidence(n)
                if view.node_actions(&n.step, n.attempt).contains(&Permission::ViewEvidence) =>
            {
                view.node(&n.step, n.attempt)?.evidence_refs.join("\n")
            }
            _ => return None,
        };
        Some(if value.trim().is_empty() {
            ui.label("缺少交付证据，请查看步骤详情").into()
        } else {
            value
        })
    }
}
