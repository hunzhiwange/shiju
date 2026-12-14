use desktop_workspace::workspace_state::{ChangeAction, ChangePanel};
use std::collections::HashMap;
pub use vw_api_session::{SessionChangeCounts, SessionChangeCoverage};

#[derive(Clone)]
pub enum CardAction {
    Panel { epoch: u64, action: ChangeAction },
    Toggle { context: ChangeContext, turn: String },
    Preview { context: ChangeContext, turn: String, file: String },
    Open { context: ChangeContext, turn: String, file: Option<String> },
}

impl std::fmt::Debug for CardAction {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Panel { .. } => "Panel",
            Self::Toggle { .. } => "Toggle",
            Self::Preview { .. } => "Preview",
            Self::Open { .. } => "Open",
        })
    }
}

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
    Preview(String),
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

impl ChangeReply {
    pub fn summary_turn(&self) -> Option<&str> {
        match self.0.target {
            Target::Summary => self.0.query.message_id.as_deref(),
            Target::Details(_) | Target::Preview(_) => None,
        }
    }
}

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
            Target::Details(_) | Target::Preview(_) => {
                let file_id = match &self.target {
                    Target::Preview(id) => Some(id.clone()),
                    Target::Details(id) => id.clone(),
                    Target::Summary => unreachable!(),
                };
                let query = GatewaySessionChangeDetailQuery { query: self.query.clone(), file_id };
                client.session_change_details(session, &query).await.ok().map(Payload::Details)
            }
        };
        ChangeReply(self, payload)
    }
}

#[derive(Default)]
struct View {
    expanded: bool,
    revision: Option<u64>,
    summary: Option<(u64, Load<GatewaySessionChangeSummary>)>,
    // Only retain the current selection for this scope.
    detail: Option<(u64, Option<String>, Load<GatewaySessionChangeDetails>)>,
}

#[derive(Default)]
pub struct SessionChanges {
    panel: Option<ChangePanel>,
    context: Option<ChangeContext>,
    generation: u64,
    // None is the session net change, never an alias for the latest turn.
    views: HashMap<Option<String>, View>,
    // Keep at most one hover response, independent of the panel selection.
    preview: Option<Preview>,
}

struct Preview {
    generation: u64,
    turn: String,
    file: String,
    value: Load<GatewaySessionChangeDetails>,
}

impl SessionChanges {
    pub fn panel(&self, ctx: &ChangeContext) -> Option<&ChangePanel> {
        self.panel.as_ref().filter(|_| self.context.as_ref() == Some(ctx))
    }

    pub fn panel_mut(&mut self, ctx: &ChangeContext) -> Option<&mut ChangePanel> {
        self.panel.as_mut().filter(|_| self.context.as_ref() == Some(ctx))
    }

    pub fn open_panel(&mut self, ctx: &ChangeContext, anchor: String, file: Option<String>, session: bool) {
        self.select(ctx);
        self.generation += 1;
        let mut panel = ChangePanel::new(self.generation, anchor, file);
        panel.session = session;
        self.panel = Some(panel);
    }

    pub fn close_panel(&mut self) {
        self.panel = None;
    }

    pub fn refresh_panel(&mut self, ctx: &ChangeContext) -> Option<ChangeRequest> {
        let turn = self.panel(ctx)?.turn().map(str::to_owned);
        Some(self.begin(ctx, turn.as_deref(), Target::Details(None)))
    }

    fn select(&mut self, ctx: &ChangeContext) {
        if self.context.as_ref() != Some(ctx) {
            self.views.clear();
            self.panel = None;
            self.preview = None;
            self.context = Some(ctx.clone());
        }
    }

    fn view(&self, ctx: &ChangeContext, turn: Option<&str>) -> Option<&View> {
        if self.context.as_ref() != Some(ctx) {
            return None;
        }
        self.views.get(&turn.map(str::to_owned))
    }

    pub fn expanded(&self, ctx: &ChangeContext, turn: &str) -> bool {
        self.view(ctx, Some(turn)).is_some_and(|view| view.expanded)
    }

    pub fn toggle_card(&mut self, ctx: &ChangeContext, turn: &str) {
        if self.context.as_ref() == Some(ctx)
            && let Some(view) = self.views.get_mut(&Some(turn.to_owned()))
        {
            view.expanded = !view.expanded;
        }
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
                if self.preview.as_ref().is_some_and(|p| Some(p.turn.as_str()) == turn) {
                    self.preview = None;
                }
                view.summary = Some((generation, Load::Loading));
                view.detail = None;
            }
            Target::Preview(file) => {
                self.preview = Some(Preview {
                    generation,
                    turn: turn.expect("preview always targets a turn").to_owned(),
                    file: file.clone(),
                    value: Load::Loading,
                });
            }
            Target::Details(file) => view.detail = Some((generation, file.clone(), Load::Loading)),
        }
        ChangeRequest { context: ctx.clone(), query, target, generation }
    }

    pub fn preview(
        &self,
        ctx: &ChangeContext,
        turn: &str,
        file: &str,
    ) -> Option<&Load<GatewaySessionChangeDetails>> {
        let p = self.preview.as_ref()?;
        (self.context.as_ref() == Some(ctx) && p.turn == turn && p.file == file).then_some(&p.value)
    }

    pub fn request_preview(
        &mut self,
        ctx: &ChangeContext,
        turn: &str,
        file: &str,
    ) -> Option<ChangeRequest> {
        let Load::Ready(summary) = self.summary(ctx, Some(turn))? else { return None };
        if file.trim().is_empty()
            || !summary.files.iter().any(|f| f.file_id == file && f.detail_available)
            || matches!(self.preview(ctx, turn, file), Some(Load::Loading | Load::Ready(_)))
        {
            return None;
        }
        Some(self.begin(ctx, Some(turn), Target::Preview(file.to_owned())))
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
            Target::Preview(file) => {
                let Some(p) = &mut self.preview else { return false };
                if p.generation != request.generation || !matches!(p.value, Load::Loading) {
                    return false;
                }
                p.value = match payload {
                    Some(Payload::Details(d))
                        if d.scope == scope && valid(&d.session_id, d.revision)
                            && d.files.len() == 1 && d.files[0].file.file_id == file
                            // A later turn can advance the shared session revision.
                            // Accept only the exact file metadata on this historical card.
                            && matches!(&view.summary, Some((_, Load::Ready(s)))
                                if s.files.contains(&d.files[0].file)) =>
                    {
                        Load::Ready(d)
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
                            // Full details also carry the complete summary. A newer shared
                            // revision must not make the historical card disappear.
                            view.summary = if file.is_none() {
                                Some((request.generation, Load::Ready(GatewaySessionChangeSummary {
                                    session_id: d.session_id.clone(),
                                    scope: d.scope.clone(),
                                    revision: d.revision,
                                    coverage: d.coverage,
                                    files: d.files.iter().map(|item| item.file.clone()).collect(),
                                })))
                            } else {
                                None
                            };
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
