use super::super::note_window;
use super::*;
use crate::app::message::ViewMessage;
use iced::Element;
use iced::widget::{Space, responsive};

fn minimum(note: &Note) -> Size {
    match note.body {
        Body::Text(_) => Size::new(320.0, 220.0),
        Body::Sheet(_) => Size::new(390.0, 300.0),
    }
}

pub(crate) fn owns_window(app: &App, id: window::Id) -> bool {
    let state = &app.resource_tabs.memos;
    state.windows.contains_key(&id) || state.closing.contains_key(&id)
}

pub(crate) fn window_closed(app: &mut App, id: window::Id) -> Task<Message> {
    let state = &mut app.resource_tabs.memos;
    state.windows.remove(&id);
    state.closing.remove(&id);
    if state.status == Status::Pending { state.save() } else { Task::none() }
}

pub(super) fn send_to(target: Option<window::Id>, action: Action) -> Message {
    match target {
        Some(id) => message(Event::MemoWindow(id, action)),
        None => send(action),
    }
}

// The tab and native windows share widgets. Only memo events need a window
// destination. Links and other application messages keep their usual handlers.
pub(super) fn route(id: window::Id, event: Message) -> Message {
    match event {
        Message::SampleScreenColor(action) => {
            crate::app::components::color_picker::sample_action(move |hex| route(id, action.apply(hex)))
        }
        Message::View(view) => match *view {
            ViewMessage::ResourceTab(Event::Memo(Action::Files(note_files::Action::Open(
                index,
                file,
                preview,
                _,
            )))) => send_to(
                Some(id),
                Action::Files(note_files::Action::Open(index, file, preview, Some(id))),
            ),
            ViewMessage::ResourceTab(Event::Memo(action)) => send_to(Some(id), action),
            view => Message::View(Box::new(view)),
        },
        other => other,
    }
}

pub(crate) fn floating_view(app: &App, id: window::Id) -> Element<'_, Message> {
    let state = &app.resource_tabs.memos;
    let Some(pane) = state.windows.get(&id) else { return Space::new().into() };
    let i18n = desktop_i18n::I18n::new(app.general_settings.desktop_locale);
    let theme = &app.appearance.app_theme;
    let content: Element<'_, Message> =
        responsive(move |size| view::floating(state, pane, i18n, size, theme)).into();
    content.map(move |event| route(id, event))
}

impl Editor {
    pub(super) fn id(&self, name: &'static str) -> iced::widget::Id {
        match self.window {
            Some(id) => format!("{name}-{id:?}").into(),
            None => name.into(),
        }
    }

    pub(super) fn select(&mut self, index: usize, note: &Note) -> Task<Message> {
        self.toolbar.close();
        self.selected = index;
        self.confirmation = None;
        self.cell = 0;
        self.table = Table {
            locale: self.table.locale,
            revision: table::next_revision(),
            ..Table::default()
        };
        self.toolbar.history = Default::default();
        match &note.body {
            Body::Text(body) => {
                self.preview = !body.trim().is_empty();
                self.editor = text_editor::Content::with_text(body);
                Task::none()
            }
            Body::Sheet(sheet) => {
                self.preview = false;
                self.editor = text_editor::Content::new();
                self.recalculate(sheet)
            }
        }
    }

    pub(super) fn recalculate(&mut self, sheet: &Sheet) -> Task<Message> {
        let task = self.table.recalculate(sheet);
        if let Some(id) = self.window { task.map(move |event| route(id, event)) } else { task }
    }

    pub(super) fn window_action(&mut self, action: Action, note: &Note) -> Task<Message> {
        let Some(id) = self.window else { return Task::none() };
        match action {
            Action::Pin => {
                self.pinned = !self.pinned;
                window::set_level(id, note_window::level(self.pinned))
            }
            Action::Fold(size) => {
                self.toolbar.close();
                self.table.panel = None;
                note_window::fold(id, &mut self.expanded_size, size, minimum(note))
            }
            _ => Task::none(),
        }
    }
}

impl State {
    pub(super) fn window_id(&self, index: usize) -> Option<window::Id> {
        self.windows.iter().find_map(|(&id, pane)| (pane.selected == index).then_some(id))
    }

    pub(super) fn hide_window(&mut self, index: usize) {
        if let Some(id) = self.window_id(index) {
            self.windows.remove(&id);
            self.closing.insert(id, false);
        }
    }

    pub(super) fn close_windows(&mut self) {
        self.closing.extend(self.windows.drain().map(|(id, _)| (id, false)));
    }

    pub(super) fn toggle_window(&mut self, index: usize) -> Task<Message> {
        if self.window_id(index).is_some() {
            self.hide_window(index);
            return Task::none();
        }
        let note = &self.book.notes[index];
        let size = match note.body {
            Body::Text(_) => Size::new(420.0, 370.0),
            Body::Sheet(_) => Size::new(720.0, 490.0),
        };
        let (id, open) = window::open(window::Settings {
            size,
            min_size: Some(minimum(note)),
            exit_on_close_request: false,
            ..Default::default()
        });
        let mut pane = Editor {
            window: Some(id),
            table: Table { locale: self.main.table.locale, ..Table::default() },
            ..Editor::default()
        };
        let calculate = pane.select(index, note);
        self.windows.insert(id, pane);
        Task::batch([open.map(|_| Message::None), calculate])
    }

    pub(super) fn sync_editors(
        &mut self,
        index: usize,
        source: Option<window::Id>,
    ) -> Task<Message> {
        let body = &self.book.notes[index].body;
        let mut tasks = Vec::new();
        let others = std::iter::once(&mut self.main)
            .chain(self.windows.values_mut())
            .filter(|pane| pane.window != source)
            .chain(self.tabs.parked.values_mut());
        for pane in others {
            if pane.selected != index {
                continue;
            }
            match body {
                Body::Text(text) if pane.editor.text() != *text => {
                    let cursor = pane.editor.cursor();
                    pane.toolbar.replace(&mut pane.editor, text);
                    let valid = |pos: text_editor::Position| {
                        pane.editor
                            .line(pos.line)
                            .is_some_and(|line| line.text.is_char_boundary(pos.column))
                    };
                    if valid(cursor.position) && cursor.selection.is_none_or(valid) {
                        pane.editor.move_to(cursor);
                    }
                    pane.toolbar.close();
                }
                Body::Sheet(sheet) => {
                    let valid = |k: u16| {
                        k / Sheet::MAX_COLUMNS < sheet.rows
                            && k % Sheet::MAX_COLUMNS < sheet.columns
                    };
                    if !valid(pane.cell) || pane.table.range_end.is_some_and(|k| !valid(k)) {
                        pane.cell = 0;
                        pane.table.range_end = None;
                    }
                    pane.table.context = None;
                    tasks.push(pane.recalculate(sheet));
                }
                _ => {}
            }
        }
        Task::batch(tasks)
    }
}
