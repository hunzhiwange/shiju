use crate::app::{App, Message, Screen, config, main_tabs, message};
use desktop_navigation::panel::project_workspace::project_path;
use desktop_terminal::workspace::{read_json, write_json};
use gateway_desktop_settings::{
    OPEN_PROJECT_TABS_PREF_KEY as KEY, OPEN_TAB_LAYOUT_PREF_KEY as TAB_LAYOUT, SavedTab,
};
use iced::{Task, window};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::path::PathBuf;

#[derive(Default)]
pub(crate) struct WindowRecovery {
    file: Option<PathBuf>,
    previous: Option<Layout>,
}

#[derive(Clone, Serialize, Deserialize, PartialEq)]
pub(crate) struct Layout {
    active: usize,
    windows: Vec<SavedWindow>,
}

#[derive(Clone, Serialize, Deserialize, PartialEq)]
struct SavedWindow {
    size: (f32, f32),
    position: (f32, f32),
    tabs: Vec<Value>,
    selected: Option<usize>,
    session: Option<String>,
    #[serde(default)]
    tab_layout: Option<main_tabs::layout::Layout>,
}

impl SavedWindow {
    fn preferences(&self) -> Value {
        json!({(KEY): self.tabs, (TAB_LAYOUT): self.tab_layout})
    }
}

fn layout_path() -> Option<PathBuf> {
    if cfg!(test) {
        return None;
    }
    crate::app::cli_workbench::workspace::storage_dir(&config::gateway_client_endpoint())
        .map(|dir| dir.join("main-windows.json"))
}

impl Layout {
    fn capture(app: &App) -> Option<Self> {
        let ids = app.main_windows.ordered_ids();
        if ids.len() < 2 {
            return None;
        }
        let active = ids.iter().position(|id| Some(*id) == app.main_windows.active_id())?;
        let mut windows = Vec::with_capacity(ids.len());
        for &id in ids {
            let view = app.window_snapshot(id)?;
            let mut tabs = Vec::new();
            let mut slots = Vec::new();
            let parked = app
                .main_windows
                .inactive_state(id)
                .map_or(&app.session_state.parked_project_tab_sessions, |s| {
                    &s.parked_project_tab_sessions
                });
            let mut session = None;
            for tab in &view.navigation_tabs.open_tabs {
                let Some(target) = main_tabs::target(app, tab) else { continue };
                if view.navigation_tabs.active_tab_id.as_ref() == Some(&tab.id) {
                    if let Some(path) = project_path(tab) {
                        session = view
                            .active_session_id
                            .map(str::to_owned)
                            .or_else(|| parked.get(path).cloned());
                    }
                }
                let alias = view.main_tabs.aliases.get(&tab.id).map(String::as_str);
                slots.push(tab.id.as_str());
                tabs.push(json!(SavedTab::new(target, alias)));
            }
            let tab_layout = main_tabs::layout::Layout::capture(
                app,
                view.navigation_tabs,
                view.main_tabs,
                view.active_session_id,
                parked,
                &slots,
            );
            windows.push(SavedWindow {
                size: view.window_size,
                position: view.window_position,
                tabs,
                selected: tab_layout.selected,
                tab_layout: Some(tab_layout),
                session,
            });
        }
        Some(Self { active, windows })
    }

    fn valid(&self) -> bool {
        (2..=64).contains(&self.windows.len())
            && self.active < self.windows.len()
            && self.windows.iter().all(|saved| {
                saved.selected.is_none_or(|i| i < saved.tabs.len())
                    && saved.tabs.iter().all(|tab| SavedTab::from_preference(tab).is_some())
            })
    }
}

impl App {
    pub(crate) fn checkpoint_windows(&mut self) {
        let Some(path) = self.main_windows.recovery.file.as_ref() else { return };
        if self.main_windows.is_empty()
            || (self.main_windows.len() == 1 && self.main_windows.recovery.previous.is_none())
            || layout_path().as_ref() != Some(path)
        {
            return;
        }
        self.save_window_layout();
    }

    pub(crate) fn checkpoint_windows_task(&mut self) -> Task<Message> {
        let Some(path) = self.main_windows.recovery.file.clone() else { return Task::none() };
        if self.main_windows.is_empty()
            || (self.main_windows.len() == 1 && self.main_windows.recovery.previous.is_none())
            || layout_path().as_ref() != Some(&path)
        {
            return Task::none();
        }
        let layout = Layout::capture(self);
        if layout == self.main_windows.recovery.previous {
            return Task::none();
        }
        self.main_windows.recovery.previous = layout.clone();
        Task::perform(
            async move {
                let result = tokio::task::spawn_blocking(move || match &layout {
                    Some(layout) => write_json(&path, layout),
                    None => std::fs::remove_file(&path),
                })
                .await;
                match result {
                    Ok(Ok(())) => {}
                    Ok(Err(error)) => {
                        tracing::warn!(kind = ?error.kind(), "failed to save window layout")
                    }
                    Err(error) => {
                        tracing::warn!(error = %error, "window layout checkpoint task failed")
                    }
                }
            },
            |()| Message::None,
        )
    }

    fn save_window_layout(&mut self) {
        let Some(path) = self.main_windows.recovery.file.as_ref() else { return };
        let layout = Layout::capture(self);
        if layout == self.main_windows.recovery.previous {
            return;
        }
        let result = match &layout {
            Some(layout) => write_json(path, layout),
            None => std::fs::remove_file(path),
        };
        match result {
            Ok(()) => self.main_windows.recovery.previous = layout,
            Err(error) => tracing::warn!(kind = ?error.kind(), "failed to save window layout"),
        }
    }

    pub(crate) fn load_window_layout(&mut self) -> Option<Layout> {
        if self.shutdown_requested || self.main_windows.recovery.file.is_some() {
            return None;
        }
        let path = layout_path()?;
        self.read_window_layout(path)
    }

    fn read_window_layout(&mut self, path: PathBuf) -> Option<Layout> {
        self.main_windows.recovery.file = Some(path.clone());
        if self.main_windows.len() != 1
            || self.navigation_tabs.screen != Screen::Home
            || self.navigation_tabs.open_tabs.len() != 1
            || self.session_state.active_session_id.is_some()
        {
            return None;
        }
        match read_json::<Layout>(&path) {
            Ok(Some(layout)) if layout.valid() => {
                // Install primary tabs before the older, single-window preference is applied.
                self.restore_main_tabs(&layout.windows[0].preferences());
                Some(layout)
            }
            Ok(_) => None,
            Err(error) => {
                tracing::warn!(kind = ?error.kind(), "failed to read window layout");
                None
            }
        }
    }

    pub(crate) fn restore_window_layout(&mut self, layout: Layout) -> Task<Message> {
        let Some(primary) = self.main_windows.active_id() else { return Task::none() };
        let mut open_windows = Task::<Message>::none();
        let mut tasks = Vec::new();
        for (index, saved) in layout.windows.iter().enumerate() {
            let (x, y) = saved.position;
            let position =
                if x.is_finite() && y.is_finite() && x.abs() <= 16384. && y.abs() <= 16384. {
                    window::Position::Specific(iced::Point::new(x, y))
                } else {
                    window::Position::Centered
                };
            let mut settings = super::main_window_settings_with_position(false, position);
            let (width, height) = saved.size;
            if (420.0..=16384.).contains(&width) && (480.0..=16384.).contains(&height) {
                settings.size = iced::Size::new(width, height);
            }
            let id = if index == 0 {
                // AppKit restores and constrains the primary frame using its autosave name.
                #[cfg(not(target_os = "macos"))]
                {
                    self.startup_resize_checked = true;
                    open_windows = window::maximize(primary, false)
                        .chain(window::resize(primary, settings.size));
                    if let window::Position::Specific(point) = position {
                        open_windows = open_windows.chain(window::move_to(primary, point));
                    }
                }
                primary
            } else {
                let mut state =
                    crate::app::state::window_state::MainWindowState::for_new_window(self);
                state.window_size = (settings.size.width, settings.size.height);
                state.window_position = saved.position;
                state.startup_resize_checked = true;
                let (id, open) = window::open(settings);
                self.insert_secondary_window(id, state);
                #[cfg(windows)]
                let prepare = Self::prepare_windows_window(id, false);
                #[cfg(not(windows))]
                let prepare = self.restore_main_window_state_for(id, false);
                let backdrop = self.apply_native_backdrop_to_window(id);
                open_windows = open_windows.chain(open.discard().chain(prepare).chain(backdrop));
                id
            };
            let task = self
                .with_window_context(id, |app| {
                    if index != 0 {
                        app.restore_main_tabs(&saved.preferences());
                    }
                    if saved.tab_layout.is_some() {
                        let selected = app.activate_restored_tab();
                        let visible = crate::app::resource_tabs::activate_visible_resources(app);
                        return Task::batch([selected, visible]);
                    }
                    let Some(selected) = saved.selected else { return Task::none() };
                    // Home is implicit. Restoring a resource may allocate a fresh runtime ID.
                    let Some(tab) = app.navigation_tabs.open_tabs.get(selected + 1) else {
                        return Task::none();
                    };
                    // An unavailable page or duplicate resource may have been skipped.
                    let Some(target) = main_tabs::target(app, tab) else { return Task::none() };
                    let entry = &saved.tabs[selected];
                    if json!(target) != *entry.get("tab").unwrap_or(entry) {
                        return Task::none();
                    }
                    let tab_id = tab.id.clone();
                    if let Some(path) = project_path(tab) {
                        if config::gateway_client_endpoint().is_loopback()
                            && !std::path::Path::new(path).is_dir()
                        {
                            return Task::none();
                        }
                        if let Some(session) = &saved.session {
                            app.session_state
                                .parked_project_tab_sessions
                                .insert(path.to_owned(), session.clone());
                        }
                    }
                    message::view::panel::tabs::update(
                        app,
                        message::ViewMessage::TabSelected(tab_id),
                    )
                })
                .unwrap_or_else(Task::none);
            tasks.push(task.map(move |msg| crate::app::impls::wrap_for_window(id, msg)));
        }
        let focused = self.main_windows.ordered_ids()[layout.active];
        self.swap_in_window(focused);
        self.main_windows.recovery.previous = Some(layout);
        tasks.push(open_windows.chain(window::gain_focus(focused)));
        Task::batch(tasks)
    }
}

#[cfg(test)]
#[path = "window_recovery_tests.rs"]
mod tests;
