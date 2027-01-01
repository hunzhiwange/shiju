use super::note_batch::{self, Batch, Command as BatchCommand};
use super::{App, Event, Kind, Message, active, find, message};
use super::{note_files, note_markdown as markdown};
use crate::app::config::{PreferencesScope, gateway_client_endpoint, preferences_scope};
use crate::app::state::ToastKind;
use gateway_desktop_settings::memos::{
    Align, Body, Cell, CellValues, CheckboxLabels, ColumnType, Edit, Fill, FilterCondition,
    FilterPreset, FilterRule, Note, Notebook, Sheet, SheetEdit,
};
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
use table::{FORMULA, FilterDraft, Panel, Table, raw};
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
    #[cfg(not(target_arch = "wasm32"))]
    importing: Option<u64>,
    insert_count: u16,
    insert_count_dirty: bool,
    main: Editor,
    tabs: super::note_tabs::Tabs<Editor>,
    windows: HashMap<window::Id, Editor>,
    closing: HashMap<window::Id, bool>,
}

#[derive(Default)]
struct Editor {
    batch: Batch,
    query: String,
    archive: bool,
    trash: bool,
    menu: Option<(usize, iced::Point)>,
    pressed: Option<usize>,
    collapsed: bool,
    show_list: bool,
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

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum CellMenu {
    Main,
    Insert,
    Delete,
}

#[derive(Clone)]
pub enum Action {
    Batch(BatchCommand),
    BatchPin(bool),
    BatchArchive,
    Files(note_files::Action),
    Loaded(u64, Option<Notebook>),
    QuickAdded(PreferencesScope, Result<gateway_desktop_settings::CreatedNote<Note>, ()>),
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
    Imported(u64, Option<u64>, Result<Option<String>, ()>),
    Select(usize),
    Ask(Option<Confirm>),
    Confirm,
    Title(String),
    Edit(text_editor::Action),
    SelectCell(u16),
    SelectRange(u16, u16),
    HoverColumn(Option<u16>),
    ShowTypes(u16),
    SetType(u16, ColumnType),
    Checkbox(u16, CheckboxLabels),
    CheckboxLabel(bool, String),
    Options(u16, bool, Vec<(String, [u8; 3])>),
    OptionLabel(usize, String),
    ToggleChoice(String),
    PickCell(u16),
    ManualInput,
    Picker(chrono::NaiveDateTime, chrono::NaiveDate),
    ResizeColumn(u16, u16),
    ResizeRow(u16, u16),
    OpenCells(u16, iced::Point),
    CellMenu(Option<CellMenu>),
    InsertCount(u16),
    Structure(SheetEdit),
    ClearCells,
    CutCells,
    CopySource,
    ReadCells(bool),
    ClipboardCells(usize, u64, u16, Option<u16>, bool, String),
    CopyCells,
    AddCellsToNote(desktop_ui_controls::text_editor_context_menu::NoteTarget),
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
    AddFilterRule,
    SelectFilterRule(usize),
    RemoveFilterRule,
    FilterRuleColumn(Option<u16>),
    SelectFilterPreset(Option<usize>),
    FilterPresetName(String),
    SaveFilterPreset,
    SetFilterCondition(FilterCondition),
    FilterQuery(String),
    ToggleValue(String),
    ApplyFilter,
    ClearFilters,
    ShowColor(String),
    ShowTextColor(String),
    TextColor(Option<[u8; 3]>),
    ColorHex(String),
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
        Body::Sheet(Sheet {
            rows: 25,
            columns: 8,
            cells: Default::default(),
            column_types: Default::default(),
            column_widths: Default::default(),
            row_heights: Default::default(),
            filter_rules: Vec::new(),
            filter_presets: Vec::new(),
        })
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

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn floating_ids(app: &App) -> impl Iterator<Item = window::Id> + '_ {
    app.resource_tabs.memos.windows.keys().copied()
}

fn current(app: &App) -> bool {
    active(app).and_then(|id| find(app, id)).is_some_and(|tab| matches!(tab.kind, Kind::Memos))
}

fn visible_ids(app: &App) -> impl Iterator<Item = u64> + '_ {
    super::visible::resources(app)
        .filter(move |&id| find(app, id).is_some_and(|tab| matches!(tab.kind, Kind::Memos)))
}

pub(super) fn activate(app: &mut App) -> Task<Message> {
    let ids: Vec<_> = visible_ids(app).collect();
    let store = activate_store(app, !ids.is_empty());
    let selected = active(app).filter(|id| ids.contains(id));
    let state = &mut app.resource_tabs.memos;
    if ids.is_empty() || state.book.notes.is_empty() {
        return store;
    }
    let mut tasks = vec![store];
    let first = std::cell::LazyCell::new(|| {
        State::indices_for(&state.book.notes, false, false).first().copied().unwrap_or(0)
    });
    let locale = app.general_settings.desktop_locale;
    if let Some(id) = selected {
        let fresh = state.tabs.mount(&mut state.main, id);
        state.main.table.locale = locale;
        if fresh {
            tasks.push(state.main.select(*first, &state.book.notes[*first]));
        } else if !state.in_folder(state.main.selected)
            && let Some(index) = state.list_indices().first().copied()
        {
            tasks.push(state.main.select(index, &state.book.notes[index]));
        }
    }
    for id in ids {
        if let Some(pane) = state.tabs.ensure(id) {
            pane.table.locale = locale;
            tasks.push(pane.select(*first, &state.book.notes[*first]));
        }
    }
    Task::batch(tasks)
}

fn activate_store(app: &mut App, visible: bool) -> Task<Message> {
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
    let state = &mut app.resource_tabs.memos;
    let has_local_edits = state.scope.as_ref() == Some(&scope)
        && (matches!(state.status, Status::Pending | Status::Saving(_))
            || (state.status == Status::Ready && !state.edits.is_empty()));
    if has_local_edits {
        let note = Note {
            placement: Default::default(),
            attachments: vec![],
            title: String::new(),
            modified: chrono::Utc::now().timestamp_millis().max(1),
            body: Body::Text(text),
        };
        let select_task = state.prepend_committed_note(note.clone());
        state.edits.push(Edit::Create(note));
        state.generation += 1;
        let save_task =
            if matches!(state.status, Status::Saving(_)) { Task::none() } else { state.save() };
        return Task::batch([
            select_task,
            save_task,
            app.show_localized_toast(ToastKind::Success, "已添加到备忘录", Vec::new()),
        ]);
    }
    Task::perform(
        async move {
            let client = GatewayClient::new(endpoint).map_err(|_| ())?;
            GatewayDesktopSettingsClient::new(client.transport().clone())
                .create_text_memo(&text)
                .await
                .map_err(|_| ())
        },
        move |result| send(Action::QuickAdded(scope, result)),
    )
}

impl State {
    pub(super) fn close_tab(&mut self, id: u64) {
        self.tabs.close(&mut self.main, id);
    }

    pub(super) fn reset(&mut self) {
        self.close_windows();
        *self = Self {
            generation: self.generation + 1,
            main: Editor {
                table: Table {
                    locale: self.main.table.locale,
                    revision: table::next_revision(),
                    ..Table::default()
                },
                ..Default::default()
            },
            insert_count: self.insert_count,
            insert_count_dirty: self.insert_count_dirty,
            closing: std::mem::take(&mut self.closing),
            ..Self::default()
        };
    }

    pub(super) fn insert_count(&self) -> u16 {
        self.insert_count.clamp(1, Sheet::MAX_ROWS - 1)
    }

    pub(super) fn restore_insert_count(&mut self, count: u64) {
        if !self.insert_count_dirty
            && let Ok(count) = u16::try_from(count)
            && (1..Sheet::MAX_ROWS).contains(&count)
        {
            self.insert_count = count;
        }
    }

    pub(super) fn take_dirty_insert_count(&mut self) -> Option<u16> {
        std::mem::take(&mut self.insert_count_dirty).then(|| self.insert_count())
    }

    pub(super) fn clear_preferences(&mut self) {
        self.insert_count = 0;
        self.insert_count_dirty = false;
    }

    fn load(&mut self) -> Task<Message> {
        self.main.batch.reset();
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
        self.main.batch.reset();
        self.main.menu = None;
        self.main.pressed = None;
        self.hide_window(index);
        self.tabs.parked.retain(|_, pane| {
            pane.batch.reset();
            pane.menu = None;
            pane.pressed = None;
            pane.selected != index
        });
        for pane in self.windows.values_mut().chain(self.tabs.parked.values_mut()) {
            if pane.selected > index {
                pane.selected -= 1;
            }
        }
        self.files.removed(index);
        self.book.notes.remove(index);
        self.documents.remove(index);
    }

    fn insert_blank(&mut self, sheet: bool) {
        for pane in self.windows.values_mut().chain(self.tabs.parked.values_mut()) {
            pane.batch.shifted();
            pane.menu = None;
            pane.pressed = None;
            pane.selected += 1;
        }
        self.files.front(None);
        self.book.notes.insert(0, blank(sheet));
        self.documents.insert(0, OnceCell::new());
    }

    fn prepend_committed_note(&mut self, note: Note) -> Task<Message> {
        let replace_only_draft = self.book.notes.len() == 1
            && self.book.notes[0].modified == 0
            && self.windows.is_empty();
        if replace_only_draft {
            self.remove_note(0);
            self.files.front(None);
            self.book.notes.insert(0, note);
            self.documents.insert(0, OnceCell::new());
            return self.select(0);
        }
        self.main.selected += 1;
        for pane in self.windows.values_mut().chain(self.tabs.parked.values_mut()) {
            pane.batch.shifted();
            pane.menu = None;
            pane.pressed = None;
            pane.selected += 1;
        }
        self.main.batch.shifted();
        if let Some((index, _)) = &mut self.main.menu {
            *index += 1;
        }
        if let Some(index) = &mut self.main.pressed {
            *index += 1;
        }
        self.files.front(None);
        self.book.notes.insert(0, note);
        self.documents.insert(0, OnceCell::new());
        Task::none()
    }

    fn start_note(&mut self, sheet: bool) {
        self.main.batch.reset();
        self.main.archive = false;
        self.main.trash = false;
        self.main.menu = None;
        self.main.pressed = None;
        self.main.query.clear();
        let draft =
            self.book.notes.iter().enumerate().find_map(|(i, note)| {
                (note.modified == 0
                    && self.window_id(i).is_none()
                    && !self.tabs.parked.values().any(|pane| pane.selected == i))
                    .then_some(i)
            });
        if let Some(pos) = draft {
            self.remove_note(pos);
        }
        self.insert_blank(sheet);
    }

    fn select(&mut self, index: usize) -> Task<Message> {
        self.main.show_list = false;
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
        let mut structure = None;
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
                pane.toolbar.close();
                pane.preview = !pane.preview;
                return if pane.preview {
                    Task::none()
                } else {
                    operation::focus(pane.id("memo-body"))
                };
            }
            Action::ToggleList(compact) => {
                pane.batch.reset();
                if compact {
                    pane.show_list = !pane.show_list;
                } else {
                    pane.collapsed = !pane.collapsed;
                }
                return Task::none();
            }
            Action::Search(value) => {
                pane.batch.reset();
                pane.query = value;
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
                use markdown::Command;
                if let Command::Menu(markdown::Menu::Context(point)) = command {
                    let cursor = pane.editor.cursor();
                    if cursor.selection.is_some_and(|end| end != cursor.position) {
                        pane.toolbar.selection_anchor = Some(point);
                        pane.toolbar.menu = markdown::Menu::SelectionContext;
                        return Task::none();
                    }
                }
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
                pane.toolbar.replace(&mut pane.editor, body);
                pane.editor.move_to(cursor);
            }
            Action::Edit(action) if !pane.preview => {
                let Body::Text(body) = &mut note.body else { return Task::none() };
                let changed = action.is_edit();
                pane.toolbar.edit(&mut pane.editor, action);
                if !changed {
                    return Task::none();
                }
                *body = pane.editor.text();
            }
            action => {
                let Body::Sheet(sheet) = &mut note.body else { return Task::none() };
                match action {
                    Action::HoverColumn(col) => {
                        pane.table.hovered_column = col;
                        return Task::none();
                    }
                    Action::OpenCells(key, point) => {
                        if key / Sheet::MAX_COLUMNS >= sheet.rows
                            || key % Sheet::MAX_COLUMNS >= sheet.columns
                        {
                            return Task::none();
                        }
                        if !pane.table.keys_to_fill(sheet, pane.cell).contains(&key) {
                            pane.cell = key;
                            pane.table.range_end = None;
                            pane.table.editing_row = None;
                        }
                        pane.table.context = Some((point, CellMenu::Main));
                        return Task::none();
                    }
                    Action::CellMenu(menu) => {
                        pane.table.context =
                            pane.table.context.and_then(|(point, _)| menu.map(|m| (point, m)));
                        return Task::none();
                    }
                    Action::InsertCount(count) => {
                        let limit =
                            (Sheet::MAX_ROWS - sheet.rows).max(Sheet::MAX_COLUMNS - sheet.columns);
                        if (1..=limit).contains(&count) && self.insert_count() != count {
                            self.insert_count = count;
                            self.insert_count_dirty = true;
                        }
                        return Task::none();
                    }
                    _ => pane.table.context = None,
                }
                let action = match action {
                    Action::ColorHex(value) => {
                        let Some(Panel::Color { hex, text }) = &mut pane.table.panel else {
                            return Task::none();
                        };
                        *hex = value;
                        let Some(color) = table::rgb(hex) else {
                            return Task::none();
                        };
                        if *text {
                            Action::TextColor(Some(color))
                        } else {
                            Action::Fill(Fill::Custom(color))
                        }
                    }
                    Action::ShowTypes(col) if col < sheet.columns => {
                        pane.table.panel = Some(Panel::Types(col));
                        return Task::none();
                    }
                    Action::Checkbox(col, labels) if col < sheet.columns => {
                        pane.table.panel = Some(Panel::Checkbox(col, labels));
                        return Task::none();
                    }
                    Action::CheckboxLabel(checked, label) => {
                        if let Some(Panel::Checkbox(_, labels)) = &mut pane.table.panel {
                            if checked {
                                labels.checked = label;
                            } else {
                                labels.unchecked = label;
                            }
                        }
                        return Task::none();
                    }
                    Action::Options(col, multiple, options) if col < sheet.columns => {
                        pane.table.panel = Some(Panel::Options { col, multiple, options });
                        return Task::none();
                    }
                    Action::OptionLabel(i, label) => {
                        if let Some(Panel::Options { options, .. }) = &mut pane.table.panel
                            && let Some(item) = options.get_mut(i)
                        {
                            item.0 = label;
                        }
                        return Task::none();
                    }
                    Action::ToggleChoice(label) => {
                        if let Some(Panel::MultiPicker(selected)) = &mut pane.table.panel
                            && let ColumnType::MultiChoice(options) = sheet.cell_type(pane.cell)
                            && options.iter().any(|(item, _)| item == &label)
                        {
                            if !selected.remove(&label) {
                                selected.insert(label);
                            }
                        }
                        return Task::none();
                    }
                    Action::ManualInput => {
                        pane.table.panel = None;
                        if matches!(
                            sheet.cell_type(pane.cell),
                            ColumnType::Choice(_) | ColumnType::MultiChoice(_)
                        ) {
                            return Task::none();
                        }
                        return operation::focus(pane.id(CELL_INPUT))
                            .chain(operation::select_all(pane.id(CELL_INPUT)));
                    }
                    Action::Picker(date, month) => {
                        pane.table.panel = Some(Panel::Picker(date, month));
                        return Task::none();
                    }
                    Action::PickCell(key)
                        if key / Sheet::MAX_COLUMNS < sheet.rows
                            && key % Sheet::MAX_COLUMNS < sheet.columns =>
                    {
                        use chrono::Datelike;
                        let kind = sheet.cell_type(key);
                        let value = raw(sheet, key);
                        pane.cell = key;
                        pane.table.range_end = None;
                        pane.table.editing_row = None;
                        match kind {
                            ColumnType::Checkbox(labels) => {
                                let i18n = desktop_i18n::I18n::new(pane.table.locale);
                                let Some(checked) = table::checked(labels, value, i18n) else {
                                    return operation::focus(pane.id(CELL_INPUT));
                                };
                                Action::CellValue(if checked { "FALSE" } else { "TRUE" }.into())
                            }
                            ColumnType::MultiChoice(options) => {
                                pane.table.panel = Some(Panel::MultiPicker(
                                    table::selected_multi_choice(options, value),
                                ));
                                return Task::none();
                            }
                            _ => {
                                let date = table::temporal(kind, value)
                                    .unwrap_or_else(|| chrono::Local::now().naive_local());
                                pane.table.panel =
                                    Some(Panel::Picker(date, date.date().with_day(1).unwrap()));
                                return Task::none();
                            }
                        }
                    }
                    action => action,
                };
                let move_to_bar = !matches!(sheet.cell_type(pane.cell), ColumnType::Text)
                    && matches!(&action, Action::CellValue(value) if value.starts_with('='));
                match action {
                    Action::SetType(col, kind) if col < sheet.columns && kind.valid() => {
                        pane.table.panel = None;
                        if kind == ColumnType::Auto {
                            sheet.column_types.remove(&col);
                        } else {
                            sheet.column_types.insert(col, kind);
                        }
                        pane.table.results.clear();
                        scroll = pane.recalculate(sheet);
                    }
                    Action::Recalculate => return pane.recalculate(sheet),
                    Action::Sort(sort) => {
                        if sort.is_some_and(|(col, _)| !pane.table.can_sort_column(sheet, col)) {
                            return Task::none();
                        }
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
                    Action::ShowFilter(None) => {
                        pane.table.panel = Some(Panel::FilterRules(FilterDraft::new(&sheet.filter_rules)));
                        return Task::none();
                    }
                    Action::ShowFilter(column @ Some(_)) => {
                        let filter = pane.table.filters.get(&column).cloned().unwrap_or_default();
                        pane.table.panel = Some(Panel::Filter(column, filter));
                        return Task::none();
                    }
                    Action::AddFilterRule
                    | Action::SelectFilterRule(_)
                    | Action::RemoveFilterRule
                    | Action::FilterRuleColumn(_)
                    | Action::SelectFilterPreset(_)
                    | Action::FilterPresetName(_) => {
                        let Some(Panel::FilterRules(draft)) = &mut pane.table.panel else {
                            return Task::none();
                        };
                        match action {
                            Action::AddFilterRule => {
                                draft.selected = draft.rules.len();
                                draft.rules.push(FilterRule::default());
                            }
                            Action::SelectFilterRule(index) if index < draft.rules.len() => {
                                draft.selected = index;
                            }
                            Action::RemoveFilterRule if !draft.rules.is_empty() => {
                                draft.rules.remove(draft.selected);
                                draft.selected = draft.selected.min(draft.rules.len().saturating_sub(1));
                            }
                            Action::FilterRuleColumn(column)
                                if column.is_none_or(|col| col < sheet.columns) =>
                            {
                                if let Some(rule) = draft.rules.get_mut(draft.selected)
                                    && rule.column != column
                                {
                                    rule.column = column;
                                    rule.filter.values.clear();
                                }
                            }
                            Action::SelectFilterPreset(Some(index)) => {
                                if let Some(preset) = sheet.filter_presets.get(index) {
                                    *draft = FilterDraft::new(&preset.rules);
                                    draft.preset = Some(index);
                                    draft.name = preset.name.clone();
                                }
                            }
                            Action::SelectFilterPreset(None) => {
                                draft.preset = None;
                                draft.name.clear();
                            }
                            Action::FilterPresetName(name) => draft.name = name,
                            _ => {}
                        }
                        return Task::none();
                    }
                    Action::SetFilterCondition(condition) => {
                        if let Some(filter) = pane.table.panel.as_mut().and_then(Panel::filter_mut)
                            && filter.condition != condition
                        {
                            filter.condition = condition;
                            filter.values.clear();
                        }
                        return Task::none();
                    }
                    Action::FilterQuery(value) => {
                        if let Some(filter) = pane.table.panel.as_mut().and_then(Panel::filter_mut) {
                            filter.query = value;
                            filter.values.clear();
                        }
                        return Task::none();
                    }
                    Action::ToggleValue(value) => {
                        if let Some(filter) = pane.table.panel.as_mut().and_then(Panel::filter_mut) {
                            if !filter.values.remove(&value) {
                                filter.values.insert(value);
                            }
                        }
                        return Task::none();
                    }
                    Action::ApplyFilter | Action::SaveFilterPreset => {
                        match &pane.table.panel {
                            Some(Panel::Filter(column, filter)) if matches!(action, Action::ApplyFilter) => {
                                return pane.filter(sheet, *column, filter.clone());
                            }
                            Some(Panel::FilterRules(draft)) => {
                                let rules: Vec<_> = draft.rules.iter()
                                    .filter(|rule| !rule.filter.empty())
                                    .cloned()
                                    .collect();
                                if matches!(action, Action::SaveFilterPreset) {
                                    if !draft.can_save(sheet) {
                                        return Task::none();
                                    }
                                    let preset = FilterPreset {
                                        name: draft.name.trim().to_owned(),
                                        rules: rules.clone(),
                                    };
                                    if let Some(index) = draft.preset {
                                        sheet.filter_presets[index] = preset;
                                    } else {
                                        sheet.filter_presets.push(preset);
                                    }
                                } else if sheet.filter_rules == rules {
                                    return pane.finish_filter(sheet, None);
                                }
                                sheet.filter_rules = rules;
                                scroll = pane.finish_filter(sheet, None);
                            }
                            _ => return Task::none(),
                        }
                    }
                    Action::ClearFilters => {
                        pane.table.filters.clear();
                        if sheet.filter_rules.is_empty() {
                            return pane.finish_filter(sheet, None);
                        }
                        sheet.filter_rules.clear();
                        scroll = pane.finish_filter(sheet, None);
                    }
                    Action::ClosePanel => {
                        pane.table.panel = None;
                        return Task::none();
                    }
                    Action::ShowColor(ref hex) | Action::ShowTextColor(ref hex) => {
                        pane.table.panel = Some(Panel::Color {
                            hex: hex.clone(),
                            text: matches!(action, Action::ShowTextColor(_)),
                        });
                        return Task::none();
                    }
                    Action::Fill(_)
                    | Action::TextColor(_)
                    | Action::Bold
                    | Action::Italic
                    | Action::Align(_) => {
                        if matches!(action, Action::Fill(Fill::None) | Action::TextColor(None)) {
                            pane.table.panel = None;
                        }
                        let active = sheet.cells.get(&pane.cell);
                        let bold = !active.is_some_and(|cell| cell.bold);
                        let italic = !active.is_some_and(|cell| cell.italic);
                        for key in pane.table.keys_to_fill(sheet, pane.cell) {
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
                    Action::ClearCells | Action::CutCells => {
                        let cut = matches!(action, Action::CutCells)
                            .then(|| pane.table.copy_source(sheet, pane.cell));
                        let mut changed = false;
                        for key in pane.table.keys_to_fill(sheet, pane.cell) {
                            if let Some(cell) = sheet.cells.get_mut(&key) {
                                changed |= !cell.value.is_empty();
                                cell.value.clear();
                                if *cell == Cell::default() {
                                    sheet.cells.remove(&key);
                                }
                            }
                        }
                        let write = cut.map_or_else(Task::none, iced::clipboard::write);
                        if !changed {
                            return write;
                        }
                        pane.table.results.clear();
                        scroll = Task::batch([write, pane.recalculate(sheet)]);
                    }
                    Action::Structure(edit) => {
                        let rows = pane.table.rows(sheet);
                        let selected = pane.table.selected_rows(&rows, pane.cell);
                        let columns = pane.table.selection(pane.cell).columns;
                        let Some(cell) = sheet.edit_range(edit, &rows, selected, columns.clone())
                        else {
                            return Task::none();
                        };
                        structure = Some((edit, columns));
                        pane.cell = cell;
                        pane.table.range_end = None;
                        pane.table.editing_row = None;
                        pane.table.results.clear();
                        scroll = pane.recalculate(sheet);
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
                        if matches!(
                            sheet.cell_type(key),
                            ColumnType::Choice(_) | ColumnType::MultiChoice(_)
                        ) {
                            return Task::none();
                        }
                        let input = if (!matches!(sheet.cell_type(key), ColumnType::Text)
                            && raw(sheet, key).starts_with('='))
                            || pane.table.results.contains_key(&key)
                        {
                            FORMULA
                        } else {
                            CELL_INPUT
                        };
                        return operation::focus(pane.id(input))
                            .chain(operation::select_all(pane.id(input)));
                    }
                    Action::ResizeColumn(c, w)
                        if c < sheet.columns && Sheet::WIDTHS.contains(&w) =>
                    {
                        sheet.column_widths.insert(c, w);
                    }
                    Action::ResizeRow(r, h) if r < sheet.rows && Sheet::HEIGHTS.contains(&h) => {
                        sheet.row_heights.insert(r, h);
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
                        let value = match sheet.cell_type(pane.cell) {
                            ColumnType::Choice(options)
                                if !value.is_empty()
                                    && !options.iter().any(|(label, _)| label == &value) =>
                            {
                                return Task::none();
                            }
                            ColumnType::MultiChoice(options) => {
                                let Some(normalized) =
                                    table::normalize_multi_choice(options, &value)
                                else {
                                    return Task::none();
                                };
                                normalized
                            }
                            _ => value,
                        };
                        pane.table.panel = None;
                        pane.table.range_end = None;
                        let cell = sheet.cells.entry(pane.cell).or_default();
                        cell.value = value;
                        if *cell == Cell::default() {
                            sheet.cells.remove(&pane.cell);
                        }
                        if pane.table.has_filters(sheet) {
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
        if let Some((edit, columns)) = structure {
            for editor in std::iter::once(&mut self.main).chain(self.windows.values_mut()).chain(self.tabs.parked.values_mut()) {
                if editor.selected == position {
                    editor.table.after_structure(edit, columns.clone());
                }
            }
        }
        Task::batch([scroll, self.commit(position, target)])
    }

    fn commit(&mut self, position: usize, source: Option<window::Id>) -> Task<Message> {
        self.main.batch.reset();
        let index = self.book.notes[..position].iter().filter(|n| n.modified != 0).count();
        let draft = self.book.notes[position].modified == 0;
        let sync = self.sync_editors(position, source);
        self.documents[position].take();
        self.book.notes[position].modified = chrono::Utc::now().timestamp_millis();
        if position != 0 {
            self.main.menu = None;
            self.main.pressed = None;
            self.files.front(Some(position));
            self.book.notes[..=position].rotate_right(1);
            self.documents[..=position].rotate_right(1);
            for pane in std::iter::once(&mut self.main).chain(self.windows.values_mut()).chain(self.tabs.parked.values_mut()) {
                pane.batch.reset();
                pane.menu = None;
                pane.pressed = None;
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

#[cfg(not(target_arch = "wasm32"))]
pub(super) fn replace_image(
    state: &mut State,
    target: u64,
    old: &gateway_desktop_settings::note_files::Attachment,
    replacement: gateway_desktop_settings::note_files::Attachment,
) -> Option<Task<Message>> {
    if state.scope.as_ref() != Some(&preferences_scope(&gateway_client_endpoint()))
        || state.status == Status::Conflict
    {
        return None;
    }
    let (link, new_link) = note_files::remap_image_link(&old.id, &replacement.id);
    let index = state.files.replace_image(&mut state.book.notes, target, old, replacement)?;
    if let Body::Text(source) = &mut state.book.notes[index].body {
        *source = source.replace(&link, &new_link);
        for pane in std::iter::once(&mut state.main)
            .chain(state.windows.values_mut())
            .chain(state.tabs.parked.values_mut())
            .filter(|pane| pane.selected == index)
        {
            note_files::remap_image_in_editor(
                Some(&mut pane.editor), &mut pane.toolbar, &link, &new_link,
            );
        }
    }
    Some(state.commit(index, None))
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
    let reload_visible = visible || (matches!(&action, Action::QuickAdded(..)) && visible_ids(app).next().is_some());
    let locale = app.general_settings.desktop_locale;
    let i18n = desktop_i18n::I18n::new(locale);
    #[cfg(not(target_arch = "wasm32"))]
    let preview_open = app.chat_image_preview.is_open();
    let state = &mut app.resource_tabs.memos;
    state.main.table.locale = locale;
    for pane in state.windows.values_mut() {
        pane.table.locale = locale;
    }
    // A delayed sheet calculation belongs to its original editor, even after
    // another tab has become the keyboard target.
    let revision = match &action {
        Action::Calculate(revision) | Action::Calculated(revision, _) => Some(*revision),
        _ => None,
    };
    let pane = match target {
        Some(id) => {
            let Some(pane) = state.windows.get_mut(&id) else { return Task::none() };
            pane
        }
        None if revision.is_some_and(|rev| rev != state.main.table.revision) => {
            let Some(editor) = state.tabs.parked.values_mut().find(|e| Some(e.table.revision) == revision)
            else { return Task::none() };
            editor
        }
        None => &mut state.main,
    };
    match action {
        Action::Files(action) => {
            #[cfg(not(target_arch = "wasm32"))]
            if preview_open && matches!(&action, note_files::Action::Open(_, _, true, _)) {
                return Task::none();
            }
            if matches!(action, note_files::Action::Paste(..)) {
                pane.toolbar.close();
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
                    let before = selected.then(|| pane.toolbar.history.snapshot(&pane.editor));
                    result.apply(source, selected.then_some(&mut pane.editor));
                    if let Some(before) = before {
                        pane.toolbar.history.record(before, &pane.editor);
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
            #[cfg(not(target_arch = "wasm32"))]
            if let Some(event) = result.preview {
                tasks.push(crate::app::chat_image_preview::update(app, event));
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
            state.main.batch.reset();
            state.tabs.parked.clear();
            state.book = book;
            state.status = Status::Ready;
            state.main.query.clear();
            state.main.menu = None;
            state.main.pressed = None;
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
        Action::QuickAdded(scope, result) => {
            if target.is_some() {
                return Task::none();
            }
            match result {
                Ok(created) => {
                    let mut sync_task = Task::none();
                    if state.scope.as_ref() == Some(&scope) {
                        if state.status == Status::Ready
                            && state.edits.is_empty()
                            && state.book.revision + 1 == created.revision
                        {
                            state.book.revision = created.revision;
                            sync_task = state.prepend_committed_note(created.note);
                        } else if state.status == Status::Loading {
                            sync_task = state.load();
                        } else if matches!(state.status, Status::Ready | Status::LoadFailed)
                            && state.edits.is_empty()
                        {
                            if reload_visible {
                                sync_task = state.load();
                            } else if state.windows.is_empty() && !state.files.busy() {
                                state.reset();
                            }
                        }
                    }
                    Task::batch([
                        sync_task,
                        app.show_localized_toast(ToastKind::Success, "已添加到备忘录", Vec::new()),
                    ])
                }
                Err(()) => app.show_localized_toast(ToastKind::Error, "备忘录保存失败", Vec::new()),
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
            let owner = state.tabs.owner;
            Task::perform(markdown::pick_file(), move |result| {
                send(Action::Imported(generation, owner, result))
            })
        }
        #[cfg(not(target_arch = "wasm32"))]
        Action::Imported(generation, owner, result) => {
            if target.is_some() || state.importing != Some(generation) {
                return Task::none();
            }
            state.importing = None;
            match result {
                Ok(Some(text)) => {
                    if !state.tabs.swap_for_import(&mut state.main, owner) {
                        return Task::none();
                    }
                    state.start_note(false);
                    state.book.notes[0].body = Body::Text(text);
                    let select = if visible && state.tabs.owner == owner {
                        state.select(0)
                    } else {
                        state.main.select(0, &state.book.notes[0])
                    };
                    let save = state.commit(0, None);
                    state.tabs.swap_for_import(&mut state.main, owner);
                    Task::batch([select, save])
                }
                Ok(None) => Task::none(),
                Err(()) => {
                    app.show_localized_toast(ToastKind::Error, "备忘录导入失败，请重试", Vec::new())
                }
            }
        }
        Action::CopyCells
        | Action::AddCellsToNote(_)
        | Action::CopySource
        | Action::ReadCells(_)
        | Action::ClipboardCells(..)
        | Action::PasteCells(_) => {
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
            pane.table.context = None;
            let (text, transpose) = match action {
                Action::AddCellsToNote(destination) => {
                    return Task::done(super::add_note(destination, pane.table.copy_cells(sheet, pane.cell)));
                }
                Action::CopyCells => {
                    return iced::clipboard::write(pane.table.copy_cells(sheet, pane.cell));
                }
                Action::CopySource => {
                    return iced::clipboard::write(pane.table.copy_source(sheet, pane.cell));
                }
                Action::ReadCells(transpose) => {
                    let (index, revision, cell, end) =
                        (pane.selected, pane.table.revision, pane.cell, pane.table.range_end);
                    return iced::clipboard::read().and_then(move |text| {
                        Task::done(windows::send_to(
                            target,
                            Action::ClipboardCells(index, revision, cell, end, transpose, text),
                        ))
                    });
                }
                Action::ClipboardCells(index, revision, cell, end, transpose, text)
                    if (index, revision, cell, end)
                        == (
                            pane.selected,
                            pane.table.revision,
                            pane.cell,
                            pane.table.range_end,
                        ) =>
                {
                    (text, transpose)
                }
                Action::PasteCells(text) => (text, false),
                _ => return Task::none(),
            };
            let result = if transpose {
                pane.table.paste_transposed(sheet, &mut pane.cell, &text)
            } else {
                pane.table.paste_cells(sheet, &mut pane.cell, &text)
            };
            if let Err(error) = result {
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
