use super::note_batch::{self, Batch, Command as BatchCommand};
use super::{App, Event, Kind, Message, active, find, message};
use super::{note_files, note_markdown as markdown};
use crate::app::config::{PreferencesScope, gateway_client_endpoint, preferences_scope};
use crate::app::state::ToastKind;
use gateway_desktop_settings::memos::Edit;
use gateway_desktop_settings::memos::{Align, Body, Cell, CellValues, Fill, Note, Notebook, Sheet};
use gateway_desktop_settings::{GatewayDesktopSettingsClient, NoteChanges};
use iced::widget::{operation, scrollable, text_editor};
use iced::{Size, Task, window};
use std::cell::OnceCell;
use std::collections::HashMap;
use std::time::Duration;
use vw_gateway_client::GatewayClient;

mod clipboard;
mod list;
mod table;
use table::{FORMULA, FilterCondition, Panel, Table, raw};
mod view;
mod windows;
pub(super) use view::view;
pub(crate) use windows::{floating_view, owns_window, window_closed};
#[cfg(test)]
mod tests;

const CELL_INPUT: &str = "memos-cell";
const GRID: &str = "memos-grid";
const GRID_HORIZONTAL: &str = "memo-grid-horizontal";

#[derive(Default, PartialEq)]
enum Status {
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
    status: Status,
    book: Notebook,
    documents: Vec<OnceCell<markdown::Document>>,
    batch: Batch,
    query: String,
    archive: bool,
    trash: bool,
    #[cfg(not(target_arch = "wasm32"))]
    importing: Option<u64>,
    menu: Option<(usize, iced::Point)>,
    pressed: Option<usize>,
    collapsed: bool,
    show_list: bool,
    main: Editor,
    windows: HashMap<window::Id, Editor>,
    closing: HashMap<window::Id, bool>,
}

#[derive(Default)]
struct Editor {
    window: Option<window::Id>,
    pinned: bool,
    expanded_size: Option<Size>,
    toolbar: markdown::Toolbar,
    selected: usize,
    editor: text_editor::Content,
    preview: bool,
    cell: u16,
    table: Table,
    confirmation: Option<Confirm>,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Confirm {
    Delete,
    Reload,
}

#[derive(Clone)]
pub enum Action {
    Batch(BatchCommand),
    BatchPin(bool),
    BatchArchive,
    Files(note_files::Action),
    Loaded(u64, Option<Notebook>),
    Save(u64),
    Saved(u64, Result<bool, ()>),
    Retry,
    Desktop,
    DesktopRow(usize),
    Pin,
    Fold(Option<Size>),
    ToggleList(bool),
    Preview,
    Format(markdown::Command),
    ToggleTask(usize, usize),
    Search(String),
    BrowseArchive,
    BrowseTrash,
    BrowseMain,
    Restore(usize),
    BatchRestore,
    ListMenu(Option<(usize, iced::Point)>),
    ListPin(usize),
    Archive(usize),
    DeleteRow(usize),
    PressRow(usize),
    ReleaseRow(usize),
    CancelRowDrag,
    Create(bool),
    #[cfg(not(target_arch = "wasm32"))]
    Import,
    #[cfg(not(target_arch = "wasm32"))]
    Imported(u64, Result<Option<String>, ()>),
    Select(usize),
    Ask(Option<Confirm>),
    Confirm,
    Title(String),
    Edit(text_editor::Action),
    SelectCell(u16),
    SelectRange(u16, u16),
    CopyCells,
    PasteCells(String),
    CellValue(String),
    Bold,
    Italic,
    Align(Align),
    FormulaValue(String),
    Calculate(u64),
    Calculated(u64, Option<CellValues>),
    Recalculate,
    Sort(Option<(u16, bool)>),
    RowLines(u8),
    ToggleHeader,
    ShowFilter(Option<u16>),
    SelectGlobalFilter {
        blank: bool,
    },
    SetFilterCondition(FilterCondition),
    FilterQuery(String),
    ToggleValue(String),
    ApplyFilter,
    ClearFilters,
    ShowColor(String),
    ShowTextColor(String),
    TextColor(Option<[u8; 3]>),
    ColorHex(String),
    SameValue(bool),
    Fill(Fill),
    ClosePanel,
    Row,
    Column,
}

// Resource events can appear in diagnostics. Never print the note, query or edit payload.
impl std::fmt::Debug for Action {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("MemoAction")
    }
}

fn send(action: Action) -> Message {
    message(Event::Memo(action))
}

fn blank(sheet: bool) -> Note {
    let body = if sheet {
        Body::Sheet(Sheet { rows: 25, columns: 8, cells: Default::default() })
    } else {
        Body::Text(String::new())
    };
    Note {
        placement: Default::default(),
        attachments: vec![],
        title: String::new(),
        modified: 0,
        body,
    }
}

fn file_message(action: note_files::Action) -> Message {
    send(Action::Files(action))
}

fn current(app: &App) -> bool {
    active(app).and_then(|id| find(app, id)).is_some_and(|tab| matches!(tab.kind, Kind::Memos))
}

pub(super) fn activate(app: &mut App) -> Task<Message> {
    let visible = current(app);
    let state = &mut app.resource_tabs.memos;
    if state.closing.values().any(|sent| !sent) {
        return Task::batch(state.closing.iter_mut().filter_map(|(&id, sent)| {
            (!std::mem::replace(sent, true)).then(|| window::close(id))
        }));
    }
    if !visible {
        if state.windows.is_empty()
            && matches!(state.status, Status::Ready | Status::LoadFailed | Status::Loading)
            && !state.files.busy()
            && !app.resource_tabs.tabs.iter().any(|tab| matches!(tab.kind, Kind::Memos))
        {
            state.reset();
        }
        if state.status == Status::Pending && state.windows.is_empty() {
            return state.save();
        }
        return Task::none();
    }
    if state.status == Status::Idle {
        return state.load();
    }
    Task::none()
}

impl State {
    pub(super) fn reset(&mut self) {
        self.close_windows();
        *self = Self {
            generation: self.generation + 1,
            main: Editor {
                table: Table { revision: self.main.table.revision + 1, ..Table::default() },
                ..Default::default()
            },
            closing: std::mem::take(&mut self.closing),
            ..Self::default()
        };
    }

    fn load(&mut self) -> Task<Message> {
        self.batch.reset();
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.importing = None;
        }
        let endpoint = gateway_client_endpoint();
        self.scope = Some(preferences_scope(&endpoint));
        self.generation += 1;
        let generation = self.generation;
        self.status = Status::Loading;
        Task::perform(
            async move {
                let client = GatewayClient::new(endpoint).ok()?;
                GatewayDesktopSettingsClient::new(client.transport().clone())
                    .load_memos()
                    .await
                    .ok()
            },
            move |book| send(Action::Loaded(generation, book)),
        )
    }

    fn document(&self, index: usize) -> Option<&markdown::Document> {
        let Body::Text(source) = &self.book.notes[index].body else { return None };
        Some(self.documents[index].get_or_init(|| markdown::Document::parse(source)))
    }

    fn remove_note(&mut self, index: usize) {
        self.batch.reset();
        self.menu = None;
        self.pressed = None;
        self.hide_window(index);
        for pane in self.windows.values_mut() {
            if pane.selected > index {
                pane.selected -= 1;
            }
        }
        self.files.removed(index);
        self.book.notes.remove(index);
        self.documents.remove(index);
    }

    fn insert_blank(&mut self, sheet: bool) {
        for pane in self.windows.values_mut() {
            pane.selected += 1;
        }
        self.files.front(None);
        self.book.notes.insert(0, blank(sheet));
        self.documents.insert(0, OnceCell::new());
    }

    fn start_note(&mut self, sheet: bool) {
        self.batch.reset();
        self.archive = false;
        self.trash = false;
        self.menu = None;
        self.pressed = None;
        self.query.clear();
        let draft =
            self.book.notes.iter().enumerate().find_map(|(i, note)| {
                (note.modified == 0 && self.window_id(i).is_none()).then_some(i)
            });
        if let Some(pos) = draft {
            self.remove_note(pos);
        }
        self.insert_blank(sheet);
    }

    fn select(&mut self, index: usize) -> Task<Message> {
        self.show_list = false;
        let calculate = self.main.select(index, &self.book.notes[index]);
        Task::batch([
            operation::snap_to(GRID, scrollable::RelativeOffset::START),
            operation::snap_to(GRID_HORIZONTAL, scrollable::RelativeOffset::START),
            calculate,
        ])
    }

    fn changed(&mut self) -> Task<Message> {
        self.generation += 1;
        if matches!(self.status, Status::Saving(_) | Status::Conflict) {
            return Task::none();
        }
        self.status = Status::Pending;
        crate::app::message::after(Duration::from_millis(400), send(Action::Save(self.generation)))
    }

    fn save(&mut self) -> Task<Message> {
        let endpoint = gateway_client_endpoint();
        if self.scope.as_ref() != Some(&preferences_scope(&endpoint)) {
            self.reset();
            return Task::none();
        }
        self.status = Status::Saving(self.generation);
        let generation = self.generation;
        // Retry exactly the same batch if the previous response was lost.
        if self.sent == 0 {
            self.sent = self.edits.len();
        }
        let changes =
            NoteChanges { revision: self.book.revision, edits: self.edits[..self.sent].to_vec() };
        Task::perform(
            async move {
                let client = GatewayClient::new(endpoint).map_err(|_| ())?;
                GatewayDesktopSettingsClient::new(client.transport().clone())
                    .save_memos(&changes)
                    .await
                    .map_err(|_| ())
            },
            move |result| send(Action::Saved(generation, result)),
        )
    }

    fn edit(&mut self, action: Action) -> Task<Message> {
        self.edit_at(None, action)
    }

    fn edit_at(&mut self, target: Option<window::Id>, action: Action) -> Task<Message> {
        if target.is_none() {
            if let Some(task) = self.list_action(&action) {
                return task;
            }
        }
        let pane = match target {
            Some(id) => {
                let Some(pane) = self.windows.get_mut(&id) else { return Task::none() };
                pane
            }
            None => &mut self.main,
        };
        let position = pane.selected;
        if !matches!(action, Action::Ask(_) | Action::Confirm) {
            pane.confirmation = None;
        }
        let mut scroll = Task::none();
        let count = self.book.notes.len();
        let note = &mut self.book.notes[position];
        if note.placement.trashed
            && !matches!(
                action,
                Action::ToggleList(_)
                    | Action::Search(_)
                    | Action::Select(_)
                    | Action::Ask(_)
                    | Action::Confirm
                    | Action::Create(_)
                    | Action::SelectCell(_)
                    | Action::SelectRange(..)
            )
        {
            return Task::none();
        }
        match action {
            Action::Desktop if target.is_none() => return self.toggle_window(position),
            Action::Pin | Action::Fold(_) => return pane.window_action(action, note),
            _ if pane.expanded_size.is_some() => return Task::none(),
            Action::Preview if matches!(note.body, Body::Text(_)) => {
                pane.toolbar.menu = markdown::Menu::Closed;
                pane.preview = !pane.preview;
                return if pane.preview {
                    Task::none()
                } else {
                    operation::focus(pane.id("memo-body"))
                };
            }
            Action::ToggleList(compact) => {
                self.batch.reset();
                if compact {
                    self.show_list = !self.show_list;
                } else {
                    self.collapsed = !self.collapsed;
                }
                return Task::none();
            }
            Action::Search(value) => {
                self.batch.reset();
                self.query = value;
                return Task::none();
            }
            Action::Select(index) if index < count => return self.select(index),
            Action::Ask(confirm) => {
                pane.confirmation = confirm;
                return Task::none();
            }
            Action::Confirm => match pane.confirmation.take() {
                Some(Confirm::Reload) if self.status == Status::Conflict => return self.load(),
                Some(Confirm::Delete) => {
                    return self.delete_notes(vec![position]);
                }
                _ => return Task::none(),
            },
            Action::Create(sheet) => {
                self.start_note(sheet);
                return Task::batch([self.select(0), operation::focus("memo-title")]);
            }
            Action::Title(value) => note.title = value,
            Action::Format(command) if !pane.preview => {
                let Body::Text(body) = &mut note.body else { return Task::none() };
                let id = pane.id("memo-body");
                let (changed, task) = pane.toolbar.update(command, &mut pane.editor, id);
                if !changed {
                    return task;
                }
                *body = pane.editor.text();
                scroll = task;
            }
            Action::ToggleTask(position, task) if pane.preview && position == pane.selected => {
                let Body::Text(body) = &mut note.body else { return Task::none() };
                if !markdown::toggle(body, task) {
                    return Task::none();
                }
                // Only the one-byte checklist markers changed, so the cursor is still valid.
                let cursor = pane.editor.cursor();
                pane.editor = text_editor::Content::with_text(body);
                pane.editor.move_to(cursor);
            }
            Action::Edit(action) if !pane.preview => {
                let Body::Text(body) = &mut note.body else { return Task::none() };
                let changed = action.is_edit();
                markdown::perform(&mut pane.editor, action);
                if !changed {
                    return Task::none();
                }
                *body = pane.editor.text();
            }
            action => {
                let Body::Sheet(sheet) = &mut note.body else { return Task::none() };
                let move_to_bar =
                    matches!(&action, Action::CellValue(value) if value.starts_with('='));
                match action {
                    Action::Recalculate => return pane.recalculate(sheet),
                    Action::Sort(sort) => {
                        pane.table.sort = sort;
                        pane.table.range_end = None;
                        return operation::snap_to(
                            pane.id(GRID),
                            scrollable::RelativeOffset { x: None, y: Some(0.0) },
                        );
                    }
                    Action::ToggleHeader => {
                        pane.table.scroll_header = !pane.table.scroll_header;
                        return Task::none();
                    }
                    Action::RowLines(lines) => {
                        pane.table.extra_lines = lines.saturating_sub(1).min(9);
                        return Task::none();
                    }
                    Action::ShowFilter(column) => {
                        let filter = pane.table.filters.get(&column).cloned().unwrap_or_default();
                        pane.table.panel = Some(Panel::Filter(column, filter));
                        return Task::none();
                    }
                    Action::SelectGlobalFilter { blank } => {
                        let mut filter = pane.table.filters.get(&None).cloned().unwrap_or_default();
                        if blank {
                            filter = table::Filter {
                                condition: FilterCondition::Empty,
                                ..Default::default()
                            };
                        } else if filter.condition == FilterCondition::Empty {
                            filter = table::Filter::default();
                        }
                        pane.table.panel = Some(Panel::Filter(None, filter));
                        return Task::none();
                    }
                    Action::SetFilterCondition(condition) => {
                        if let Some(Panel::Filter(_, filter)) = &mut pane.table.panel
                            && filter.condition != condition
                        {
                            filter.condition = condition;
                            filter.values.clear();
                        }
                        return Task::none();
                    }
                    Action::FilterQuery(value) => {
                        if let Some(Panel::Filter(_, filter)) = &mut pane.table.panel {
                            filter.query = value;
                            filter.values.clear();
                        }
                        return Task::none();
                    }
                    Action::ToggleValue(value) => {
                        if let Some(Panel::Filter(_, filter)) = &mut pane.table.panel {
                            if !filter.values.remove(&value) {
                                filter.values.insert(value);
                            }
                        }
                        return Task::none();
                    }
                    Action::ApplyFilter => {
                        if let Some(Panel::Filter(column, filter)) = pane.table.panel.take() {
                            return pane.filter(sheet, column, filter);
                        }
                        return Task::none();
                    }
                    Action::ClearFilters => {
                        pane.table.filters.clear();
                        pane.table.range_end = None;
                        pane.table.editing_row = None;
                        pane.table.panel = None;
                        return Task::none();
                    }
                    Action::ClosePanel => {
                        pane.table.panel = None;
                        return Task::none();
                    }
                    Action::ShowColor(ref hex) | Action::ShowTextColor(ref hex) => {
                        pane.table.panel = Some(Panel::Color {
                            hex: hex.clone(),
                            text: matches!(action, Action::ShowTextColor(_)),
                            same: false,
                        });
                        return Task::none();
                    }
                    Action::ColorHex(value) => {
                        if let Some(Panel::Color { hex, .. }) = &mut pane.table.panel {
                            *hex = value;
                        }
                        return Task::none();
                    }
                    Action::SameValue(value) => {
                        if let Some(Panel::Color { same, .. }) = &mut pane.table.panel {
                            *same = value;
                        }
                        return Task::none();
                    }
                    Action::Fill(_)
                    | Action::TextColor(_)
                    | Action::Bold
                    | Action::Italic
                    | Action::Align(_) => {
                        let same = matches!(action, Action::Fill(_) | Action::TextColor(_))
                            && matches!(
                                pane.table.panel.take(),
                                Some(Panel::Color { same: true, .. })
                            );
                        let active = sheet.cells.get(&pane.cell);
                        let bold = !active.is_some_and(|cell| cell.bold);
                        let italic = !active.is_some_and(|cell| cell.italic);
                        for key in pane.table.keys_to_fill(sheet, pane.cell, same) {
                            let cell = sheet.cells.entry(key).or_default();
                            match action {
                                Action::Fill(fill) => cell.fill = fill,
                                Action::TextColor(color) => cell.text_color = color,
                                Action::Bold => cell.bold = bold,
                                Action::Italic => cell.italic = italic,
                                Action::Align(align) => cell.align = align,
                                _ => unreachable!(),
                            }
                            if *cell == Cell::default() {
                                sheet.cells.remove(&key);
                            }
                        }
                    }
                    Action::SelectRange(anchor, end) => {
                        if [anchor, end].iter().all(|&key| {
                            key / Sheet::MAX_COLUMNS < sheet.rows
                                && key % Sheet::MAX_COLUMNS < sheet.columns
                        }) {
                            pane.cell = anchor;
                            pane.table.range_end = (anchor != end).then_some(end);
                            pane.table.editing_row = None;
                        }
                        return Task::none();
                    }
                    Action::SelectCell(key)
                        if key / Sheet::MAX_COLUMNS < sheet.rows
                            && key % Sheet::MAX_COLUMNS < sheet.columns =>
                    {
                        pane.table.editing_row = None;
                        pane.table.range_end = None;
                        pane.cell = key;
                        let input = if raw(sheet, key).starts_with('=')
                            || pane.table.results.contains_key(&key)
                        {
                            FORMULA
                        } else {
                            CELL_INPUT
                        };
                        return operation::focus(pane.id(input))
                            .chain(operation::select_all(pane.id(input)));
                    }
                    Action::Row if sheet.rows < Sheet::MAX_ROWS => {
                        pane.table.range_end = None;
                        pane.cell =
                            sheet.rows * Sheet::MAX_COLUMNS + pane.cell % Sheet::MAX_COLUMNS;
                        sheet.rows += 1;
                        scroll = operation::snap_to(
                            pane.id(GRID),
                            scrollable::RelativeOffset { x: None, y: Some(1.0) },
                        );
                    }
                    Action::Column if sheet.columns < Sheet::MAX_COLUMNS => {
                        pane.table.range_end = None;
                        pane.cell =
                            pane.cell / Sheet::MAX_COLUMNS * Sheet::MAX_COLUMNS + sheet.columns;
                        sheet.columns += 1;
                        scroll = operation::snap_to(
                            pane.id(GRID_HORIZONTAL),
                            scrollable::RelativeOffset { x: Some(1.0), y: None },
                        );
                    }
                    Action::CellValue(value) | Action::FormulaValue(value) => {
                        pane.table.range_end = None;
                        let cell = sheet.cells.entry(pane.cell).or_default();
                        cell.value = value;
                        if *cell == Cell::default() {
                            sheet.cells.remove(&pane.cell);
                        }
                        if !pane.table.filters.is_empty() {
                            pane.table.editing_row = Some(pane.cell / Sheet::MAX_COLUMNS);
                        }
                        pane.table.results.remove(&pane.cell);
                        scroll = pane.recalculate(sheet);
                        if move_to_bar {
                            scroll = Task::batch([
                                scroll,
                                operation::focus(pane.id(FORMULA))
                                    .chain(operation::move_cursor_to_end(pane.id(FORMULA))),
                            ]);
                        }
                    }
                    _ => return Task::none(),
                }
            }
        }
        Task::batch([scroll, self.commit(position, target)])
    }

    fn commit(&mut self, position: usize, source: Option<window::Id>) -> Task<Message> {
        self.batch.reset();
        let index = self.book.notes[..position].iter().filter(|n| n.modified != 0).count();
        let draft = self.book.notes[position].modified == 0;
        let sync = self.sync_editors(position, source);
        self.documents[position].take();
        self.book.notes[position].modified = chrono::Utc::now().timestamp_millis();
        if position != 0 {
            self.menu = None;
            self.pressed = None;
            self.files.front(Some(position));
            self.book.notes[..=position].rotate_right(1);
            self.documents[..=position].rotate_right(1);
            for pane in std::iter::once(&mut self.main).chain(self.windows.values_mut()) {
                if pane.selected == position {
                    pane.selected = 0;
                } else if pane.selected < position {
                    pane.selected += 1;
                }
            }
        }
        let note = self.book.notes[0].clone();
        if draft {
            self.edits.push(Edit::Create(note));
        } else if index == 0
            && let Some(Edit::Create(last) | Edit::Update(_, last)) =
                self.edits[self.sent..].last_mut()
        {
            *last = note;
        } else {
            self.edits.push(Edit::Update(index, note));
        }
        Task::batch([sync, self.changed()])
    }
}

pub(super) fn update(app: &mut App, action: Action) -> Task<Message> {
    update_at(app, None, action)
}

pub(super) fn update_at(
    app: &mut App,
    target: Option<window::Id>,
    action: Action,
) -> Task<Message> {
    // Finishing a pending upload still belongs to the notebook if its window closed.
    let target = match &action {
        Action::Files(
            note_files::Action::Text(..)
            | note_files::Action::Flush(_)
            | note_files::Action::Progress(..)
            | note_files::Action::Finished(..)
            | note_files::Action::Thumbnail(..)
            | note_files::Action::Opened(_),
        ) => target.filter(|id| app.resource_tabs.memos.windows.contains_key(id)),
        _ => target,
    };
    let visible = target.is_some() || current(app);
    let i18n = desktop_i18n::I18n::new(app.general_settings.desktop_locale);
    let state = &mut app.resource_tabs.memos;
    let pane = match target {
        Some(id) => {
            let Some(pane) = state.windows.get_mut(&id) else { return Task::none() };
            pane
        }
        None => &mut state.main,
    };
    match action {
        Action::Files(action) => {
            if matches!(action, note_files::Action::Paste(..)) {
                pane.toolbar.menu = markdown::Menu::Closed;
            }
            if state.scope.as_ref() != Some(&preferences_scope(&gateway_client_endpoint()))
                || matches!(state.status, Status::Idle | Status::Loading | Status::LoadFailed)
            {
                return Task::none();
            }
            let mut result = state.files.handle(&mut state.book.notes, action, i18n, file_message);
            let job = std::mem::take(&mut result.task);
            let mut tasks = vec![match target {
                Some(id) => job.map(move |event| windows::route(id, event)),
                None => job,
            }];
            if let Some(index) = result.changed {
                if let Body::Text(source) = &mut state.book.notes[index].body {
                    let selected = pane.selected == index;
                    if result.apply(source, selected.then_some(&mut pane.editor)) && selected {
                        pane.toolbar.menu = markdown::Menu::Closed;
                        pane.preview = true;
                    }
                    if selected && source.trim().is_empty() {
                        pane.preview = false;
                    }
                }
                tasks.push(state.commit(index, target));
            }
            if result.downloaded {
                tasks.push(app.show_success_toast(i18n.__("已保存附件")));
            }
            if let Some(error) = result.error {
                tasks.push(app.show_error_toast(error));
            }
            Task::batch(tasks)
        }
        Action::Loaded(generation, result)
            if generation == state.generation && state.status == Status::Loading =>
        {
            let Some(mut book) = result.filter(Notebook::valid) else {
                if !state.book.notes.is_empty() {
                    state.status = Status::Conflict;
                    return app.show_localized_toast(
                        ToastKind::Error,
                        "备忘录加载失败",
                        Vec::new(),
                    );
                }
                state.status = Status::LoadFailed;
                return Task::none();
            };
            if book.notes.is_empty() {
                book.notes.push(blank(true));
            }
            state.close_windows();
            state.files = Default::default();
            state.edits.clear();
            state.sent = 0;
            state.documents = book.notes.iter().map(|_| OnceCell::new()).collect();
            state.batch.reset();
            state.book = book;
            state.status = Status::Ready;
            state.query.clear();
            state.menu = None;
            state.pressed = None;
            state.select(state.list_indices().first().copied().unwrap_or(0))
        }
        Action::Calculate(revision) => pane.calculate(revision, &state.book, state.scope.as_ref()),
        Action::Calculated(revision, result) => {
            if pane.table.revision == revision && pane.table.pending {
                pane.table.pending = false;
                pane.table.failed = result.is_none();
                pane.table.results = result.unwrap_or_default();
            }
            Task::none()
        }
        Action::Save(generation)
            if generation == state.generation && state.status == Status::Pending =>
        {
            state.save()
        }
        Action::Saved(generation, result) if state.status == Status::Saving(generation) => {
            match result {
                Ok(true) => {
                    state.book.revision += 1;
                    state.edits.drain(..state.sent);
                    state.sent = 0;
                    state.status = Status::Ready;
                    if !state.edits.is_empty() {
                        return state.save();
                    }
                    Task::none()
                }
                failed => {
                    let conflict = failed.is_ok();
                    state.status = if conflict { Status::Conflict } else { Status::SaveFailed };
                    app.show_localized_toast(
                        ToastKind::Error,
                        if conflict {
                            "备忘录已在其他设备修改，当前编辑尚未保存"
                        } else {
                            "备忘录保存失败"
                        },
                        Vec::new(),
                    )
                }
            }
        }
        Action::Retry if state.status == Status::LoadFailed => state.load(),
        Action::Retry if matches!(state.status, Status::SaveFailed | Status::Pending) => {
            state.save()
        }
        Action::Loaded(..) | Action::Saved(..) | Action::Save(_) | Action::Retry => Task::none(),
        #[cfg(not(target_arch = "wasm32"))]
        Action::Import => {
            if target.is_some()
                || !visible
                || state.importing.is_some()
                || matches!(state.status, Status::Idle | Status::Loading | Status::LoadFailed)
            {
                return Task::none();
            }
            let generation = state.generation;
            state.importing = Some(generation);
            Task::perform(markdown::pick_file(), move |result| {
                send(Action::Imported(generation, result))
            })
        }
        #[cfg(not(target_arch = "wasm32"))]
        Action::Imported(generation, result) => {
            if target.is_some() || state.importing != Some(generation) {
                return Task::none();
            }
            state.importing = None;
            match result {
                Ok(Some(text)) => {
                    state.start_note(false);
                    state.book.notes[0].body = Body::Text(text);
                    Task::batch([state.select(0), state.commit(0, None)])
                }
                Ok(None) => Task::none(),
                Err(()) => {
                    app.show_localized_toast(ToastKind::Error, "备忘录导入失败，请重试", Vec::new())
                }
            }
        }
        Action::CopyCells | Action::PasteCells(_) => {
            if !visible
                || pane.table.panel.is_some()
                || pane.confirmation.is_some()
                || matches!(state.status, Status::Idle | Status::Loading | Status::LoadFailed)
            {
                return Task::none();
            }
            let Some(Note { body: Body::Sheet(sheet), .. }) =
                state.book.notes.get_mut(pane.selected).filter(|n| !n.placement.trashed)
            else {
                return Task::none();
            };
            let Action::PasteCells(text) = action else {
                return iced::clipboard::write(pane.table.copy_cells(sheet, pane.cell));
            };
            if let Err(error) = pane.table.paste_cells(sheet, &mut pane.cell, &text) {
                return app.show_localized_toast(ToastKind::Error, error, Vec::new());
            }
            let recalc = pane.recalculate(sheet);
            let position = pane.selected;
            Task::batch([recalc, state.commit(position, target)])
        }
        action
            if visible
                && !state.book.notes.is_empty()
                && !matches!(state.status, Status::Loading | Status::LoadFailed) =>
        {
            if target.is_none() { state.edit(action) } else { state.edit_at(target, action) }
        }
        _ => Task::none(),
    }
}
