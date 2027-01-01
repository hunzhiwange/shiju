use std::time::Duration;

use desktop_chat_view::panel;
use desktop_i18n::I18n;
use desktop_session::message::chat::input::tool_detail::{ToolDetail, tool_detail_from_raw};
use desktop_ui_controls::system_settings_common::{
    rounded_action_btn_style, settings_close_button, settings_muted_text_style,
    settings_panel_style,
};
use gateway_session::GatewaySessionClient;
use iced::widget::{Column, Id, button, column, container, row, text, text::Wrapping};
use iced::{Alignment, Element, Length, Task, window};
use session_ui_types::{ChatMessage, ChatRole, SessionMessageRecord};
use vw_api_session::session::{GatewaySessionMessagePage, GatewaySessionMessagePageQuery};
use vw_api_types::cli_workbench::{CliWorkbenchProcessState as Process, CliWorkbenchTarget};
use web_time::Instant;

use crate::app::components::chat_panel::tools::{is_mcp_tool_raw, workflow_node_detail_body};
use crate::app::subagents::history::{self, Interaction, ReadingPane, Transcript};

use super::{App, Message, SessionKey, Tab, Workbench, update, view::View};

pub(super) struct State {
    scroll: Id,
    tool_scroll: Id,
    interaction: Interaction,
    follow_latest: bool,
    viewport_height: f32,
    detail: Option<ToolDetail>,
    records: Vec<SessionMessageRecord>,
    projected_tail: Vec<SessionMessageRecord>,
    tail_live: bool,
    transcript: Transcript,
    older: Option<String>,
    pending: bool,
    initial_load_finished: bool,
    next_refresh: Option<Instant>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            scroll: Id::unique(),
            tool_scroll: Id::unique(),
            interaction: Interaction::default(),
            follow_latest: true,
            viewport_height: 0.0,
            detail: None,
            records: Vec::new(),
            projected_tail: Vec::new(),
            tail_live: false,
            transcript: Transcript::default(),
            older: None,
            pending: false,
            initial_load_finished: false,
            next_refresh: None,
        }
    }
}

#[derive(Clone)]
pub(crate) enum Action {
    Transcript(history::Action, config_ui::DesktopLocale),
    LoadOlder,
    Loaded(Id, bool, Option<GatewaySessionMessagePage<SessionMessageRecord>>),
    CloseTool,
}

pub(super) fn refresh_visible(
    state: &mut Workbench,
    id: window::Id,
    groups: &[u64],
) -> Task<Message> {
    let Some(client) = update::client(state) else { return Task::none() };
    let Some(project_id) = state.selected.clone() else { return Task::none() };
    let Some(project) = state.projects.get_mut(&project_id) else { return Task::none() };
    let generation = state.scope_generation;
    let client = GatewaySessionClient::new(client.transport().clone());
    let now = Instant::now();
    let mut tasks = Vec::new();
    for (view_id, _, _) in project.visible_tabs(groups) {
        let Some((session_id, tab)) =
            project.tabs.iter_mut().find(|(_, tab)| tab.view_id == view_id)
        else {
            continue;
        };
        if !matches!(tab.session.target, CliWorkbenchTarget::Acp { .. }) {
            continue;
        }
        tasks.push(project_transcript(tab, false));
        let history = &mut tab.conversation;
        if project.disconnected
            || history.pending
            || history.next_refresh.is_some_and(|next| now < next)
        {
            continue;
        }
        let interval = if tab.session.state == Process::Running { 3 } else { 9 };
        history.next_refresh = Some(now + Duration::from_secs(interval));
        let key = SessionKey { project: project_id.clone(), session: session_id.clone() };
        tasks.push(request(client.clone(), id, generation, tab, key, None));
    }
    Task::batch(tasks)
}

fn request(
    client: GatewaySessionClient,
    id: window::Id,
    generation: u64,
    tab: &mut Tab,
    key: SessionKey,
    cursor: Option<String>,
) -> Task<Message> {
    let older = cursor.is_some();
    let query = GatewaySessionMessagePageQuery {
        directory: Some(tab.session.directory.clone()),
        cursor,
        ..Default::default()
    };
    tab.conversation.pending = true;
    let scroll = tab.conversation.scroll.clone();
    Task::perform(
        async move {
            let page = client.session_message_page(&key.session, &query).await.ok();
            (key, page)
        },
        move |(key, page)| {
            update::response(
                id,
                generation,
                update::Action::Conversation(key, Action::Loaded(scroll.clone(), older, page)),
            )
        },
    )
}

pub(super) fn sync(state: &mut Workbench, key: &SessionKey) -> Task<Message> {
    let Some(tab) = state.tab_mut(key) else { return Task::none() };
    if !matches!(tab.session.target, CliWorkbenchTarget::Acp { .. }) {
        return Task::none();
    }
    if tab
        .turns
        .last()
        .and_then(|turn| turn.snapshot.as_ref())
        .is_some_and(|snapshot| snapshot.is_settled())
    {
        tab.conversation.next_refresh = None;
    }
    project_transcript(tab, false)
}

pub(super) fn handle_action(
    state: &mut Workbench,
    id: window::Id,
    key: &SessionKey,
    action: Action,
    changed: &mut bool,
) -> Task<Message> {
    if matches!(action, Action::LoadOlder) {
        let Some(client) = update::client(state) else { return Task::none() };
        let generation = state.scope_generation;
        let Some(tab) = state.tab_mut(key).filter(|tab| !tab.conversation.pending) else {
            return Task::none();
        };
        let Some(cursor) = tab.conversation.older.clone() else { return Task::none() };
        return request(
            GatewaySessionClient::new(client.transport().clone()),
            id,
            generation,
            tab,
            key.clone(),
            Some(cursor),
        );
    }
    let Some(tab) = state.tab_mut(key) else { return Task::none() };
    let history = &mut tab.conversation;
    match action {
        Action::Loaded(scroll, older, page) => {
            if history.scroll != scroll {
                return Task::none();
            }
            *changed |= older || (!history.initial_load_finished && history.transcript.is_empty());
            history.initial_load_finished = true;
            history.pending = false;
            let Some(mut page) = page else { return Task::none() };
            page.items.sort_by_key(|row| row.seq_no);
            page.items.dedup_by_key(|row| row.seq_no);
            if older {
                history.older = page.next_cursor;
                let first = history.records.first().map(|record| record.seq_no);
                page.items.retain(|row| first.is_none_or(|seq| row.seq_no < seq));
                if page.items.is_empty() {
                    return Task::none();
                }
                page.items.append(&mut history.records);
                history.records = page.items;
                history.follow_latest = false;
                let scroll = history.scroll.clone();
                return project_transcript(tab, true).chain(iced::widget::operation::snap_to(
                    scroll,
                    iced::widget::scrollable::RelativeOffset::START,
                ));
            }
            let keep = page
                .items
                .first()
                .and_then(|first| {
                    let last = history.records.last()?;
                    (first.seq_no <= last.seq_no)
                        .then(|| history.records.partition_point(|old| old.seq_no < first.seq_no))
                })
                .unwrap_or(0);
            if keep == 0 {
                *changed |= history.older != page.next_cursor;
                history.older = page.next_cursor;
            }
            if history.records[keep..] == page.items {
                return Task::none();
            }
            *changed = true;
            history.records.truncate(keep);
            history.records.extend(page.items);
            return project_transcript(tab, true);
        }
        Action::LoadOlder => {}
        Action::CloseTool => {
            history.detail = None;
        }
        Action::Transcript(history::Action::Scrolled(at_end, height), _) => {
            history.follow_latest = at_end;
            history.viewport_height = height;
        }
        Action::Transcript(history::Action::JumpToBottom, _) => {
            history.follow_latest = true;
            return history.snap();
        }
        Action::Transcript(action, locale) => {
            if let Some(raw) = action.tool_detail_raw() {
                history.detail = tool_detail_from_raw(
                    I18n::new(locale),
                    raw,
                    is_mcp_tool_raw(raw),
                    workflow_node_detail_body,
                );
            } else {
                return history::apply_interaction(
                    &mut history.interaction,
                    &key.session,
                    Some(&history.transcript),
                    action,
                );
            }
        }
    }
    Task::none()
}

impl State {
    pub(super) fn has_messages(&self) -> bool {
        !self.transcript.is_empty()
    }

    pub(super) fn model(&self) -> Option<&str> {
        self.transcript.model()
    }

    fn snap(&self) -> Task<Message> {
        if !self.follow_latest {
            return Task::none();
        }
        iced::widget::operation::snap_to(
            self.scroll.clone(),
            iced::widget::scrollable::RelativeOffset::END,
        )
    }
}

fn project_transcript(tab: &mut Tab, records_changed: bool) -> Task<Message> {
    let mut tail = Vec::new();
    let mut live = false;
    let history = &mut tab.conversation;
    let persisted = tab.turns.iter().rposition(|turn| {
        let Some(id) =
            turn.snapshot.as_ref().and_then(|snapshot| snapshot.assistant_message_id.as_ref())
        else {
            return false;
        };
        history.records.iter().any(|record| record.message_id.as_ref() == Some(id))
    });
    let next_seq = history.records.last().map_or(0, |record| record.seq_no + 1);
    for turn in &tab.turns[persisted.map_or(0, |index| index + 1)..] {
        let mut append = |role, content| {
            tail.push(SessionMessageRecord {
                seq_no: next_seq + tail.len() as u64,
                message_id: Some(format!("{}-{role:?}", turn.request)),
                message: ChatMessage {
                    role,
                    content,
                    model: None,
                    think_timing: Vec::new(),
                    processing_timing: None,
                },
            })
        };
        if let Some(prompt) = &turn.prompt {
            append(ChatRole::User, prompt.clone());
        }
        let output = turn
            .snapshot
            .as_ref()
            .map_or("", |snapshot| snapshot.transcript.as_deref().unwrap_or(&snapshot.output));
        live = turn.error.is_none()
            && turn.snapshot.as_ref().map_or(turn.recover, |snapshot| !snapshot.is_settled());
        if !output.is_empty() || live {
            append(ChatRole::Assistant, output.to_owned());
        }
    }
    if !records_changed && history.projected_tail == tail && history.tail_live == live {
        return Task::none();
    }
    let mut transcript =
        Transcript::from_records(history.records.iter().chain(&tail).cloned().collect());
    if live {
        transcript.follow_live_tail();
    }
    history.interaction.refresh_selection(Some(&history.transcript), &transcript);
    history.projected_tail = tail;
    history.tail_live = live;
    history.transcript = transcript;
    history.snap()
}

pub(super) fn view<'a>(
    app: &'a App,
    ui: View,
    key: &SessionKey,
    tab: &'a Tab,
    mut notices: Column<'a, Message>,
) -> Element<'a, Message> {
    let history = &tab.conversation;
    let locale = app.general_settings.desktop_locale;
    let i18n = I18n::new(locale);
    let content = if history.transcript.is_empty() {
        let label = if history.pending && !history.initial_load_finished {
            "正在加载历史…"
        } else {
            "暂无对话记录"
        };
        container(text(ui.label(label)).size(13).style(settings_muted_text_style))
            .center(Length::Fill)
            .into()
    } else {
        let key = key.clone();
        history::reading_pane(
            app,
            &history.transcript,
            i18n,
            ReadingPane {
                session: &tab.session.id,
                interaction: &history.interaction,
                scroll: history.scroll.clone(),
                follow_latest: history.follow_latest,
                viewport_height: history.viewport_height,
            },
            move |action| {
                ui.msg(update::Action::Conversation(
                    key.clone(),
                    Action::Transcript(action, locale),
                ))
            },
        )
    };
    if history.older.is_some() {
        let more = button(text(ui.label("加载更多")).size(12))
            .style(rounded_action_btn_style)
            .padding([4, 10])
            .on_press_maybe(
                (!history.pending)
                    .then(|| ui.msg(update::Action::Conversation(key.clone(), Action::LoadOlder))),
            );
        notices = notices.push(container(more).center_x(Length::Fill));
    }
    notices = notices.push(content);
    if let Some(detail) = &history.detail {
        let mut body = column![].spacing(10);
        if let Some(command) = detail.command.as_deref() {
            body = body.push(text(command).size(13).wrapping(Wrapping::Glyph));
        }
        body = body.push(text(&detail.content).size(13).wrapping(Wrapping::Glyph));
        let close = ui.msg(update::Action::Conversation(key.clone(), Action::CloseTool));
        notices = notices.push(panel::conversation_reading_column(
            container(
                column![
                    row![
                        text(&detail.title).size(14).width(Length::Fill),
                        settings_close_button(close)
                    ]
                    .align_y(Alignment::Center),
                    panel::conversation_scrollable(body, history.tool_scroll.clone())
                        .height(Length::Fill),
                ]
                .spacing(8),
            )
            .height(Length::Fixed(170.0))
            .padding(12)
            .style(settings_panel_style),
            panel::CONVERSATION_GUTTER,
        ));
    }
    if let Some(turn) = tab.turns.last() {
        let error = turn.error.or_else(|| turn.snapshot.as_ref()?.error.map(update::error_label));
        let detail =
            error.or_else(|| turn.snapshot.as_ref()?.output_truncated.then_some("输出已截断"));
        if let Some(label) = detail {
            notices = notices.push(panel::conversation_reading_column(
                text(ui.label(label)).size(12).style(settings_muted_text_style),
                panel::CONVERSATION_GUTTER,
            ));
        }
    }
    notices.width(Length::Fill).height(Length::Fill).into()
}
