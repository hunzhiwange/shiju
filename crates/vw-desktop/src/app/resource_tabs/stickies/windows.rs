use super::super::note_window::level;
use super::*;
use iced::{Element, Size, Subscription};

const MIN_SIZE: Size = Size::new(242.0, 165.0);

pub(super) struct Floating {
    pub index: usize,
    pub editor: Option<text_editor::Content>,
    pub toolbar: markdown::Toolbar,
    // Only set while folded. This is local to the native window, not the note.
    pub expanded_size: Option<Size>,
}

pub(super) fn editor_id(id: window::Id) -> String {
    format!("{EDITOR}-{id:?}")
}

pub(crate) fn owns_window(app: &App, id: window::Id) -> bool {
    let state = &app.resource_tabs.stickies;
    state.windows.contains_key(&id) || state.closing.contains(&id)
}

pub(crate) fn window_closed(app: &mut App, id: window::Id) -> Task<Message> {
    let state = &mut app.resource_tabs.stickies;
    state.windows.remove(&id);
    if let Some(i) = state.closing.iter().position(|&pending| pending == id) {
        state.closing.remove(i);
        if i < state.sent_closes {
            state.sent_closes -= 1;
        }
    }
    if state.sync == Sync::Pending { state.save() } else { Task::none() }
}

pub(crate) fn floating_view(app: &App, id: window::Id) -> Element<'_, Message> {
    let state = &app.resource_tabs.stickies;
    let Some(window) = state.windows.get(&id) else { return iced::widget::Space::new().into() };
    let i18n = desktop_i18n::I18n::new(app.general_settings.desktop_locale);
    use crate::app::message::ViewMessage;
    let content: Element<'_, Message> =
        iced::widget::responsive(move |size| view::floating(state, id, window, i18n, size)).into();
    content.map(move |event| match event {
        Message::View(view) => match *view {
            ViewMessage::ResourceTab(Event::Sticky(Action::Files(note_files::Action::Open(
                index,
                file,
                preview,
                _,
            )))) => file_message(note_files::Action::Open(index, file, preview, Some(id))),
            view => Message::View(Box::new(view)),
        },
        other => other,
    })
}

pub(crate) fn reminder_subscription(app: &App) -> Subscription<Message> {
    let state = &app.resource_tabs.stickies;
    if state.board.notes.iter().any(|note| note.reminder.is_some()) {
        iced::time::every(Duration::from_secs(5)).map(|_| send(Action::Tick))
    } else {
        Subscription::none()
    }
}

impl State {
    pub(super) fn close_windows(&mut self) {
        self.closing.extend(self.windows.drain().map(|(id, _)| id));
    }

    pub(super) fn window_id(&self, index: usize) -> Option<window::Id> {
        self.windows.iter().find_map(|(&id, w)| (w.index == index).then_some(id))
    }

    pub(super) fn close_note(&mut self, index: usize) {
        if let Some(id) = self.window_id(index) {
            self.windows.remove(&id);
            self.closing.push(id);
        }
    }

    pub(super) fn open_window(&mut self, index: usize) -> Task<Message> {
        let Some(note) = self.board.notes.get(index).filter(|n| n.folder == Folder::Board) else {
            return Task::none();
        };
        if let Some(id) = self.window_id(index) {
            return window::minimize(id, false)
                .chain(self.window_fold(id, None))
                .chain(window::gain_focus(id));
        }
        let (id, open) = window::open(window::Settings {
            size: Size::new(332.0, 290.0),
            min_size: Some(MIN_SIZE),
            level: level(note.pinned),
            exit_on_close_request: false,
            ..Default::default()
        });
        self.windows.insert(
            id,
            Floating {
                index,
                editor: note.text.is_empty().then(text_editor::Content::new),
                expanded_size: None,
                toolbar: markdown::Toolbar::default(),
            },
        );
        open.map(|_| Message::None)
    }

    pub(super) fn window_fold(&mut self, id: window::Id, size: Option<Size>) -> Task<Message> {
        let Some(w) = self.windows.get_mut(&id) else { return Task::none() };
        w.toolbar.close();
        super::super::note_window::fold(id, &mut w.expanded_size, size, MIN_SIZE)
    }

    pub(super) fn pin(&mut self, index: usize) -> Task<Message> {
        let note = &mut self.board.notes[index];
        note.pinned = !note.pinned;
        let level = level(note.pinned);
        let update =
            self.window_id(index).map(|id| window::set_level(id, level)).unwrap_or_else(Task::none);
        Task::batch([update, self.edited(index)])
    }

    pub(super) fn sync_editors(&mut self, index: usize, from: Option<window::Id>) {
        self.documents[index].take();
        let text = &self.board.notes[index].text;
        for pane in self.tabs.parked.values_mut() {
            if pane.selected == Some(index) && pane.editor.text() != *text {
                pane.toolbar.replace(&mut pane.editor, text);
            }
        }
        if from.is_some() && self.main.selected == Some(index) {
            self.main.toolbar.replace(&mut self.main.editor, text);
        }
        for (&id, w) in &mut self.windows {
            if Some(id) != from && w.index == index {
                if let Some(editor) = &mut w.editor {
                    w.toolbar.replace(editor, text);
                } else {
                    w.toolbar.history = Default::default();
                }
            }
        }
    }

    pub(super) fn window_format(
        &mut self,
        id: window::Id,
        command: markdown::Command,
    ) -> Task<Message> {
        let Some(w) = self.windows.get_mut(&id) else { return Task::none() };
        let Some(editor) = w.editor.as_mut().filter(|_| w.expanded_size.is_none()) else {
            return Task::none();
        };
        let (changed, task) = w.toolbar.update(command, editor, editor_id(id).into());
        if !changed {
            return task;
        }
        Task::batch([self.window_changed(id), task])
    }

    pub(super) fn window_edit(
        &mut self,
        id: window::Id,
        action: text_editor::Action,
    ) -> Task<Message> {
        let Some(w) = self.windows.get_mut(&id) else { return Task::none() };
        let Some(editor) = &mut w.editor else { return Task::none() };
        let changed = action.is_edit();
        w.toolbar.edit(editor, action);
        if !changed {
            return Task::none();
        }
        self.window_changed(id)
    }

    fn window_changed(&mut self, id: window::Id) -> Task<Message> {
        let w = &self.windows[&id];
        let Some(editor) = &w.editor else { return Task::none() };
        let index = w.index;
        self.board.notes[index].text = editor.text();
        self.board.notes[index].modified = chrono::Utc::now().timestamp_millis();
        self.sync_editors(index, Some(id));
        self.edited(index)
    }

    pub(super) fn window_preview(&mut self, id: window::Id) -> Task<Message> {
        if let Some(w) = self.windows.get_mut(&id) {
            w.toolbar.close();
            w.editor = w
                .editor
                .is_none()
                .then(|| text_editor::Content::with_text(&self.board.notes[w.index].text));
            if w.editor.is_some() {
                return operation::focus(editor_id(id));
            }
        }
        Task::none()
    }

    pub(super) fn fire_reminders(&mut self) -> (Task<Message>, bool) {
        let now = chrono::Utc::now().timestamp_millis();
        let mut tasks = Vec::new();
        for index in 0..self.board.notes.len() {
            if self.board.notes[index].reminder.is_some_and(|when| when <= now) {
                self.board.notes[index].reminder = None;
                self.record_update(index);
                tasks.push(self.open_window(index));
            }
        }
        let fired = !tasks.is_empty();
        if fired {
            tasks.push(self.changed());
        }
        (Task::batch(tasks), fired)
    }
}
