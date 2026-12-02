use crate::app::{App, Message};
use desktop_task_board::detail::Operation;
use desktop_task_board::detail::issue_links::Event;
use iced::Task;
use vw_api_agent_scheduler::{
    AgentSchedulerTaskDetailChange as Change, AgentSchedulerTaskIssueLink as IssueLink,
};

pub(super) fn update(app: &mut App, event: Event, editable: bool) -> Task<Message> {
    let state = &mut app.task_board.detail;
    if let Event::OpenWeb(url) = &event {
        return if state.data.as_ref().is_some_and(|detail| {
            detail
                .collaboration
                .issue_links
                .iter()
                .any(|link| matches!(link, IssueLink::Web { url: existing, .. } if existing == url))
        }) {
            open_web(app, url)
        } else {
            Task::none()
        };
    }
    if state.write_pending() {
        return Task::none();
    }
    if matches!(event, Event::Close) {
        state.issue_link_draft = None;
        return Task::none();
    }
    let Some(detail) = state.data.as_ref().filter(|_| editable) else {
        return Task::none();
    };
    match event {
        Event::Open => state.issue_link_draft = Some(Default::default()),
        Event::Remove(link) if detail.collaboration.issue_links.contains(&link) => {
            return super::request(
                app,
                Operation::RemoveIssueLink,
                Some(Change::RemoveIssueLink { link }),
            );
        }
        event => {
            let Some(draft) = state.issue_link_draft.as_mut() else {
                return Task::none();
            };
            match event {
                Event::Switch(kind) => draft.kind = kind,
                Event::Search(value) => {
                    draft.search = value;
                    draft.task_id = None;
                }
                Event::Pick(task_id) => draft.task_id = Some(task_id),
                Event::Url(value) => draft.url = value,
                Event::Title(value) => draft.title = value,
                Event::Note(action) => draft.note.perform(action),
                Event::Add => {
                    if let Some(link) = draft.link() {
                        return super::request(
                            app,
                            Operation::AddIssueLink,
                            Some(Change::AddIssueLink { link }),
                        );
                    }
                }
                _ => {}
            }
        }
    }
    Task::none()
}

fn open_web(app: &mut App, url: &str) -> Task<Message> {
    use crate::app::state::ToastKind;

    let Some(url) = super::attachment_link(url) else {
        return app.show_localized_toast(
            ToastKind::Error,
            "无法打开网页：仅允许有效的 HTTP 或 HTTPS 地址",
            vec![],
        );
    };
    #[cfg(not(target_arch = "wasm32"))]
    {
        use crate::app::message::ViewMessage;
        Task::done(Message::View(ViewMessage::OpenUrlExternal(url)))
    }
    #[cfg(target_arch = "wasm32")]
    {
        if desktop_account::browser::open_external(&url) {
            Task::none()
        } else {
            app.show_localized_toast(ToastKind::Error, "无法打开链接", vec![])
        }
    }
}
