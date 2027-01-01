use super::ChatMessage;
use crate::app::{
    App, Message,
    message::{ViewMessage, project::file_tree},
    state::ToastKind,
};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use desktop_chat_tools::card_input::FileMenuRequest;
use desktop_session::message::chat::input::{
    context_menus::{FileMenu, FileMenuAction as Action, FileMenuResult as Outcome},
    file_search::join_drop_mentions,
};
use iced::Task;
use std::path::Path;
use vw_api_file::file::{FileExportFormat as Format, FileExportRequest};

pub(crate) fn open(app: &mut App, request: FileMenuRequest) -> Task<Message> {
    app.git.git_diff_file_menu = None;
    app.git.git_repository.file_menu = None;
    app.git.git_diff_context_menu = None;
    let directory = app.chat_file_directory().unwrap_or_default().to_owned();
    app.session_state.chat_context_menu.open_file(directory, request);
    Task::none()
}

// Only use lexical paths here. The gateway owns the filesystem and checks workspace membership.
fn file_paths(directory: &str, path: &str) -> (String, String) {
    let root = Path::new(directory);
    let absolute = root.join(path);
    let relative = absolute.strip_prefix(root).unwrap_or(&absolute);
    let mention = relative.to_string_lossy().replace(std::path::MAIN_SEPARATOR, "/");
    (absolute.to_string_lossy().into_owned(), mention)
}

pub(super) fn apply(app: &mut App, action: Action) -> Task<Message> {
    let menu = &mut app.session_state.chat_context_menu;
    let Some(file) = menu.file.take() else { return Task::none() };
    menu.close();
    execute(app, file, action, crate::app::gateway_client())
}

pub(crate) fn execute(
    app: &mut App,
    mut file: FileMenu,
    action: Action,
    client: Result<vw_gateway_client::GatewayClient, String>,
) -> Task<Message> {
    let (absolute, reference) = file_paths(&file.directory, &file.path);
    match action {
        Action::Preview => {
            return Task::done(Message::Preview(Box::new(crate::app::message::PreviewMessage::Open(
                absolute,
            ))));
        }
        Action::OpenEditor => {
            if file.directory.is_empty() && !Path::new(&absolute).is_absolute() {
                return app.show_localized_toast(
                    ToastKind::Error,
                    "无法确定本地路径的绝对位置",
                    vec![],
                );
            }
            let root = (!file.directory.is_empty()).then_some(file.directory);
            return crate::app::message::preview::tab::open_standalone(
                app, absolute, None, None, root,
            );
        }
        Action::AddToChat => {
            let mention = join_drop_mentions(&[reference]);
            return file_tree::append_file_references(app, mention);
        }
        Action::CopyPath => return iced::clipboard::write(absolute),
        _ => {}
    }
    if file.directory.is_empty() {
        return app.show_localized_toast(ToastKind::Error, "无法确定本地路径的绝对位置", vec![]);
    }
    file.path = absolute;
    let generation = app.session_state.gateway_user_generation;
    Task::perform(
        async move {
            let result = match client {
                Ok(client) => run(&client, file, action).await.unwrap_or_else(Outcome::Failed),
                Err(_) => Outcome::Failed("无法连接网关"),
            };
            ChatMessage::FileMenuFinished(generation, result)
        },
        |msg| Message::Chat(Box::new(msg)),
    )
}

async fn run(
    client: &vw_gateway_client::GatewayClient,
    file: FileMenu,
    action: Action,
) -> Result<Outcome, &'static str> {
    let format = match action {
        Action::CopyContents => Format::Text,
        Action::SaveAs => Format::Base64,
        Action::GitHub => Format::GitHubUrl,
        Action::Open(_) | Action::Reveal => Format::AbsolutePath,
        Action::Preview | Action::OpenEditor | Action::AddToChat | Action::CopyPath => {
            unreachable!()
        }
    };
    let context = desktop_workspace::project_message::gateway::resolve_gateway_file_context(
        client,
        client.endpoint().tenant_scope(),
        &file.directory,
    )
    .await
    .map_err(|_| "无法定位工作区文件")?;
    let value = gateway_files::GatewayFilesClient::new(client.transport().clone())
        .file_export(&FileExportRequest {
            project_id: context.project_id,
            worktree_id: context.worktree_id,
            path: file.path.clone(),
            format,
            github_commit: file.github_commit,
        })
        .await
        .map_err(|_| match action {
            Action::GitHub => "当前提交中没有可打开的 GitHub 文件",
            Action::CopyContents => "无法复制文件，请确认文件存在且为 32 MiB 以内的文本",
            Action::SaveAs => "无法另存文件，请确认文件存在且不超过 32 MiB",
            _ => "无法打开文件",
        })?;
    match action {
        Action::CopyContents => Ok(Outcome::Text(value)),
        Action::GitHub => Ok(Outcome::GitHub(value)),
        Action::SaveAs => {
            let bytes = STANDARD.decode(value).map_err(|_| "文件内容暂不可用")?;
            save(&file.path, &bytes).await
        }
        Action::Open(target) => {
            gateway_desktop_settings::GatewayDesktopSettingsClient::new(client.transport().clone())
                .desktop_external_app_open(&value, target)
                .await
                .map_err(|_| "无法打开文件")?;
            Ok(Outcome::Done)
        }
        Action::Reveal => {
            gateway_desktop_settings::GatewayDesktopSettingsClient::new(client.transport().clone())
                .desktop_external_path_reveal(&urlencoding::encode(&value))
                .await
                .map_err(|_| "无法在文件夹中显示文件")?;
            Ok(Outcome::Done)
        }
        Action::Preview | Action::OpenEditor | Action::AddToChat | Action::CopyPath => {
            unreachable!()
        }
    }
}

async fn save(path: &str, bytes: &[u8]) -> Result<Outcome, &'static str> {
    let name = Path::new(path).file_name().and_then(|s| s.to_str()).ok_or("无法打开文件")?;
    let Some(destination) = rfd::AsyncFileDialog::new().set_file_name(name).save_file().await
    else {
        return Ok(Outcome::Done);
    };
    destination.write(bytes).await.map_err(|_| "保存失败")?;
    Ok(Outcome::Saved)
}

pub(crate) fn save_snapshot(app: &App, path: String, content: String) -> Task<Message> {
    let generation = app.session_state.gateway_user_generation;
    Task::perform(
        async move { save(&path, content.as_bytes()).await.unwrap_or_else(Outcome::Failed) },
        move |result| Message::Chat(Box::new(ChatMessage::FileMenuFinished(generation, result))),
    )
}

pub(super) fn finish(app: &mut App, generation: u64, result: Outcome) -> Task<Message> {
    if generation != app.session_state.gateway_user_generation {
        return Task::none();
    }
    match result {
        Outcome::Text(text) => iced::clipboard::write(text),
        Outcome::GitHub(url) if url.starts_with("https://github.com/") => {
            Task::done(Message::View(Box::new(ViewMessage::OpenUrlExternal(url))))
        }
        Outcome::GitHub(_) => app.show_localized_toast(ToastKind::Error, "无法打开文件", vec![]),
        Outcome::Saved => app.show_localized_toast(ToastKind::Success, "文件已保存", vec![]),
        Outcome::Failed(reason) => app.show_localized_toast(ToastKind::Error, reason, vec![]),
        Outcome::Done => Task::none(),
    }
}

#[cfg(test)]
#[path = "file_menu_tests.rs"]
mod tests;
