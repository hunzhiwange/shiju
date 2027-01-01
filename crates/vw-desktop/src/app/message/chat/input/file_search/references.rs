use super::{App, MentionEvent, MentionRequest, Message, Task, message, scope};
use desktop_chat_input::input_panel::file_references::{
    FileReferenceLocation as Location, parse_file_reference,
};
use desktop_session::message::chat::input::popovers::ReferenceTarget as Target;
use std::path::Path;
use vw_api_file::file::FileNodeKind;

fn resolved(event: MentionEvent) -> Message {
    Message::Chat(Box::new(message::ChatMessage::Mention(event)))
}

fn start(location: Location) -> (usize, usize) {
    let (line, column) = match location {
        Location::Line { line } | Location::LineRange { start_line: line, .. } => (line, 1),
        Location::LineColumn { line, column }
        | Location::Range { start_line: line, start_column: column, .. } => (line, column),
    };
    (line.saturating_sub(1), column.saturating_sub(1))
}

pub(crate) fn file(app: &App, reference: String, directory: Option<&str>) -> Task<Message> {
    let request = scope(app, 0);
    let client = crate::app::gateway_client();
    let parsed = parse_file_reference(&reference);
    let path =
        Path::new(directory.unwrap_or_default()).join(parsed.path).to_string_lossy().into_owned();
    Task::perform(
        async move {
            let result = async {
                let client = client?;
                let settings = gateway_desktop_settings::GatewayDesktopSettingsClient::new(
                    client.transport().clone(),
                );
                Ok::<_, String>(match settings.desktop_external_path_kind(&path).await? {
                    FileNodeKind::Directory => Target::Directory(path),
                    FileNodeKind::File => Target::File { path, cursor: parsed.location.map(start) },
                })
            }
            .await
            .map_err(|_| "无法打开文件");
            MentionEvent::ReferenceResolved(request, result)
        },
        resolved,
    )
}

pub(super) fn skill(app: &App, id: String) -> Task<Message> {
    let request = scope(app, 0);
    let endpoint = crate::app::config::gateway_client_endpoint();
    Task::perform(
        async move {
            let detail = desktop_session::session_gateway::gateway_skill_detail_async(
                endpoint,
                request.root.as_deref(),
                &id,
            )
            .await;
            let target = detail
                .ok()
                .filter(|detail| detail.id == id && detail.installed)
                .and_then(|detail| {
                    let name = detail.document_name;
                    if !matches!(name.as_str(), "SKILL.md" | "SKILL.toml") {
                        return None;
                    }
                    match detail.source_path.filter(|path| !path.is_empty()) {
                        Some(directory) => Some(Target::File {
                            path: Path::new(&directory).join(name).to_string_lossy().into_owned(),
                            cursor: None,
                        }),
                        None => Some(Target::SkillSnapshot {
                            id,
                            name,
                            content: detail.document_content,
                        }),
                    }
                })
                .ok_or("无法打开技能编辑页面");
            MentionEvent::ReferenceResolved(request, target)
        },
        resolved,
    )
}

pub(super) fn open(
    app: &mut App,
    request: MentionRequest,
    result: Result<Target, &'static str>,
) -> Task<Message> {
    if request != scope(app, 0) {
        return Task::none();
    }
    match result {
        Ok(Target::Directory(path)) => {
            Task::done(Message::View(Box::new(message::ViewMessage::OpenGatewayDirectory(path))))
        }
        Ok(Target::File { path, cursor }) => {
            app.preview_state.pending_preview_goto =
                cursor.map(|(line, column)| (path.clone(), line, column));
            crate::app::resource_tabs::open_file(app, path, None)
        }
        Ok(Target::SkillSnapshot { id, name, content }) => message::preview::update(
            app,
            message::PreviewMessage::OpenSnapshot {
                key: format!("skill:{id}/{name}"),
                path: name.clone(),
                title: format!("{id} · {name}"),
                content,
            },
        ),
        Err(reason) => {
            app.show_localized_toast(crate::app::state::ToastKind::Error, reason, vec![])
        }
    }
}
