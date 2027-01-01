use crate::app::{App, Message};
use crate::app::message::{ProjectMessage, ViewMessage};
use desktop_apps_ui::apps_tiles::{self as domain, Event};
pub(crate) fn map(event: Event) -> Message {
    match event {
        Event::None => Message::None,
        Event::OpenMostRecent => Message::View(Box::new(ViewMessage::AppsOpenMostRecent)),
        Event::OpenFolder => Message::Project(Box::new(ProjectMessage::OpenFolderPressed)),
        Event::OpenProjectsSettings => Message::View(Box::new(ViewMessage::OpenProjects)),
        Event::ToggleWebLinksMenu => Message::View(Box::new(ViewMessage::ToggleWebLinksMenu)),
        Event::OpenWebUrlWithTitleAndSize(url, title, width, height) => Message::View(Box::new(ViewMessage::OpenWebUrlWithTitleAndSize(url, title, width, height))),
        Event::OpenUrlExternal(url) => Message::View(Box::new(ViewMessage::OpenUrlExternal(url))),
        Event::WebBookmarkEditStart(index) => Message::View(Box::new(ViewMessage::WebBookmarkEditStart(index))),
        Event::OpenKnowledge => Message::View(Box::new(ViewMessage::OpenKnowledge)),
        Event::OpenWorkflowTool => Message::View(Box::new(ViewMessage::OpenWorkflowTool)),
        Event::OpenThirdPartyAgents => Message::View(Box::new(ViewMessage::OpenThirdPartyAgents)),
        #[cfg(not(target_arch = "wasm32"))]
        Event::OpenCliWorkbench => Message::CliWorkbench(Box::new(crate::app::cli_workbench::Event::Open {
            backend: None,
            native_app: None,
        })),
        #[cfg(not(target_arch = "wasm32"))]
        Event::OpenGitWorkbench(tab) => Message::GitWorkbench(Box::new(crate::app::git_workbench::Event::Open(tab))),
        #[cfg(not(target_arch = "wasm32"))]
        Event::OpenFileEditor => Message::View(Box::new(ViewMessage::OpenFileEditor)),
        Event::AppsSearchChanged(query) => Message::View(Box::new(ViewMessage::AppsSearchChanged(query))),
    }
}
fn bookmarks(app: &App) -> impl Iterator<Item = domain::Bookmark<'_>> {
    app.web_navigation.web_bookmarks.iter().map(|bookmark| domain::Bookmark {
        title: &bookmark.title,
        url: &bookmark.url,
        width: bookmark.width,
        height: bookmark.height,
    })
}

pub(crate) fn launcher_tiles(app: &App, query: &str) -> Vec<domain::Tile> {
    let i18n = crate::app::i18n::I18n::new(app.general_settings.desktop_locale);
    domain::tiles(query, i18n, bookmarks(app))
}
