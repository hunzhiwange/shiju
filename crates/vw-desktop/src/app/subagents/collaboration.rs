use super::{App, Message};
use crate::app::message::chat::{self, stream::changes};
use desktop_chat_view::{
    collaboration::{Facts, Graph, GraphAction, Report, Target, plan_summary},
    message_view::{
        ParsedChatBlock, assistant_body::collaboration_row, render_cache::CollaborationKey,
    },
};
use desktop_session::{session::agent::CollaborationCard, session_gateway::changes::ChangeContext};
use iced::{
    Element, Length, Task,
    widget::{column, responsive, text},
};
use session_ui_types::{ChatRole, CollaborationDetail, CollaborationView, SessionMessageRecord};
use std::{collections::HashSet, sync::Arc};
use vw_api_session::{CollaborationAction as Action, CollaborationSnapshot as Snapshot};

pub(super) type GraphCache = std::cell::RefCell<
    std::collections::HashMap<String, (CollaborationKey, u32, std::sync::Weak<Snapshot>, Graph)>,
>;

#[derive(Clone)]
pub struct Scope {
    pub(super) context: ChangeContext,
    pub(super) generation: u64,
    pub(super) window: Option<iced::window::Id>,
}

impl Scope {
    fn current(&self, app: &App) -> bool {
        self.window == app.main_window_id
            && changes::context(app).as_ref() == Some(&self.context)
            && app
                .current_session_runtime_ref()
                .is_some_and(|r| r.collaboration_cards.generation == self.generation)
    }
}

#[derive(Clone)]
pub enum Event {
    Page(Scope, u64, Vec<(Arc<Snapshot>, bool)>),
    Click(Scope, String, GraphAction),
    Detail(Scope, String, String, u64, bool, Option<Arc<Snapshot>>),
}

fn emit(event: Event) -> Message {
    super::message(super::Event::Collaboration(event))
}

pub(crate) fn history(app: &mut App, context: ChangeContext) -> Task<Message> {
    use iced::futures::{StreamExt, stream};
    let turns: HashSet<_> = app
        .chat_view
        .chat
        .iter()
        .zip(&app.chat_view.chat_message_ids)
        .filter(|(m, _)| m.role == ChatRole::User)
        .filter_map(|(_, id)| id.clone())
        .collect();
    if turns.is_empty() {
        return Task::none();
    }
    let Ok(client) = crate::app::gateway_client() else { return Task::none() };
    let window = app.main_window_id;
    let cards = &mut app.get_session_runtime_mut(&context.session_id).collaboration_cards;
    cards.history_request = cards.history_request.wrapping_add(1);
    let request = cards.history_request;
    let scope = Scope { window, context: context.clone(), generation: cards.generation };
    // Only fetch details for turns in the loaded transcript. Publish each page independently.
    let pages = stream::unfold(
        Some((client, context, turns, None::<String>, HashSet::new())),
        |state| async move {
            let (client, ctx, mut turns, cursor, mut seen) = state?;
            let page = client
                .session_collaborations(
                    &ctx.session_id,
                    ctx.directory.as_deref(),
                    cursor.as_deref(),
                    32,
                )
                .await
                .ok()?;
            let runs: Vec<_> = page
                .runs
                .into_iter()
                .filter(|r| {
                    r.parent_session_id == ctx.session_id && turns.remove(&r.parent_message_id)
                })
                .collect();
            let snapshots = stream::iter(runs)
                .map(|run| {
                    let client = client.clone();
                    let ctx = ctx.clone();
                    async move {
                        let snap = match client
                            .collaboration_snapshot(
                                &ctx.session_id,
                                &run.run_id,
                                ctx.directory.as_deref(),
                            )
                            .await
                        {
                            Ok(snapshot) => snapshot,
                            Err(_) => {
                                return Some((Arc::new(Snapshot { run, attempts: vec![] }), false));
                            }
                        };
                        (snap.run.run_id == run.run_id
                            && snap.run.parent_message_id == run.parent_message_id
                            && snap.run.request_id == run.request_id)
                            .then(|| (Arc::new(snap), true))
                    }
                })
                .buffer_unordered(4)
                .filter_map(std::future::ready)
                .collect::<Vec<_>>()
                .await;
            let next = page
                .next_cursor
                .filter(|id| !turns.is_empty() && seen.insert(id.clone()))
                .map(|id| (client, ctx, turns, Some(id), seen));
            Some((snapshots, next))
        },
    );
    Task::run(pages, move |page| emit(Event::Page(scope.clone(), request, page)))
}

fn row(app: &App, turn: &str) -> Option<usize> {
    let lifecycle = &app.current_session_runtime_ref()?.request_lifecycle;
    let active = lifecycle
        .active_agent_request
        .as_ref()
        .and_then(|r| lifecycle.collaboration_runs.get(&r.id))
        .is_some_and(|s| s.run.parent_message_id == turn);
    collaboration_row(
        app.chat_view.chat.iter().map(|m| m.role == ChatRole::User),
        &app.chat_view.chat_message_ids,
        turn,
        active,
    )
}

fn refresh(app: &mut App, turn: &str) -> Task<Message> {
    let Some(idx) = row(app, turn) else { return Task::none() };
    if !app.chat_view.chat_auto_scroll {
        app.chat_view.chat_virtualizer.preserve_current_anchor_around();
    }
    let base = desktop_chat_view::chat_ui::cached_message_height(
        &app.chat_view.chat,
        &app.chat_view.chat_render_cache,
        idx,
    )
    .unwrap_or_else(|| {
        desktop_chat_view::message_view::text::estimate_message_height_rough(
            &app.chat_view.chat[idx].content,
        )
    });
    // Estimate off-screen rows too. The measured row replaces this after layout.
    let extra = app
        .current_session_runtime_ref()
        .and_then(|r| r.collaboration_cards.rows.get(turn))
        .map_or(0., |card| {
            if card.unavailable {
                return 26.;
            }
            let nodes = card.snapshot.attempts.len();
            let visible = if !card.expanded && nodes > 6 { 1 } else { nodes };
            64. + 78. * visible as f32 + if card.report.is_some() { 24. } else { 0. }
        });
    app.apply_stream_tail_estimated_height(idx, base + extra);
    chat::measure_visible_chat_messages_task(app)
}

pub(crate) fn stream(app: &mut App, parent: &str, snapshot: Arc<Snapshot>) -> Task<Message> {
    let cards = &mut app.get_session_runtime_mut(parent).collaboration_cards;
    if !cards.merge(parent, snapshot.clone(), false) {
        return Task::none();
    }
    let generation = cards.generation;
    let terminal = cards.rows[&snapshot.run.parent_message_id].terminal();
    let Some(context) = changes::context(app).filter(|c| c.session_id == parent) else {
        return Task::none();
    };
    let turn = snapshot.run.parent_message_id.clone();
    let refresh = refresh(app, &turn);
    let scope = Scope { window: app.main_window_id, context, generation };
    // Stream facts do not confer child navigation authority.
    if snapshot.attempts.iter().any(|a| a.child_session_id.is_some()) || terminal {
        return Task::batch([refresh, fetch(app, scope, turn, None, false)]);
    }
    refresh
}

pub(crate) fn stop_active(app: &mut App, parent: &str, turn: &str) -> Option<Task<Message>> {
    let context = changes::context(app).filter(|ctx| ctx.session_id == parent)?;
    let cards = &app.current_session_runtime_ref()?.collaboration_cards;
    let card = cards.rows.get(turn)?;
    let scope = Scope { window: app.main_window_id, context, generation: cards.generation };
    let action = GraphAction { run_id: card.snapshot.run.run_id.clone(), target: Target::Stop };
    Some(update(app, Event::Click(scope, turn.to_owned(), action)))
}

fn fetch(
    app: &mut App,
    scope: Scope,
    turn: String,
    stop: Option<u64>,
    wait: bool,
) -> Task<Message> {
    let cards = &mut app.get_session_runtime_mut(&scope.context.session_id).collaboration_cards;
    let Some(card) = cards.rows.get_mut(&turn) else { return Task::none() };
    card.reading = card.reading.wrapping_add(1);
    let ticket = card.reading;
    let run = card.snapshot.run.run_id.clone();
    let client = crate::app::gateway_client();
    Task::perform(
        async move {
            if wait {
                tokio::time::sleep(std::time::Duration::from_secs(2)).await;
            }
            let ctx = &scope.context;
            let result = match client {
                Ok(client) => match stop {
                    Some(seq) => {
                        client
                            .stop_collaboration(
                                &ctx.session_id,
                                &run,
                                ctx.directory.as_deref(),
                                seq,
                            )
                            .await
                    }
                    None => {
                        client
                            .collaboration_snapshot(&ctx.session_id, &run, ctx.directory.as_deref())
                            .await
                    }
                }
                .ok()
                .map(Arc::new),
                Err(_) => None,
            };
            Event::Detail(scope, turn, run, ticket, stop.is_some(), result)
        },
        emit,
    )
}

fn projection(card: &CollaborationCard) -> CollaborationView {
    let mut snapshot = (*card.snapshot).clone();
    if card.stopping {
        snapshot.run.actions.retain(|a| *a != Action::Stop);
    }
    let mut view = CollaborationView::default();
    view.apply_snapshot(snapshot);
    view
}

pub(crate) fn card(app: &App, idx: usize) -> Option<Element<'_, Message>> {
    let runtime = app.current_session_runtime_ref()?;
    let cards = &runtime.collaboration_cards;
    let locale = app.general_settings.desktop_locale;
    let i = desktop_i18n::I18n::new(locale);
    let turn = match app.chat_view.chat_message_ids.get(idx).and_then(Option::as_deref) {
        Some(id) => id,
        None => {
            let lifecycle = &runtime.request_lifecycle;
            let request = lifecycle.active_agent_request.as_ref()?;
            let Some(snapshot) = lifecycle.collaboration_runs.get(&request.id) else {
                // The gateway assigns the turn id on acceptance. Only the pending
                // user message of this request can show a pre-acceptance status.
                if request.collaboration.is_none()
                    || !lifecycle.is_requesting
                    || app.chat_view.chat.get(idx)?.content != request.query
                    || app.chat_view.chat.iter().rposition(|m| m.role == ChatRole::User)
                        != Some(idx)
                {
                    return None;
                }
                let status = if lifecycle.pending_collaboration_stop == Some(request.id) {
                    i.__("正在停止…")
                } else {
                    i.__("正在等待网关确认…")
                };
                return Some(text(format!("{} · {status}", i.__("协作"))).size(13).into());
            };
            let turn = &snapshot.run.parent_message_id;
            if row(app, turn) != Some(idx) {
                return None;
            }
            turn
        }
    };
    let card = cards.rows.get(turn)?;
    let scope = Scope {
        window: app.main_window_id,
        context: changes::context(app)?,
        generation: cards.generation,
    };
    let turn = turn.to_owned();
    if card.unavailable {
        return Some(text(i.__("无权查看或会话记录不存在")).size(13).into());
    }
    let key = CollaborationKey {
        run: card.snapshot.run.run_id.clone(),
        revision: card.revision,
        expanded: card.expanded,
        stopping: card.stopping,
        locale: locale as u8,
    };
    let graph: Element<'_, GraphAction> = responsive(move |size| {
        let mut cache = app.subagents.graphs.borrow_mut();
        let width = size.width.to_bits();
        if let Some((old, w, source, graph)) = cache.get(&key.run)
            && old == &key
            && *w == width
            && source.ptr_eq(&Arc::downgrade(&card.snapshot))
        {
            return graph.clone().element();
        }
        let graph = Graph::new(&projection(card), i, size.width, card.expanded, |node| Facts {
            public_report: true,
            report: node.filter(|n| n.awaiting_approval).map(|_| Report::AwaitingApproval),
            ..Default::default()
        });
        if cache.len() >= 32 {
            cache.clear();
        }
        cache.insert(
            key.run.clone(),
            (key.clone(), width, Arc::downgrade(&card.snapshot), graph.clone()),
        );
        graph.element()
    })
    .height(Length::Shrink)
    .into();
    let mut body =
        column![graph.map(move |action| emit(Event::Click(scope.clone(), turn.clone(), action)))]
            .spacing(4);
    if card.stopping {
        body = body.push(text(i.__("正在停止…")).size(13));
    }
    if let Some(report) = &card.report {
        body = body.push(text(report.as_str()).size(13));
    }
    Some(body.into())
}

pub(super) fn update(app: &mut App, event: Event) -> Task<Message> {
    match event {
        Event::Page(scope, request, page) if scope.current(app) => {
            let parent = &scope.context.session_id;
            let cards = &mut app.get_session_runtime_mut(parent).collaboration_cards;
            if cards.history_request != request {
                return Task::none();
            }
            let mut tasks = vec![];
            for (snapshot, available) in page {
                let turn = snapshot.run.parent_message_id.clone();
                if row(app, &turn).is_none() {
                    continue;
                }
                let cards = &mut app.get_session_runtime_mut(parent).collaboration_cards;
                if !available {
                    if !cards.rows.contains_key(&turn) {
                        cards.merge(parent, snapshot.clone(), true);
                    }
                    if let Some(card) = cards.rows.get_mut(&turn)
                        && card.snapshot.run.run_id == snapshot.run.run_id
                        && card.snapshot.run.seq <= snapshot.run.seq
                    {
                        card.unavailable = true;
                        card.report = None;
                        tasks.push(refresh(app, &turn));
                    }
                    continue;
                }
                if cards.merge(parent, snapshot.clone(), true) {
                    tasks.push(refresh(app, &turn));
                }
                if let Some(card) = app
                    .current_session_runtime_ref()
                    .and_then(|r| r.collaboration_cards.rows.get(&turn))
                    && !card.terminal()
                {
                    tasks.push(fetch(app, scope.clone(), turn, None, true));
                }
            }
            Task::batch(tasks)
        }
        Event::Detail(scope, turn, run, ticket, stop, result)
            if scope.current(app) && row(app, &turn).is_some() =>
        {
            let parent = &scope.context.session_id;
            let cards = &mut app.get_session_runtime_mut(parent).collaboration_cards;
            let Some(card) = cards
                .rows
                .get_mut(&turn)
                .filter(|c| c.snapshot.run.run_id == run && c.reading == ticket)
            else {
                return Task::none();
            };
            let Some(snapshot) = result.filter(|s| {
                s.run.request_id == card.snapshot.run.request_id
                    && s.run.run_id == run
                    && s.run.parent_session_id == *parent
                    && s.run.parent_message_id == turn
            }) else {
                if stop && !card.terminal() {
                    card.stopping = false;
                    return app.show_localized_toast(
                        crate::app::state::ToastKind::Warning,
                        "网关尚未确认停止，请稍后重试",
                        vec![],
                    );
                }
                if card.stopping {
                    return fetch(app, scope, turn, None, true);
                }
                return Task::none();
            };
            let changed = cards.merge(parent, snapshot, true);
            let poll = !cards.rows[&turn].terminal();
            let refresh = if changed { refresh(app, &turn) } else { Task::none() };
            if poll {
                return Task::batch([refresh, fetch(app, scope, turn, None, true)]);
            }
            refresh
        }
        Event::Click(scope, turn, action) if scope.current(app) && row(app, &turn).is_some() => {
            let i = desktop_i18n::I18n::new(app.general_settings.desktop_locale);
            let cards =
                &mut app.get_session_runtime_mut(&scope.context.session_id).collaboration_cards;
            let Some(card) = cards
                .rows
                .get_mut(&turn)
                .filter(|c| !c.unavailable && c.snapshot.run.run_id == action.run_id)
            else {
                return Task::none();
            };
            let view = projection(card);
            let report = match action.target {
                Target::Stop => {
                    let Some((_, seq)) = card.stop_target() else { return Task::none() };
                    card.stopping = true;
                    let task = fetch(app, scope, turn.clone(), Some(seq), false);
                    return Task::batch([task, refresh(app, &turn)]);
                }
                Target::Expand(expanded) => {
                    card.expanded = expanded;
                    return refresh(app, &turn);
                }
                Target::Summary if view.actions().contains(&Action::ViewDetails) => {
                    card.snapshot.run.summary.clone()
                }
                Target::Details(node) => {
                    if let Some(CollaborationDetail::ChildSession(child)) =
                        view.detail(&node.step, node.attempt)
                    {
                        return super::update(app, super::Event::Open(child.to_owned()));
                    }
                    let Some(n) = view.node(&node.step, node.attempt) else { return Task::none() };
                    if n.child_session_id.is_some() {
                        i.__("权限不足").to_owned()
                    } else {
                        plan_summary(i, n).unwrap_or_else(|| n.summary.clone())
                    }
                }
                Target::Evidence(node)
                    if view
                        .node_actions(&node.step, node.attempt)
                        .contains(&Action::ViewEvidence) =>
                {
                    view.node(&node.step, node.attempt)
                        .map(|n| n.evidence_refs.join("\n"))
                        .unwrap_or_default()
                }
                _ => return Task::none(),
            };
            let report =
                if report.is_empty() { i.__("暂无对话记录").to_owned() } else { report };
            card.report = (card.report.as_ref() != Some(&report)).then_some(report);
            refresh(app, &turn)
        }
        _ => Task::none(),
    }
}

pub(super) fn controlled(app: &App, child: &str) -> bool {
    app.subagents.selected.as_ref().is_some_and(|d| d.id == child && d.collaboration)
        || app.current_session_runtime_ref().is_some_and(|runtime| {
            runtime.collaboration_cards.rows.values().any(|card| {
                card.snapshot.attempts.iter().any(|a| a.child_session_id.as_deref() == Some(child))
            })
        })
}

pub(super) fn may_open(app: &App, child: &str) -> bool {
    app.current_session_runtime_ref().is_some_and(|runtime| {
        runtime.collaboration_cards.rows.values().any(|card| {
            !card.unavailable
                && card.snapshot.attempts.iter().any(|a| {
                    a.child_session_id.as_deref() == Some(child)
                        && a.actions.contains(&Action::OpenSession)
                })
        })
    })
}

pub(super) fn public_text(raw: &str) -> String {
    desktop_chat_view::message_view::parse::owned_blocks_from_raw(raw)
        .into_iter()
        .filter_map(
            |part| {
                if let ParsedChatBlock::Text { content } = part { Some(content) } else { None }
            },
        )
        .collect::<Vec<_>>()
        .join("\n")
}

pub(super) fn redact(records: &mut Vec<SessionMessageRecord>) {
    records.retain_mut(|r| match r.message.role {
        ChatRole::User => true,
        ChatRole::Assistant => {
            r.message.content = public_text(&r.message.content);
            r.message.think_timing.clear();
            !r.message.content.is_empty()
        }
        _ => false,
    });
}
