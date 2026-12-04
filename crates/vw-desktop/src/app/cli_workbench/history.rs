use super::{Action, App, Event, Message, SessionKey, Surface, update};
use iced::Task;

#[derive(Clone, PartialEq, Eq)]
pub(crate) struct HistoryPage {
    surface: Surface,
    scope_generation: u64,
    session: Option<SessionKey>,
}

impl HistoryPage {
    pub(crate) fn current(app: &App, surface: Surface) -> Self {
        let state = surface.state(app);
        let session = state.selected_project().and_then(|(id, project)| {
            let active = project.active_tab()?;
            let (key, _) = project.tabs.iter().find(|(_, tab)| tab.view_id == active.view_id)?;
            Some(SessionKey { project: id.to_owned(), session: key.clone() })
        });
        Self { surface, scope_generation: state.scope_generation, session }
    }

    pub(crate) fn available(&self, app: &App) -> bool {
        let state = self.surface.state(app);
        state.scope_generation == self.scope_generation
            && match &self.session {
                Some(key) => state
                    .projects
                    .get(&key.project)
                    .and_then(|project| project.tabs.get(&key.session))
                    .is_some_and(|tab| !tab.hidden && !tab.missing),
                None => {
                    state.selected_project().and_then(|(_, project)| project.active_tab()).is_none()
                }
            }
    }

    pub(crate) fn restore(&self, app: &mut App) -> Task<Message> {
        let (Some(id), Some(key)) = (app.main_window_id, self.session.as_ref()) else {
            return Task::none();
        };
        update(app, self.surface.event(Event::Window(id, Action::SelectSession(key.clone()))))
    }
}
