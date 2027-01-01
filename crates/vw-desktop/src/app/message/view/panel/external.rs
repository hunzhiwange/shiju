use super::ViewMessage;
use crate::app::message::PreviewMessage;
use crate::app::{App, Message, state::ExternalOpenApp};
use iced::Task;
use vw_api_file::file::FileNodeKind;

pub fn update(app: &mut App, message: ViewMessage) -> Task<Message> {
    match message {
        ViewMessage::OpenChatPath(path) => Task::perform(
            async move {
                let result = match crate::app::gateway_client() {
                    Ok(client) => {
                        gateway_desktop_settings::GatewayDesktopSettingsClient::new(
                            client.transport().clone(),
                        )
                        .desktop_external_path_kind(&path)
                        .await
                    }
                    Err(error) => Err(error),
                };
                ViewMessage::ChatPathKindResolved { path, result }
            },
            |msg| Message::View(Box::new(msg)),
        ),
        ViewMessage::ChatPathKindResolved { path, result } => match result {
            Ok(FileNodeKind::File) => Task::done(Message::Preview(Box::new(PreviewMessage::Open(path)))),
            Ok(FileNodeKind::Directory) => {
                #[cfg(target_arch = "wasm32")]
                {
                    Task::done(Message::View(Box::new(ViewMessage::OpenPathInFinder(
                        urlencoding::encode(&path).into_owned(),
                    ))))
                }
                #[cfg(not(target_arch = "wasm32"))]
                match reqwest::Url::from_file_path(&path) {
                    Ok(url) => Task::done(Message::View(Box::new(ViewMessage::OpenPathInFinder(url.into())))),
                    Err(()) => app.show_localized_toast(
                        crate::app::state::ToastKind::Error,
                        "无法确定本地路径的绝对位置",
                        vec![],
                    ),
                }
            }
            Err(error) => app.show_localized_toast(
                crate::app::state::ToastKind::Error,
                "无法打开路径 %s：%s",
                vec![path.into(), error.into()],
            ),
        },
        ViewMessage::OpenGatewayDirectory(path) => {
            let endpoint = crate::app::config::gateway_client_endpoint();
            Task::perform(
                async move {
                    let result = desktop_config::config_file_manager::open_gateway_directory(
                        &endpoint, &path,
                    )
                    .await;
                    ViewMessage::PathRevealFinished { path, result }
                },
                |msg| Message::View(Box::new(msg)),
            )
        }
        ViewMessage::OpenPathInFinder(path) => Task::perform(
            async move {
                let result = match crate::app::gateway_client() {
                    Ok(client) => {
                        crate::app::config::reveal_gateway_path(client.endpoint(), &path).await
                    }
                    Err(error) => Err(error),
                };
                ViewMessage::PathRevealFinished { path, result }
            },
            |msg| Message::View(Box::new(msg)),
        ),
        ViewMessage::PathRevealFinished { path, result } => match result {
            Ok(()) => Task::none(),
            Err(error) => app.show_localized_toast(
                crate::app::state::ToastKind::Error,
                "无法在文件管理器中显示 %s：%s",
                vec![path.into(), error.into()],
            ),
        },
        ViewMessage::OpenProjectInExternalPreferred => {
            let Some(desktop_navigation::panel::external::OpenProject { path, target }) = app
                .external_navigation
                .preferred(&mut app.navigation_panels, app.navigation_tabs.project_path.as_deref())
            else {
                return Task::none();
            };
            Task::perform(
                async move {
                    let result = open_project_external(&path, target).await;
                    ViewMessage::PathRevealFinished { path, result }
                },
                |msg| Message::View(Box::new(msg)),
            )
        }
        ViewMessage::OpenProjectInExternalWith(target) => {
            let open = app.external_navigation.select(
                &mut app.navigation_panels,
                app.navigation_tabs.project_path.as_deref(),
                target,
            );
            let save = app.save_desktop_preference("open_external_app", target.as_str().into());
            let Some(desktop_navigation::panel::external::OpenProject { path, target }) = open
            else {
                return save;
            };
            let open = Task::perform(
                async move {
                    let result = open_project_external(&path, target).await;
                    ViewMessage::PathRevealFinished { path, result }
                },
                |msg| Message::View(Box::new(msg)),
            );
            Task::batch([save, open])
        }
        ViewMessage::CopyProjectPath => {
            app.navigation_panels.close_menu();
            let Some(path) = app.navigation_tabs.project_path.as_deref().map(str::to_owned) else {
                return Task::none();
            };
            let path = std::path::Path::new(&path)
                .canonicalize()
                .ok()
                .and_then(|p| p.to_str().map(|s| s.to_string()))
                .unwrap_or(path);
            iced::clipboard::write(path)
        }
        _ => Task::none(),
    }
}

async fn open_project_external(path: &str, target: ExternalOpenApp) -> Result<(), String> {
    desktop_session::external_open::open_project(
        crate::app::config::gateway_client_endpoint(),
        path,
        target.as_str(),
    )
    .await
}

#[cfg(test)]
#[path = "external_tests.rs"]
mod external_tests;
