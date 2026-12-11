//! Host projections and cross-domain navigation mapping.
use crate::app::{App, Message};
use crate::app::message::{ProjectMessage, ViewMessage};
use desktop_apps_ui::apps_tiles::{self as domain, Event};
use iced::Element;
pub(crate) fn map(event: Event) -> Message {
    match event {
        Event::None => Message::None,
        Event::OpenMostRecent => Message::View(ViewMessage::AppsOpenMostRecent),
        Event::OpenFolder => Message::Project(ProjectMessage::OpenFolderPressed),
        Event::OpenProjectsSettings => Message::View(ViewMessage::OpenProjects),
        Event::ToggleWebLinksMenu => Message::View(ViewMessage::ToggleWebLinksMenu),
        Event::OpenWebUrlWithTitleAndSize(url, title, width, height) => Message::View(ViewMessage::OpenWebUrlWithTitleAndSize(url, title, width, height)),
        Event::OpenUrlExternal(url) => Message::View(ViewMessage::OpenUrlExternal(url)),
        Event::WebBookmarkEditStart(index) => Message::View(ViewMessage::WebBookmarkEditStart(index)),
        Event::OpenKnowledge => Message::View(ViewMessage::OpenKnowledge),
        Event::OpenWorkflowTool => Message::View(ViewMessage::OpenWorkflowTool),
        Event::OpenThirdPartyAgents => Message::View(ViewMessage::OpenThirdPartyAgents),
        #[cfg(not(target_arch = "wasm32"))]
        Event::OpenCliWorkbench => Message::CliWorkbench(crate::app::cli_workbench::Event::Open {
            backend: None,
            native_app: None,
        }),
        #[cfg(not(target_arch = "wasm32"))]
        Event::OpenGitWorkbench => Message::GitWorkbench(crate::app::git_workbench::Event::Open),
        #[cfg(not(target_arch = "wasm32"))]
        Event::OpenFileEditor => Message::View(ViewMessage::OpenFileEditor),
        Event::AppsSearchChanged(query) => Message::View(ViewMessage::AppsSearchChanged(query)),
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

pub(super) fn render_tiles_grid(app: &App, blocked: bool) -> Element<'_, Message> {
    domain::render_tiles_grid(
        app.window_size.0,
        &app.navigation_tabs.apps_search_query,
        crate::app::i18n::I18n::new(app.general_settings.desktop_locale),
        bookmarks(app),
        blocked,
    )
    .map(map)
}
pub(super) fn render_header(app: &App, blocked: bool) -> Element<'static, Message> {
    domain::render_header(&app.navigation_tabs.apps_search_query, crate::app::i18n::I18n::new(app.general_settings.desktop_locale), blocked).map(map)
}
