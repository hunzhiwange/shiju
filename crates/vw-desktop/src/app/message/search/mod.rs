use crate::app::{App, Message, components::search_panel};
use desktop_search::FileTarget;
pub use desktop_search::SearchMessage;
use iced::{Task, widget::operation};

#[cfg(test)]
mod tests;

pub fn update(app: &mut App, message: SearchMessage) -> Task<Message> {
    if matches!(message, SearchMessage::OpenFiles(FileTarget::Preview))
        && app.navigation_tabs.project_path.is_none()
    {
        return Task::done(Message::Project(Box::new(crate::app::message::ProjectMessage::OpenFilePressed)));
    }
    let refresh_on_open = matches!(message, SearchMessage::Toggle(true));
    match desktop_search::update(&mut app.search, message) {
        desktop_search::Effect::None => {
            if refresh_on_open {
                app.refresh_search_panel_file_cache();
                app.refresh_search_panel_results_cache();
            }
            Task::none()
        }
        desktop_search::Effect::RefreshFiles { focus } => {
            let input = if focus {
                operation::focus(search_panel::input_id())
            } else {
                search_panel::reset_scroll()
            };
            #[cfg(not(target_arch = "wasm32"))]
            if let Some(FileTarget::Checkout(_)) = app.search.file_target {
                let search = app.git_workbench.search_checkout_files(&app.search.search_text);
                return Task::batch([input, search]);
            }
            app.refresh_search_panel_file_cache();
            app.refresh_search_panel_results_cache();
            input
        }
        desktop_search::Effect::Navigate { down } => {
            app.refresh_search_panel_results_cache();
            let count = search_panel::data(app).result_count();
            app.search
                .navigate(down, count)
                .map_or_else(Task::none, |index| search_panel::reveal_result(index).discard())
        }
        desktop_search::Effect::SelectCurrent => {
            app.refresh_search_panel_results_cache();
            let selected = search_panel::data(app).selected_message();
            selected.map_or_else(Task::none, |message| update(app, message))
        }
        desktop_search::Effect::OpenProject(path) => app.open_project_and_index(path),
        desktop_search::Effect::OpenFile { path, target } => match target {
            Some(FileTarget::Preview) => crate::app::message::preview::update(
                app,
                crate::app::message::PreviewMessage::Open(path),
            ),
            #[cfg(not(target_arch = "wasm32"))]
            Some(FileTarget::Checkout(epoch)) => {
                app.git_workbench.open_checkout_result(epoch, path)
            }
            Some(FileTarget::NewTab(id)) => {
                crate::app::resource_tabs::open_file(app, path, Some(id))
            }
            None => crate::app::resource_tabs::open_file(app, path, None),
        },
        desktop_search::Effect::OpenSession(id) => {
            if let Some(target) = desktop_platform::session_link_id(&id) {
                return crate::app::session_actions::open_link(app, target.to_owned());
            }
            let path = app.known_session_directory(&id).unwrap_or_default();
            Task::done(Message::Project(Box::new(
                crate::app::message::project::ProjectMessage::OpenProjectSessionPressed(path, id),
            )))
        }
    }
}
