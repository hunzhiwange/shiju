//! 搜索效果的桌面跨域适配。
use crate::app::{App, Message, components::search_panel};
pub use desktop_search::SearchMessage;
use iced::{Task, widget::operation};

#[cfg(test)]
mod tests;

pub fn update(app: &mut App, message: SearchMessage) -> Task<Message> {
    match desktop_search::update(&mut app.search, message) {
        desktop_search::Effect::None => Task::none(),
        desktop_search::Effect::RefreshFiles { focus } => {
            app.refresh_search_panel_file_cache();
            if focus {
                operation::focus(search_panel::input_id())
            } else {
                search_panel::reset_scroll()
            }
        }
        desktop_search::Effect::Navigate { down } => {
            let count = search_panel::data(app).result_count();
            app.search
                .navigate(down, count)
                .map_or_else(Task::none, |index| search_panel::reveal_result(index).discard())
        }
        desktop_search::Effect::SelectCurrent => {
            let selected = search_panel::data(app).selected_message();
            selected.map_or_else(Task::none, |message| update(app, message))
        }
        desktop_search::Effect::OpenProject(path) => app.open_project_and_index(path),
        desktop_search::Effect::OpenFile { path, new_tab } => {
            crate::app::resource_tabs::open_file(app, path, new_tab)
        }
        desktop_search::Effect::OpenSession(id) => {
            let path = app.known_session_directory(&id).unwrap_or_default();
            Task::done(Message::Project(
                crate::app::message::project::ProjectMessage::OpenProjectSessionPressed(path, id),
            ))
        }
    }
}
