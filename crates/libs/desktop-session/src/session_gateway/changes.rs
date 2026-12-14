use std::collections::HashMap;
use vw_api_session::{
    GatewaySessionChangeDetailQuery, GatewaySessionChangeDetails, GatewaySessionChangeSummary,
    GatewaySessionDiffQuery, SessionChangeUpdated,
};
use vw_gateway_client::GatewayClient;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChangeContext {
    pub session_id: String,
    pub directory: Option<String>,
    pub user_generation: u64,
    pub open_generation: u64,
}

pub enum Load<T> {
    Loading,
    Ready(T),
    Failed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Target {
    Summary,
    Details(Option<String>),
}

#[derive(Clone, Debug)]
pub struct ChangeRequest {
    context: ChangeContext,
    query: GatewaySessionDiffQuery,
    target: Target,
    generation: u64,
}

#[derive(Clone)]
enum Payload {
    Summary(GatewaySessionChangeSummary),
    Details(GatewaySessionChangeDetails),
}

#[derive(Clone)]
pub struct ChangeReply(ChangeRequest, Option<Payload>);

// Chat messages are debug-logged. Keep file paths, patches and errors out of logs.
impl std::fmt::Debug for ChangeReply {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ChangeReply").field("generation", &self.0.generation).finish()
    }
}

impl ChangeRequest {
    pub fn failed(self) -> ChangeReply {
        ChangeReply(self, None)
    }

    pub async fn fetch(self, client: &GatewayClient) -> ChangeReply {
        let session = &self.context.session_id;
        let payload = match &self.target {
            Target::Summary => {
                client.session_change_summary(session, &self.query).await.ok().map(Payload::Summary)
            }
            Target::Details(file_id) => {
                let query = GatewaySessionChangeDetailQuery {
                    query: self.query.clone(),
                    file_id: file_id.clone(),
                };
                client.session_change_details(session, &query).await.ok().map(Payload::Details)
            }
        };
        ChangeReply(self, payload)
    }
}

#[derive(Default)]
struct View {
    revision: Option<u64>,
    summary: Option<(u64, Load<GatewaySessionChangeSummary>)>,
    // Only retain the current selection for this scope.
    detail: Option<(u64, Option<String>, Load<GatewaySessionChangeDetails>)>,
}

#[derive(Default)]
pub struct SessionChanges {
    context: Option<ChangeContext>,
    generation: u64,
    // None is the session net change, never an alias for the latest turn.
    views: HashMap<Option<String>, View>,
}

impl SessionChanges {
    fn select(&mut self, ctx: &ChangeContext) {
        if self.context.as_ref() != Some(ctx) {
            self.views.clear();
            self.context = Some(ctx.clone());
        }
    }

    fn view(&self, ctx: &ChangeContext, turn: Option<&str>) -> Option<&View> {
        if self.context.as_ref() != Some(ctx) {
            return None;
        }
        self.views.get(&turn.map(str::to_owned))
    }

    pub fn summary(
        &self,
        ctx: &ChangeContext,
        turn: Option<&str>,
    ) -> Option<&Load<GatewaySessionChangeSummary>> {
        Some(&self.view(ctx, turn)?.summary.as_ref()?.1)
    }

    pub fn detail(
        &self,
        ctx: &ChangeContext,
        turn: Option<&str>,
        file: Option<&str>,
    ) -> Option<&Load<GatewaySessionChangeDetails>> {
        let (_, selected, value) = self.view(ctx, turn)?.detail.as_ref()?;
        (selected.as_deref() == file).then_some(value)
    }

    fn begin(&mut self, ctx: &ChangeContext, turn: Option<&str>, target: Target) -> ChangeRequest {
        self.select(ctx);
        self.generation += 1;
        let generation = self.generation;
        let query = GatewaySessionDiffQuery {
            directory: ctx.directory.clone(),
            message_id: turn.map(str::to_owned),
        };
        let view = self.views.entry(query.message_id.clone()).or_default();
        match &target {
            Target::Summary => {
                view.summary = Some((generation, Load::Loading));
                view.detail = None;
            }
            Target::Details(file) => view.detail = Some((generation, file.clone(), Load::Loading)),
        }
        ChangeRequest { context: ctx.clone(), query, target, generation }
    }

    pub fn request_summary(
        &mut self,
        ctx: &ChangeContext,
        turn: Option<&str>,
    ) -> Option<ChangeRequest> {
        if turn.is_some_and(|id| id.trim().is_empty()) {
            return None;
        }
        Some(self.begin(ctx, turn, Target::Summary))
    }

    pub fn details(
        &mut self,
        ctx: &ChangeContext,
        turn: Option<&str>,
        file: Option<&str>,
    ) -> Option<ChangeRequest> {
        if turn.is_some_and(|id| id.trim().is_empty())
            || file.is_some_and(|id| id.trim().is_empty())
            || matches!(self.detail(ctx, turn, file), Some(Load::Loading | Load::Ready(_)))
        {
            return None;
        }
        Some(self.begin(ctx, turn, Target::Details(file.map(str::to_owned))))
    }

    pub fn history<'a>(
        &mut self,
        ctx: &ChangeContext,
        turns: impl IntoIterator<Item = &'a str>,
        reconnect: bool,
    ) -> Vec<ChangeRequest> {
        self.select(ctx);
        let mut requests = Vec::new();
        if reconnect {
            for turn in self.views.keys().cloned().collect::<Vec<_>>() {
                requests.extend(self.request_summary(ctx, turn.as_deref()));
            }
        }
        for id in turns {
            if self.summary(ctx, Some(id)).is_none() {
                requests.extend(self.request_summary(ctx, Some(id)));
            }
        }
        requests
    }

    pub fn updated(
        &mut self,
        ctx: &ChangeContext,
        event: &SessionChangeUpdated,
    ) -> Vec<ChangeRequest> {
        if event.session_id != ctx.session_id || event.message_id.trim().is_empty() {
            return Vec::new();
        }
        self.select(ctx);
        let mut requests = Vec::new();
        for turn in [Some(event.message_id.clone()), None] {
            if turn.is_none() && !self.views.contains_key(&turn) {
                continue;
            }
            let view = self.views.entry(turn.clone()).or_default();
            if view.revision.is_some_and(|r| {
                r > event.revision || (r == event.revision && view.summary.is_some())
            }) {
                continue;
            }
            view.revision = Some(event.revision);
            requests.extend(self.request_summary(ctx, turn.as_deref()));
        }
        requests
    }

    pub fn apply(
        &mut self,
        ctx: &ChangeContext,
        ChangeReply(request, payload): ChangeReply,
    ) -> bool {
        if &request.context != ctx || self.context.as_ref() != Some(ctx) {
            return false;
        }
        let Some(view) = self.views.get_mut(&request.query.message_id) else {
            return false;
        };
        let scope = request.query.scope();
        let minimum = view.revision;
        let valid = |session: &str, revision: u64| {
            session == ctx.session_id && minimum.is_none_or(|min| revision >= min)
        };
        match request.target {
            Target::Summary => {
                let Some((generation, value)) = &mut view.summary else {
                    return false;
                };
                if *generation != request.generation || !matches!(value, Load::Loading) {
                    return false;
                }
                *value = match payload {
                    Some(Payload::Summary(s))
                        if s.scope == scope && valid(&s.session_id, s.revision) =>
                    {
                        view.revision = Some(s.revision);
                        if s.files.is_empty()
                            || matches!(&view.detail, Some((_, _, Load::Ready(d))) if d.revision != s.revision)
                        {
                            view.detail = None;
                        }
                        Load::Ready(s)
                    }
                    _ => Load::Failed,
                };
            }
            Target::Details(file) => {
                let Some((generation, selected, value)) = &mut view.detail else {
                    return false;
                };
                if *generation != request.generation
                    || *selected != file
                    || !matches!(value, Load::Loading)
                {
                    return false;
                }
                *value = match payload {
                    Some(Payload::Details(d))
                        if d.scope == scope
                            && valid(&d.session_id, d.revision)
                            && file.as_ref().is_none_or(|id| {
                                d.files.len() <= 1 && d.files.iter().all(|f| &f.file.file_id == id)
                            }) =>
                    {
                        if matches!(&view.summary, Some((_, Load::Ready(s))) if s.revision != d.revision)
                        {
                            view.summary = None;
                        }
                        view.revision = Some(d.revision);
                        Load::Ready(d)
                    }
                    _ => Load::Failed,
                };
            }
        }
        true
    }
}
