use super::note_batch::{self, Batch, Command as BatchCommand};
use super::note_files;
use super::{App, Event, Kind, Message, active, find, message};
use crate::app::config::{PreferencesScope, gateway_client_endpoint, preferences_scope};
use crate::app::state::ToastKind;
use gateway_desktop_settings::stickies::Edit;
use gateway_desktop_settings::stickies::{Board, BoardPosition, Folder, Ink, Note, Paper, Shape};
use gateway_desktop_settings::{GatewayDesktopSettingsClient, NoteChanges};
use iced::Task;
use iced::widget::{operation, scrollable, text_editor};
use iced::window;
use std::cell::OnceCell;
use std::collections::HashMap;
use std::time::Duration;
use vw_gateway_client::GatewayClient;

use super::note_markdown as markdown;
#[cfg(not(target_arch = "wasm32"))]
mod transfer;
mod view;
mod windows;
pub(super) use view::view;
pub(crate) use windows::{floating_view, owns_window, reminder_subscription, window_closed};
#[cfg(test)]
mod tests;

const EDITOR: &str = "sticky-note-editor";
const GRID: &str = "sticky-note-grid";
const PAPERS: [Paper; 12] = Paper::CYCLE;

#[derive(Default, Clone, Copy, PartialEq)]
enum Sort {
    #[default]
    Newest,
    Modified,
    Title,
}

#[derive(Default, Clone, Copy, PartialEq)]
pub enum Panel {
    #[default]
    Note,
    Paper,
    Reminder,
}

#[derive(Default, PartialEq)]
enum Sync {
    #[default]
    Idle,
    Loading,
    LoadFailed,
    Ready,
    Pending,
    Saving(u64),
    SaveFailed,
    Conflict,
}

#[derive(Default)]
pub(super) struct State {
    scope: Option<PreferencesScope>,
    generation: u64,
    // Keep the in-flight prefix immutable until acknowledged. Later edits use the
    // indices of the optimistic view and follow that prefix in order.
    edits: Vec<Edit>,
    sent: usize,
    files: note_files::State,
    sync: Sync,
    board: Board,
    main: Pane,
    tabs: super::note_tabs::Tabs<Pane>,
    documents: Vec<OnceCell<markdown::Document>>,
    windows: HashMap<window::Id, windows::Floating>,
    closing: Vec<window::Id>,
    sent_closes: usize,
    #[cfg(not(target_arch = "wasm32"))]
    importing: bool,
    confirm_reload: bool,
}

#[derive(Default)]
struct Pane {
    board_offset: (f64, f64),
    folder: Folder,
    batch: Batch,
    query: String,
    selected: Option<usize>,
    card_menu: Option<(usize, iced::Point)>,
    editor: text_editor::Content,
    toolbar: markdown::Toolbar,
    detail: bool,
    preview: bool,
    panel: Panel,
    list: bool,
    sort: Sort,
    all: bool,
    confirm_delete: bool,
}

#[derive(Clone)]
pub enum Action {
    Batch(BatchCommand),
    BatchMove(Folder),
    Files(note_files::Action),
    Loaded(u64, Option<Board>),
    QuickAdded(PreferencesScope, Result<gateway_desktop_settings::CreatedNote<Note>, ()>),
    Save(u64),
    Saved(u64, Result<bool, ()>),
    Retry,
    Reload(bool),
    Browse(Folder),
    Search(String),
    Create,
    Checklist,
    Duplicate,
    ShowAll,
    ToggleList,
    Sort,
    Preview,
    Panel(Panel),
    Format(Option<window::Id>, markdown::Command),
    ToggleTask(usize, usize),
    Shape(Shape),
    Ink(Ink),
    Remind(Option<u32>),
    Tick,
    Float(usize),
    Hide(usize),
    WindowEdit(window::Id, text_editor::Action),
    WindowFold(window::Id, Option<iced::Size>),
    WindowPreview(window::Id),
    WindowPin(window::Id),
    #[cfg(not(target_arch = "wasm32"))]
    Import,
    #[cfg(not(target_arch = "wasm32"))]
    Imported(u64, Option<u64>, Result<Option<String>, ()>),
    #[cfg(not(target_arch = "wasm32"))]
    Export,
    #[cfg(not(target_arch = "wasm32"))]
    ExportFailed,
    Select(usize),
    CardMenu(Option<(usize, iced::Point)>),
    MoveFromCard(usize, Folder),
    Place(usize, u64, i64, i64),
    PanBoard(iced::Vector),
    ResetBoardView,
    Back,
    Edit(text_editor::Action),
    Color(Paper),
    Pin,
    Move(Folder),
    Delete(bool),
}

impl std::fmt::Debug for Action {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Resource events can appear in logs. Keep note and search text private.
        f.write_str("StickyAction")
    }
}

fn send(action: Action) -> Message {
    message(Event::Sticky(action))
}

fn file_message(action: note_files::Action) -> Message {
    send(Action::Files(action))
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn floating_ids(app: &App) -> impl Iterator<Item = window::Id> + '_ {
    app.resource_tabs.stickies.windows.keys().copied()
}

fn current(app: &App) -> bool {
    active(app).and_then(|id| find(app, id)).is_some_and(|tab| matches!(tab.kind, Kind::Stickies))
}

fn visible_ids(app: &App) -> impl Iterator<Item = u64> + '_ {
    super::visible::resources(app)
        .filter(move |&id| find(app, id).is_some_and(|tab| matches!(tab.kind, Kind::Stickies)))
}

pub(super) fn activate(app: &mut App) -> Task<Message> {
    let ids: Vec<_> = visible_ids(app).collect();
    let task = activate_store(app, !ids.is_empty());
    let selected = active(app).filter(|id| ids.contains(id));
    let state = &mut app.resource_tabs.stickies;
    if ids.is_empty() || matches!(state.sync, Sync::Loading | Sync::Idle | Sync::LoadFailed) {
        return task;
    }
    if let Some(id) = selected
        && state.tabs.mount(&mut state.main, id)
    {
        let first = state.visible().first().copied();
        state.select(first, false);
    }
    for id in ids {
        if let Some(pane) = state.tabs.ensure(id) {
            let first = pane.visible(&state.board).first().copied();
            pane.select(&state.board, first, false);
        }
    }
    task
}

fn activate_store(app: &mut App, visible: bool) -> Task<Message> {
    let state = &mut app.resource_tabs.stickies;
    if !visible {
        state.main.card_menu = None;
    }
    if state.sent_closes < state.closing.len() {
        let pending = &state.closing[state.sent_closes..];
        state.sent_closes = state.closing.len();
        return Task::batch(pending.iter().copied().map(window::close));
    }
    if !visible {
        if matches!(state.sync, Sync::Ready | Sync::LoadFailed | Sync::Loading)
            && state.windows.is_empty()
            && !state.board.notes.iter().any(|note| note.reminder.is_some())
            && !state.import_in_progress()
            && !state.files.busy()
            && !app.resource_tabs.tabs.iter().any(|tab| matches!(tab.kind, Kind::Stickies))
        {
            state.reset();
        }
        if state.sync == Sync::Pending && state.windows.is_empty() {
            return state.save();
        }
        return Task::none();
    }
    if state.sync == Sync::Idle {
        return state.load();
    }
    Task::none()
}

pub(crate) fn apply_remote_created(
    created: gateway_desktop_settings::CreatedNote<Note>,
) -> Task<Message> {
    let scope = preferences_scope(&gateway_client_endpoint());
    Task::done(send(Action::QuickAdded(scope, Ok(created))))
}

pub(crate) fn quick_add(app: &mut App, text: String) -> Task<Message> {
    if text.trim().is_empty() {
        return Task::none();
    }
    let endpoint = gateway_client_endpoint();
    let scope = preferences_scope(&endpoint);
    let state = &mut app.resource_tabs.stickies;
    let has_local_edits = state.scope.as_ref() == Some(&scope)
        && (matches!(state.sync, Sync::Pending | Sync::Saving(_))
            || (state.sync == Sync::Ready && !state.edits.is_empty()));
    if has_local_edits {
        let now = chrono::Utc::now().timestamp_millis().max(1);
        let note = Note {
            text,
            paper: Paper::cycle(state.board.notes.len()),
            created: now,
            modified: now,
            folder: Folder::Board,
            ..Note::default()
        };
        state.prepend_committed_note(note.clone());
        state.edits.push(Edit::Create(note));
        state.generation += 1;
        let save_task = if matches!(state.sync, Sync::Saving(_)) {
            Task::none()
        } else {
            state.save()
        };
        return Task::batch([
            save_task,
            app.show_localized_toast(ToastKind::Success, "已添加到便签", vec![]),
        ]);
    }
    Task::perform(
        async move {
            let client = GatewayClient::new(endpoint).map_err(|_| ())?;
            GatewayDesktopSettingsClient::new(client.transport().clone())
                .create_sticky(&text)
                .await
                .map_err(|_| ())
        },
        move |result| send(Action::QuickAdded(scope, result)),
    )
}

impl Pane {
    fn visible(&self, board: &Board) -> Vec<usize> {
        let query = self.query.trim().to_lowercase();
        let mut indices: Vec<_> = board
            .notes
            .iter()
            .enumerate()
            .filter(|(_, note)| {
                (if self.all { note.folder != Folder::Trash } else { note.folder == self.folder })
                    && (query.is_empty() || note.text.to_lowercase().contains(&query))
            })
            .map(|(index, _)| index)
            .collect();
        match self.sort {
            Sort::Newest => {
                indices.sort_by_key(|&i| std::cmp::Reverse(board.notes[i].created))
            }
            Sort::Modified => {
                indices.sort_by_key(|&i| std::cmp::Reverse(board.notes[i].modified))
            }
            Sort::Title => indices.sort_by_cached_key(|&i| {
                board.notes[i]
                    .text
                    .lines()
                    .next()
                    .unwrap_or_default()
                    .trim_start_matches(['#', ' '])
                    .to_lowercase()
            }),
        }
        indices.sort_by_key(|&index| !board.notes[index].pinned);
        indices
    }

    fn free_layout(&self) -> bool {
        self.folder == Folder::Board && !self.all && !self.list && self.query.trim().is_empty()
    }

    fn select(&mut self, board: &Board, index: Option<usize>, detail: bool) {
        self.selected = index;
        self.toolbar.close();
        self.toolbar.history = Default::default();
        self.detail = detail;
        self.panel = Panel::Note;
        self.preview = index.is_some_and(|i| !board.notes[i].text.is_empty());
        self.confirm_delete = false;
        self.editor = index
            .map(|i| text_editor::Content::with_text(&board.notes[i].text))
            .unwrap_or_default();
    }

    fn prepend(&mut self) {
        if let Some(index) = &mut self.selected {
            *index += 1;
        }
        self.batch.shifted();
        self.card_menu = None;
    }
}

impl State {
    pub(super) fn close_tab(&mut self, id: u64) {
        self.tabs.close(&mut self.main, id);
    }

    pub(super) fn reset(&mut self) {
        self.close_windows();
        *self = Self {
            generation: self.generation + 1,
            closing: std::mem::take(&mut self.closing),
            sent_closes: self.sent_closes,
            ..Default::default()
        };
    }

    fn import_in_progress(&self) -> bool {
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.importing
        }
        #[cfg(target_arch = "wasm32")]
        {
            false
        }
    }

    fn load(&mut self) -> Task<Message> {
        self.main.batch.reset();
        self.main.card_menu = None;
        let endpoint = gateway_client_endpoint();
        self.scope = Some(preferences_scope(&endpoint));
        self.generation += 1;
        let generation = self.generation;
        self.sync = Sync::Loading;
        Task::perform(
            async move {
                let client = GatewayClient::new(endpoint).ok()?;
                GatewayDesktopSettingsClient::new(client.transport().clone())
                    .load_stickies()
                    .await
                    .ok()
            },
            move |board| send(Action::Loaded(generation, board)),
        )
    }

    fn record_update(&mut self, index: usize) {
        let note = self.board.notes[index].clone();
        match self.edits[self.sent..].last_mut() {
            Some(Edit::Create(last)) if index == 0 => *last = note,
            Some(Edit::Update(previous, last)) if *previous == index => *last = note,
            _ => self.edits.push(Edit::Update(index, note)),
        }
    }

    fn edited(&mut self, index: usize) -> Task<Message> {
        if self.main.batch.active && !self.main.query.trim().is_empty() && !self.visible().contains(&index) {
            self.main.batch.selected.remove(&index);
            if self.main.card_menu.is_some_and(|(target, _)| target == index) {
                self.main.card_menu = None;
            }
        }
        self.record_update(index);
        self.changed()
    }

    fn changed(&mut self) -> Task<Message> {
        self.generation += 1;
        if matches!(self.sync, Sync::Saving(_) | Sync::Conflict) {
            return Task::none();
        }
        self.sync = Sync::Pending;
        crate::app::message::after(Duration::from_millis(350), send(Action::Save(self.generation)))
    }

    fn save(&mut self) -> Task<Message> {
        let endpoint = gateway_client_endpoint();
        if self.scope.as_ref() != Some(&preferences_scope(&endpoint)) {
            self.reset();
            return Task::none();
        }
        let generation = self.generation;
        self.sync = Sync::Saving(generation);
        // Retry exactly the same batch if the previous response was lost.
        if self.sent == 0 {
            self.sent = self.edits.len();
        }
        let changes =
            NoteChanges { revision: self.board.revision, edits: self.edits[..self.sent].to_vec() };
        Task::perform(
            async move {
                let client = GatewayClient::new(endpoint).map_err(|_| ())?;
                GatewayDesktopSettingsClient::new(client.transport().clone())
                    .save_stickies(&changes)
                    .await
                    .map_err(|_| ())
            },
            move |result| send(Action::Saved(generation, result)),
        )
    }

    fn document(&self, index: usize) -> &markdown::Document {
        self.documents[index]
            .get_or_init(|| markdown::Document::parse(&self.board.notes[index].text))
    }

    fn visible(&self) -> Vec<usize> {
        self.main.visible(&self.board)
    }

    fn select(&mut self, index: Option<usize>, detail: bool) {
        self.main.select(&self.board, index, detail);
    }

    fn first(&mut self) -> Task<Message> {
        self.main.batch.reset();
        self.select(self.visible().first().copied(), false);
        operation::snap_to(GRID, scrollable::RelativeOffset::START)
    }

    fn add(&mut self, mut note: Note, edit: bool, scroll: bool) -> Task<Message> {
        self.main.batch.reset();
        self.main.card_menu = None;
        let now = chrono::Utc::now().timestamp_millis();
        note.created = now;
        note.modified = now;
        note.reminder = None;
        note.pinned = false;
        note.folder = Folder::Board;
        note.position = None;
        self.main.board_offset = (0.0, 0.0);
        self.main.all = false;
        self.main.folder = Folder::Board;
        self.main.query.clear();
        for pane in self.tabs.parked.values_mut() {
            pane.prepend();
        }
        for floating in self.windows.values_mut() {
            floating.index += 1;
        }
        self.edits.push(Edit::Create(note.clone()));
        self.files.front(None);
        self.board.notes.insert(0, note);
        self.documents.insert(0, OnceCell::new());
        self.select(Some(0), true);
        self.main.preview = !edit;
        if edit {
            self.main.editor.perform(text_editor::Action::Move(text_editor::Motion::DocumentEnd));
        }
        Task::batch([
            self.changed(),
            if edit { operation::focus(EDITOR) } else { Task::none() },
            if scroll { operation::snap_to(GRID, scrollable::RelativeOffset::START) } else { Task::none() },
        ])
    }

    fn remove_note(&mut self, index: usize) {
        self.edits.push(Edit::Delete(index));
        self.files.removed(index);
        self.board.notes.remove(index);
        for pane in self.tabs.parked.values_mut() {
            pane.batch.reset();
            pane.card_menu = None;
            if pane.selected == Some(index) {
                let first = pane.visible(&self.board).first().copied();
                pane.select(&self.board, first, false);
            } else if let Some(i) = &mut pane.selected && *i > index {
                *i -= 1;
            }
        }
        self.documents.remove(index);
        for window in self.windows.values_mut() {
            if window.index > index {
                window.index -= 1;
            }
        }
    }

    fn prepend_committed_note(&mut self, note: Note) {
        if let Some(selected) = &mut self.main.selected {
            *selected += 1;
        }
        for pane in self.tabs.parked.values_mut() {
            pane.prepend();
        }
        for floating in self.windows.values_mut() {
            floating.index += 1;
        }
        self.main.batch.shifted();
        if let Some((index, _)) = &mut self.main.card_menu {
            *index += 1;
        }
        self.files.front(None);
        self.board.notes.insert(0, note);
        self.documents.insert(0, OnceCell::new());
        if self.main.selected.is_none() {
            self.select(self.visible().first().copied(), false);
        }
    }

    fn move_notes(&mut self, indices: &[usize], folder: Folder) -> Task<Message> {
        let before = self.edits.len();
        for &index in indices {
            let note = &mut self.board.notes[index];
            if note.folder == folder {
                continue;
            }
            self.edits.push(Edit::Move(index, folder));
            note.folder = folder;
            if folder != Folder::Board {
                note.reminder = None;
                self.close_note(index);
            }
        }
        if self.edits.len() == before {
            return Task::none();
        }
        for pane in self.tabs.parked.values_mut() {
            pane.batch.reset();
            pane.card_menu = None;
            if pane.selected.is_some_and(|index| indices.contains(&index)) {
                let first = pane.visible(&self.board).first().copied();
                pane.select(&self.board, first, false);
            }
        }
        Task::batch([self.first(), self.changed()])
    }

    fn edit(&mut self, action: Action) -> Task<Message> {
        let card_menu = self.main.card_menu.take();
        match action {
            Action::Batch(command) => {
                self.main.detail = false;
                self.main.confirm_delete = false;
                let visible = self.visible();
                let targets = self.main.batch.update(command, &visible);
                if targets.is_empty() || self.main.folder != Folder::Trash || self.main.all {
                    return Task::none();
                }
                for index in targets {
                    self.remove_note(index);
                }
                return Task::batch([self.first(), self.changed()]);
            }
            Action::BatchMove(folder) => {
                let visible = self.visible();
                let indices = self.main.batch.take(&visible);
                return self.move_notes(&indices, folder);
            }
            Action::CardMenu(menu) => {
                self.main.card_menu = menu.filter(|(index, _)| self.visible().contains(index));
                if let Some((index, _)) = self.main.card_menu {
                    self.main.batch.right_click(index);
                }
                return Task::none();
            }
            Action::MoveFromCard(index, folder) => {
                return if card_menu.is_some_and(|(target, _)| target == index) {
                    self.move_notes(&[index], folder)
                } else {
                    Task::none()
                };
            }
            Action::PanBoard(delta) if self.main.free_layout() => {
                self.main.board_offset.0 += f64::from(delta.x);
                self.main.board_offset.1 += f64::from(delta.y);
                self.main.card_menu = None;
                return Task::none();
            }
            Action::ResetBoardView => {
                self.main.board_offset = (0.0, 0.0);
                self.main.card_menu = None;
                return Task::none();
            }
            Action::Place(index, generation, x, y)
                if generation == self.generation && self.main.free_layout() =>
            {
                let Some(note) = self.board.notes.get(index) else { return Task::none() };
                if note.folder != Folder::Board {
                    return Task::none();
                }
                let layer = self
                    .board
                    .notes
                    .iter()
                    .filter_map(|note| note.position.map(|position| position.layer))
                    .max()
                    .unwrap_or_default()
                    .saturating_add(1);
                self.board.notes[index].position = Some(BoardPosition { x, y, layer });
                return self.edited(index);
            }
            Action::ToggleList => {
                self.main.list = !self.main.list;
                return Task::none();
            }
            Action::Sort => {
                self.main.sort = match self.main.sort {
                    Sort::Newest => Sort::Modified,
                    Sort::Modified => Sort::Title,
                    Sort::Title => Sort::Newest,
                };
                return operation::snap_to(GRID, scrollable::RelativeOffset::START);
            }
            Action::ShowAll => {
                self.main.folder = Folder::Board;
                self.main.all = true;
                self.main.query.clear();
                return self.first();
            }
            Action::Browse(folder) => {
                self.main.all = false;
                self.main.folder = folder;
                self.main.query.clear();
                return self.first();
            }
            Action::Search(query) => {
                self.main.query = query;
                return self.first();
            }
            Action::Back => {
                self.main.detail = false;
                self.main.confirm_delete = false;
                return Task::none();
            }
            Action::Select(index) if self.visible().contains(&index) => {
                self.select(Some(index), true);
                if self.board.notes[index].folder != Folder::Trash {
                    self.main.preview = false;
                    return operation::focus(EDITOR);
                }
                return Task::none();
            }
            Action::Create | Action::Checklist => {
                let checklist = matches!(action, Action::Checklist);
                let text = if checklist { "- [ ] ".to_owned() } else { String::new() };
                let paper = if checklist {
                    Paper::Ivory
                } else {
                    PAPERS[self.board.notes.len() % PAPERS.len()]
                };
                return self.add(Note { text, paper, ..Note::default() }, true, true);
            }
            Action::ToggleTask(index, task) => {
                let Some(note) = self.board.notes.get_mut(index) else { return Task::none() };
                if note.folder == Folder::Trash || !markdown::toggle(&mut note.text, task) {
                    return Task::none();
                }
                note.modified = chrono::Utc::now().timestamp_millis();
                if self.main.selected == Some(index) {
                    self.main.toolbar.replace(&mut self.main.editor, &note.text);
                }
                self.sync_editors(index, None);
                return self.edited(index);
            }
            Action::Float(index) => return self.open_window(index),
            Action::Hide(index) => {
                self.close_note(index);
                return Task::none();
            }
            Action::Panel(panel) => {
                self.main.panel = if self.main.panel == panel { Panel::Note } else { panel };
                return Task::none();
            }
            Action::Preview if self.main.folder != Folder::Trash => {
                self.main.toolbar.close();
                self.main.preview = !self.main.preview;
                self.main.panel = Panel::Note;
                return if self.main.preview { Task::none() } else { operation::focus(EDITOR) };
            }
            #[cfg(not(target_arch = "wasm32"))]
            Action::Import if !self.importing => {
                self.importing = true;
                let generation = self.generation;
                let owner = self.tabs.owner;
                return Task::perform(markdown::pick_file(), move |result| {
                    send(Action::Imported(generation, owner, result))
                });
            }
            #[cfg(not(target_arch = "wasm32"))]
            Action::Export => {
                return self.main.selected
                    .map(|i| transfer::export(self.board.notes[i].text.clone()))
                    .unwrap_or_else(Task::none);
            }
            _ => {}
        }

        let Some(index) = self.main.selected else { return Task::none() };
        if matches!(action, Action::Duplicate) && self.main.folder != Folder::Trash {
            return self.add(self.board.notes[index].clone(), false, true);
        }
        let note = &mut self.board.notes[index];
        match action {
            Action::Delete(confirm) if self.main.folder == Folder::Trash => {
                if !confirm || !self.main.confirm_delete {
                    self.main.confirm_delete = confirm;
                    return Task::none();
                }
                self.remove_note(index);
                return Task::batch([self.first(), self.changed()]);
            }
            Action::Move(folder) => return self.move_notes(&[index], folder),
            Action::Edit(action) if !action.is_edit() => {
                self.main.toolbar.edit(&mut self.main.editor, action);
                return Task::none();
            }
            _ if self.main.folder == Folder::Trash => return Task::none(),
            Action::Format(None, command) if !self.main.preview => {
                let (changed, task) = self.main.toolbar.update(command, &mut self.main.editor, EDITOR.into());
                if !changed {
                    return task;
                }
                note.text = self.main.editor.text();
                self.main.preview = false;
                note.modified = chrono::Utc::now().timestamp_millis();
                self.sync_editors(index, None);
                return Task::batch([self.edited(index), task]);
            }
            Action::Edit(action) => {
                self.main.toolbar.edit(&mut self.main.editor, action);
                note.text = self.main.editor.text();
                self.sync_editors(index, None);
                let note = &mut self.board.notes[index];
                note.modified = chrono::Utc::now().timestamp_millis();
                if !self.main.query.is_empty()
                    && !note.text.to_lowercase().contains(&self.main.query.trim().to_lowercase())
                {
                    self.main.query.clear();
                }
                return self.edited(index);
            }
            Action::Color(paper) => note.paper = paper,
            Action::Shape(shape) => note.shape = shape,
            Action::Ink(ink) => note.ink = ink,
            Action::Remind(minutes) if note.folder == Folder::Board => {
                note.reminder =
                    minutes.map(|m| chrono::Utc::now().timestamp_millis() + i64::from(m) * 60_000);
                self.main.panel = Panel::Note;
            }
            Action::Pin => return self.pin(index),
            _ => return Task::none(),
        }
        note.modified = chrono::Utc::now().timestamp_millis();
        self.edited(index)
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) fn replace_image(
    state: &mut State,
    target: u64,
    old: &gateway_desktop_settings::note_files::Attachment,
    replacement: gateway_desktop_settings::note_files::Attachment,
) -> Option<Task<Message>> {
    if state.scope.as_ref() != Some(&preferences_scope(&gateway_client_endpoint()))
        || state.sync == Sync::Conflict
    {
        return None;
    }
    let (link, new_link) = note_files::remap_image_link(&old.id, &replacement.id);
    let index = state.files.replace_image(&mut state.board.notes, target, old, replacement)?;
    let note = &mut state.board.notes[index];
    note.text = note.text.replace(&link, &new_link);
    note.modified = chrono::Utc::now().timestamp_millis();
    state.documents[index].take();
    for pane in std::iter::once(&mut state.main)
        .chain(state.tabs.parked.values_mut())
        .filter(|pane| pane.selected == Some(index))
    {
        note_files::remap_image_in_editor(
            Some(&mut pane.editor), &mut pane.toolbar, &link, &new_link,
        );
    }
    if let Some(window) = state.windows.values_mut().find(|window| window.index == index) {
        note_files::remap_image_in_editor(
            window.editor.as_mut(), &mut window.toolbar, &link, &new_link,
        );
    }
    Some(state.edited(index))
}

pub(super) fn update(app: &mut App, action: Action) -> Task<Message> {
    let visible = current(app);
    let reload_visible = visible || (matches!(&action, Action::QuickAdded(..)) && visible_ids(app).next().is_some());
    let i18n = desktop_i18n::I18n::new(app.general_settings.desktop_locale);
    #[cfg(not(target_arch = "wasm32"))]
    let preview_open = app.chat_image_preview.is_open();
    let state = &mut app.resource_tabs.stickies;
    match action {
        Action::Files(action) => {
            #[cfg(not(target_arch = "wasm32"))]
            if preview_open && matches!(&action, note_files::Action::Open(_, _, true, _)) {
                return Task::none();
            }
            if let note_files::Action::Paste(index, _) = &action {
                if state.main.selected == Some(*index) {
                    state.main.toolbar.close();
                }
                if let Some(w) = state.windows.values_mut().find(|w| w.index == *index) {
                    w.toolbar.close();
                }
            }
            if state.scope.as_ref() != Some(&preferences_scope(&gateway_client_endpoint()))
                || matches!(state.sync, Sync::Idle | Sync::Loading | Sync::LoadFailed)
            {
                return Task::none();
            }
            let mut result = state.files.handle(&mut state.board.notes, action, i18n, file_message);
            let mut tasks = vec![std::mem::take(&mut result.task)];
            if let Some(index) = result.changed {
                let selected = state.main.selected == Some(index);
                let floating = state.window_id(index);
                let target = if selected {
                    Some((&mut state.main.editor, &mut state.main.toolbar.history))
                } else {
                    floating
                        .and_then(|id| state.windows.get_mut(&id))
                        .and_then(|w| Some((w.editor.as_mut()?, &mut w.toolbar.history)))
                };
                let source = &mut state.board.notes[index].text;
                if let Some((editor, history)) = target {
                    let before = history.snapshot(editor);
                    result.apply(source, Some(editor));
                    history.record(before, editor);
                } else {
                    result.apply(source, None);
                }
                state.sync_editors(index, if selected { None } else { floating });
                if selected
                    && let Some(editor) = floating
                        .and_then(|id| state.windows.get_mut(&id))
                        .and_then(|window| window.editor.as_mut())
                {
                    editor.move_to(state.main.editor.cursor());
                }
                state.board.notes[index].modified = chrono::Utc::now().timestamp_millis();
                tasks.push(state.edited(index));
            }
            if result.downloaded {
                tasks.push(app.show_success_toast(i18n.__("已保存附件")));
            }
            if let Some(error) = result.error {
                tasks.push(app.show_error_toast(error));
            }
            #[cfg(not(target_arch = "wasm32"))]
            if let Some(event) = result.preview {
                tasks.push(crate::app::chat_image_preview::update(app, event));
            }
            Task::batch(tasks)
        }
        Action::Loaded(generation, result)
            if generation == state.generation && state.sync == Sync::Loading =>
        {
            let Some(board) = result else {
                state.sync = if state.confirm_reload { Sync::Conflict } else { Sync::LoadFailed };
                state.confirm_reload = false;
                return app.show_localized_toast(ToastKind::Error, "便签加载失败", vec![]);
            };
            state.close_windows();
            state.documents = board.notes.iter().map(|_| OnceCell::new()).collect();
            state.files = Default::default();
            state.edits.clear();
            state.sent = 0;
            state.tabs.parked.clear();
            state.board = board;
            state.sync = Sync::Ready;
            state.confirm_reload = false;
            state.main.query.clear();
            state.first()
        }
        Action::Save(generation)
            if generation == state.generation && state.sync == Sync::Pending =>
        {
            state.save()
        }
        Action::Saved(generation, result) if state.sync == Sync::Saving(generation) => match result
        {
            Ok(true) => {
                state.board.revision += 1;
                state.edits.drain(..state.sent);
                state.sent = 0;
                state.sync = Sync::Ready;
                if !state.edits.is_empty() {
                    return state.save();
                }
                Task::none()
            }
            failed => {
                let conflict = failed.is_ok();
                state.sync = if conflict { Sync::Conflict } else { Sync::SaveFailed };
                app.show_localized_toast(
                    ToastKind::Error,
                    if conflict {
                        "其他设备已更新便签，本次修改尚未保存"
                    } else {
                        "便签保存失败"
                    },
                    vec![],
                )
            }
        },
        Action::QuickAdded(scope, result) => match result {
            Ok(created) => {
                let mut sync_task = Task::none();
                if state.scope.as_ref() == Some(&scope) {
                    if state.sync == Sync::Ready
                        && state.edits.is_empty()
                        && state.board.revision + 1 == created.revision
                    {
                        state.board.revision = created.revision;
                        state.prepend_committed_note(created.note);
                    } else if state.sync == Sync::Loading {
                        sync_task = state.load();
                    } else if matches!(state.sync, Sync::Ready | Sync::LoadFailed)
                        && state.edits.is_empty()
                    {
                        if reload_visible {
                            sync_task = state.load();
                        } else if state.windows.is_empty()
                            && !state.board.notes.iter().any(|note| note.reminder.is_some())
                            && !state.import_in_progress()
                            && !state.files.busy()
                        {
                            state.reset();
                        }
                    }
                }
                Task::batch([
                    sync_task,
                    app.show_localized_toast(ToastKind::Success, "已添加到便签", vec![]),
                ])
            }
            Err(()) => app.show_localized_toast(ToastKind::Error, "便签保存失败", vec![]),
        },
        _ if state.sync == Sync::Loading => Task::none(),
        Action::Tick => {
            let (task, fired) = state.fire_reminders();
            if fired {
                app.main_windows.request_all_redraws();
            }
            task
        }
        Action::WindowEdit(id, action) => state.window_edit(id, action),
        Action::Format(Some(id), command) => state.window_format(id, command),
        Action::WindowFold(id, size) => state.window_fold(id, size),
        Action::WindowPreview(id) => state.window_preview(id),
        Action::WindowPin(id) => {
            let Some(index) = state.windows.get(&id).map(|w| w.index) else { return Task::none() };
            state.pin(index)
        }
        Action::ToggleTask(index, _) if state.windows.values().any(|w| w.index == index) => {
            state.edit(action)
        }
        #[cfg(not(target_arch = "wasm32"))]
        Action::Imported(generation, owner, result) if state.importing => {
            state.importing = false;
            match result {
                Ok(Some(text)) if state.generation == generation => {
                    if !state.tabs.swap_for_import(&mut state.main, owner) {
                        return Task::none();
                    }
                    let scroll = visible && state.tabs.owner == owner;
                    let save = state.add(Note { text, ..Note::default() }, false, scroll);
                    state.tabs.swap_for_import(&mut state.main, owner);
                    save
                }
                Ok(None) => Task::none(),
                _ => app.show_localized_toast(ToastKind::Error, "便签导入失败，请重试", vec![]),
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        Action::ExportFailed => app.show_localized_toast(ToastKind::Error, "便签导出失败", vec![]),
        Action::Retry if state.sync == Sync::LoadFailed => state.load(),
        Action::Retry if state.sync == Sync::SaveFailed => state.save(),
        Action::Reload(confirm) if state.sync == Sync::Conflict => {
            if confirm && state.confirm_reload {
                return state.load();
            }
            state.confirm_reload = confirm;
            Task::none()
        }
        action
            if visible && !matches!(state.sync, Sync::Idle | Sync::Loading | Sync::LoadFailed) =>
        {
            state.edit(action)
        }
        _ => Task::none(),
    }
}
