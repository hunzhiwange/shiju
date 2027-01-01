use std::collections::{HashSet, VecDeque};
use std::path::Path;
use std::time::Duration;

use super::{Tab, Workbench, message, open_tab, update_git};
use crate::app::message::{GitMessage, PreviewMessage};
use crate::app::{App, Message, PreviewAutoSaveMode};
use desktop_editor::components::editor::Editor;
use desktop_editor::components::markdown_editor::{
    PreviewDocument, is_markdown_extension, parse_preview,
};
use desktop_editor::components::preview_panel::view::{
    Message as EditorTool, options::EditorPopover,
};
use desktop_editor::preview::message::TabFileAction;
use desktop_file_tree::ProjectMessage;
use desktop_file_tree::model::{FileTreeNode, build_file_tree_model_from_dto};
use desktop_workspace::interaction::InteractionState;
use desktop_workspace::project_message::find::{FindMessage, FindState, handle as handle_find};
use iced::{Point, Task};
use vw_api_file::file::{FileNodeDto, FileNodeKind};

#[path = "file_actions.rs"]
mod actions;
pub(crate) use actions::add_to_chat;
#[cfg(test)]
#[path = "autosave_tests.rs"]
mod autosave_tests;

#[derive(Clone)]
pub(crate) enum Event {
    Tree(ProjectMessage),
    MutationReady(actions::Mutation, actions::MutationResult),
    ConfirmDelete(bool),
    FolderReady(u64, String, Result<Vec<FileNodeDto>, String>),
    FilterIndexReady(u64, Result<FileTreeNode, String>),
    RemoteChangesReady(Result<Vec<String>, String>),
    Opened(u64, Result<LoadedPreview, String>),
    Editor(u64, iced_code_editor::Message),
    EditorTool(u64, EditorTool),
    ToggleMarkdownTask(u64, desktop_editor::components::markdown_editor::TaskToggle),
    PickFile,
    FindFiles(String),
    FilesFound(String, Result<Vec<String>, String>),
    SelectPreview(u64),
    ShowPreviewMenu(u64, Point),
    MovePreview { id: u64, to: usize },
    DismissPreviewMenu,
    PreviewFileAction(u64, TabFileAction),
    ClosePreviews(PreviewGroup),
    ClosePreview(u64),
    ConfirmClosePreview(bool),
    RefreshTick,
    SearchReady(Box<desktop_workspace::project_message::tasks::SearchCompletion>),
    ReplaceFinished(ProjectMessage, Vec<u64>),
}

#[derive(Clone)]
pub(crate) enum PreviewGroup {
    LeftOf(u64),
    RightOf(u64),
    All,
}

#[derive(Default)]
pub(super) struct State {
    pub(super) inactive_tabs: std::collections::HashMap<Tab, super::tabs::Content>,
    pub(super) root: Option<String>,
    pub(super) tree: FileTreeNode,
    pub(super) expanded: HashSet<String>,
    collapsed_change_dirs: HashSet<String>,
    pub(super) interaction: InteractionState,
    pub(super) find: FindState,
    pub(super) previews: Vec<Preview>,
    pub(super) active_preview_id: Option<u64>,
    pub(super) editor_popover: Option<EditorPopover>,
    pub(super) preview_menu: Option<(u64, Point)>,
    reveal_path: Option<String>,
    pub(super) closing_preview_id: Option<u64>,
    pending_preview_closes: VecDeque<u64>,
    pub(super) refresh_frame: usize,
    pub(super) changes_refreshing: bool,
    pub(super) files_refreshing: bool,
    pub(super) changes_refresh_pending: bool,
    pub(super) diff_refresh_pending: bool,
    pub(super) show_all_files: bool,
    pub(super) file_filter: String,
    picker_results: Vec<String>,
    loaded: HashSet<String>,
    loading: HashSet<String>,
    listing_generation: u64,
    filter_index: Option<FileTreeNode>,
    filter_index_loading: bool,
}

pub(super) struct Preview {
    pub(super) id: u64,
    pub(super) title: String,
    pub(super) content: Option<Result<PreviewContent, String>>,
    pub(super) location: Option<(usize, usize)>,
    source: PreviewSource,
    request: u64,
}

#[derive(Clone)]
pub(crate) enum LoadedPreview {
    Text(String, bool),
    Image(iced::widget::image::Handle),
}

pub(super) enum PreviewContent {
    Image(iced::widget::image::Handle),
    Editor(Document),
    ReadOnly {
        text: String,
        truncated: bool,
        markdown: bool,
        markdown_preview: Option<PreviewDocument>,
    },
}

impl PreviewContent {
    fn read_only(path: &str, text: String, truncated: bool) -> Self {
        let markdown = Path::new(path)
            .extension()
            .and_then(|extension| extension.to_str())
            .is_some_and(is_markdown_extension);
        Self::ReadOnly { text, truncated, markdown, markdown_preview: None }
    }

    pub(super) fn markdown_preview_mode(&self) -> Option<bool> {
        match self {
            Self::Image(_) => None,
            Self::Editor(document) => document
                .editor
                .supports_markdown_preview()
                .then(|| document.editor.markdown_preview().is_some()),
            Self::ReadOnly { markdown, markdown_preview, .. } => {
                markdown.then(|| markdown_preview.is_some())
            }
        }
    }

    pub(super) fn markdown_preview(&self) -> Option<(&str, &PreviewDocument)> {
        match self {
            Self::Image(_) => None,
            Self::Editor(document) => document.editor.markdown_preview(),
            Self::ReadOnly { text, markdown_preview, .. } => {
                markdown_preview.as_ref().map(|document| (text.as_str(), document))
            }
        }
    }

    fn toggle_markdown_preview(&mut self) {
        match self {
            Self::Editor(document) => document.editor.toggle_markdown_preview(),
            Self::ReadOnly { text, markdown: true, markdown_preview, .. } => {
                if markdown_preview.take().is_none() {
                    *markdown_preview = Some(parse_preview(text));
                }
            }
            Self::Image(_) | Self::ReadOnly { .. } => {}
        }
    }
}

pub(super) struct Document {
    pub(super) editor: Editor,
    saved_content: String,
    pub(super) dirty: bool,
    auto_save_revision: u64,
    saving: Option<SaveKind>,
    pending_save: Option<SaveKind>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SaveKind {
    Manual,
    Automatic,
}

#[derive(PartialEq, Eq)]
enum PreviewSource {
    File(String),
    Snapshot(String),
}

impl Preview {
    pub(super) fn path(&self) -> Option<&str> {
        match &self.source {
            PreviewSource::File(path) => Some(path.as_str()),
            PreviewSource::Snapshot(_) => None,
        }
    }

    pub(super) fn editor(&self) -> Option<&Document> {
        match self.content.as_ref()? {
            Ok(PreviewContent::Editor(document)) => Some(document),
            _ => None,
        }
    }

    pub(super) fn document(&mut self) -> Option<&mut Document> {
        match self.content.as_mut()? {
            Ok(PreviewContent::Editor(document)) => Some(document),
            _ => None,
        }
    }

    pub(super) fn has_unsaved(&self) -> bool {
        self.editor().is_some_and(|document| document.saving.is_some() || document.dirty)
    }
}

pub(super) const PREVIEW_SCROLL_ID: &str = "git-workbench-preview";

impl State {
    pub(super) fn displayed_tree(&self) -> &FileTreeNode {
        self.tree_for_filter(self.show_all_files, &self.file_filter)
    }

    pub(super) fn tree_for_filter(&self, all_files: bool, filter: &str) -> &FileTreeNode {
        if all_files && !filter.trim().is_empty() {
            return self.filter_index.as_ref().unwrap_or(&self.tree);
        }
        &self.tree
    }

    pub(super) fn visible_paths(&self, root: &str) -> Vec<String> {
        if self.show_all_files && !self.file_filter.trim().is_empty() {
            return desktop_file_tree::selection::filtered_visible_paths(
                self.displayed_tree(),
                root,
                &self.file_filter,
            );
        }
        desktop_file_tree::selection::visible_paths(
            &self.tree,
            root,
            &self.expanded,
            self.interaction.collapsed_project_roots.contains(root),
        )
    }

    pub(super) fn active_preview(&self) -> Option<&Preview> {
        self.previews.iter().find(|tab| Some(tab.id) == self.active_preview_id)
    }

    pub(super) fn preview_for_tab(&self, tab: Tab) -> Option<&Preview> {
        self.inactive_tabs.get(&tab)
            .and_then(|view| view.preview)
            .and_then(|id| self.previews.iter().find(|preview| preview.id == id))
            .or_else(|| self.active_preview())
    }

    pub(super) fn has_unsaved(&self) -> bool {
        self.previews.iter().any(Preview::has_unsaved)
    }

    pub(super) fn dismiss_menus(&mut self) {
        self.editor_popover = None;
        self.preview_menu = None;
        self.reveal_path = None;
        self.interaction.close_menu();
        self.interaction.cancel_inline_edit();
        self.find.find_results_tab_menu_id = None;
        self.find.find_results_tab_menu_pos = None;
    }

    pub(super) fn park(&mut self) {
        self.dismiss_menus();
        self.filter_index = None;
        self.filter_index_loading = false;
        self.closing_preview_id = None;
        self.pending_preview_closes.clear();
        self.interaction.file_tree_pending_delete = None;

        if !self.loading.is_empty() {
            self.loaded.remove("");
            self.loading.clear();
        }
        self.changes_refreshing = false;
        self.files_refreshing = false;
        self.changes_refresh_pending = false;
        self.diff_refresh_pending = false;

        let searches: Vec<_> = self
            .find
            .find_results_tabs
            .iter()
            .filter(|tab| tab.running)
            .map(|tab| tab.id.clone())
            .collect();
        for id in searches {
            let _ = handle_find(
                &mut self.find,
                self.root.as_deref(),
                Vec::new(),
                FindMessage::FileTreeFindCancel(id),
            );
        }
    }

    fn select_preview(&mut self, id: u64) -> Task<Message> {
        if self.active_preview_id == Some(id) || !self.previews.iter().any(|tab| tab.id == id) {
            return Task::none();
        }
        self.active_preview_id = Some(id);
        self.editor_popover = None;
        Self::reset_preview_scroll()
    }

    fn close_preview(&mut self, id: u64) -> Task<Message> {
        let Some(index) = self.previews.iter().position(|tab| tab.id == id) else {
            return Task::none();
        };
        self.previews.remove(index);
        if self.active_preview_id != Some(id) {
            return Task::none();
        }
        self.active_preview_id =
            self.previews.get(index).or_else(|| self.previews.last()).map(|tab| tab.id);
        self.editor_popover = None;
        Self::reset_preview_scroll()
    }

    fn reset_preview_scroll() -> Task<Message> {
        iced::widget::operation::snap_to(
            PREVIEW_SCROLL_ID,
            iced::widget::scrollable::RelativeOffset::START,
        )
    }

    pub(super) fn refresh_change_dirs(&mut self, paths: &[String]) {
        let dirs = desktop_file_tree::tree_list::change_list_expand_keys(
            paths.iter().map(String::as_str),
        );
        self.expanded.extend(dirs.into_iter().filter(|dir| !self.collapsed_change_dirs.contains(dir)));
    }
}

impl Workbench {
    pub(crate) fn open_document_link(
        &mut self,
        link: &str,
        location: Option<(usize, usize)>,
    ) -> Option<Task<Message>> {
        let source = self.files.active_preview()?.path()?;
        let path = desktop_editor::preview::links::resolve_document_path(source, None, link)?;
        Some(open_file(self, path, location))
    }

    pub(crate) fn file_picker_message(&self) -> Option<Message> {
        (self.show_editor && !self.switching_branch && self.checkout_directory().is_some())
            .then(|| self.file_message(Event::PickFile))
    }

    fn matches_picker(&self, search: &desktop_search::State, query: &str) -> bool {
        search.file_target == Some(desktop_search::FileTarget::Checkout(self.epoch))
            && search.search_text.trim() == query
            && self.show_editor
            && !self.switching_branch
    }

    pub(crate) fn search_checkout_files(&mut self, query: &str) -> Task<Message> {
        self.files.picker_results.clear();
        let query = query.trim();
        if query.is_empty() {
            return Task::none();
        }
        crate::app::message::after(
            Duration::from_millis(150),
            self.file_message(Event::FindFiles(query.to_owned())),
        )
    }

    pub(crate) fn checkout_results(&self, epoch: u64) -> &[String] {
        if self.epoch == epoch { &self.files.picker_results } else { &[] }
    }

    pub(crate) fn open_checkout_result(&mut self, epoch: u64, path: String) -> Task<Message> {
        if !self.show_editor || !self.checkout_results(epoch).contains(&path) {
            return Task::none();
        }
        open_file(self, path, None)
    }

    pub(super) fn file_message(&self, event: Event) -> Message {
        message(super::Event::Files(self.epoch, event))
    }
}

fn continue_closing_previews(state: &mut Workbench, mode: PreviewAutoSaveMode) -> Task<Message> {
    if state.files.closing_preview_id.is_some() {
        return Task::none();
    }
    let mut tasks = Vec::new();
    while let Some(id) = state.files.pending_preview_closes.pop_front() {
        let document =
            state.files.previews.iter().find(|tab| tab.id == id).and_then(Preview::editor);
        if let Some(document) = document {
            if document.saving.is_some() {
                state.files.pending_preview_closes.push_front(id);
                break;
            }
            if document.dirty {
                if mode == PreviewAutoSaveMode::Off {
                    state.files.closing_preview_id = Some(id);
                } else {
                    state.files.pending_preview_closes.push_front(id);
                    tasks.push(save(state, id, SaveKind::Automatic, None));
                }
                break;
            }
        }
        tasks.push(state.files.close_preview(id));
    }
    Task::batch(tasks)
}

pub(super) fn update(app: &mut App, event: Event) -> Task<Message> {
    let mode = app.preview_state.preview_auto_save_mode;
    let state = &mut app.git_workbench;
    match event {
        Event::ReplaceFinished(event, reload) => {
            state.files.interaction.file_tree_operation_in_progress = false;
            return Task::batch([
                super::find::update(state, event),
                refresh_changes_after_edit(state),
                reload_after_replace(state, &reload),
            ]);
        }
        Event::Tree(event) => return tree_event(app, event),
        Event::MutationReady(mutation, result) => {
            let task = actions::complete(app, mutation, result);
            return Task::batch([
                task,
                resume_pending_saves(app),
                continue_closing_previews(&mut app.git_workbench, mode),
            ]);
        }
        Event::ConfirmDelete(confirm) => return actions::confirm_delete(app, confirm),
        Event::FolderReady(generation, path, result)
            if generation == state.files.listing_generation =>
        {
            state.files.loading.remove(&path);
            let manual_refresh =
                path.is_empty() && std::mem::take(&mut state.files.files_refreshing);
            let entries = match result {
                Ok(entries) => entries,
                Err(error) => {
                    if state.files.reveal_path.as_deref().is_some_and(|target| {
                        path.is_empty() || target.strip_prefix(&path).is_some_and(|rest| rest.starts_with('/'))
                    }) {
                        state.files.reveal_path = None;
                    }
                    return app.show_error_toast(error);
                }
            };
            let Some(root) = state.files.root.as_deref() else {
                return Task::none();
            };
            let folder = FileNodeDto {
                path: path.clone(),
                name: String::new(),
                kind: FileNodeKind::Directory,
                size_bytes: None,
                children: Some(entries),
            };
            let mut tree = build_file_tree_model_from_dto(root, &folder);
            if path.is_empty() {
                state.files.loaded.clear();
            }
            let (Some(node), Some(listing)) =
                (folder_mut(&mut state.files.tree, &path), folder_mut(&mut tree, &path))
            else {
                return Task::none();
            };
            // The listing contains only direct children. Keep their cached contents
            // visible while expanded folders fetch their own fresh listings.
            for (name, child) in &mut listing.children {
                if let Some(previous) = node.children.remove(name) {
                    *child = previous;
                }
            }
            *node = std::mem::take(listing);
            state.files.loaded.insert(path.clone());
            let open_folders = node
                .children
                .keys()
                .map(|name| if path.is_empty() { name.clone() } else { format!("{path}/{name}") })
                .filter(|child| state.files.expanded.contains(child))
                .collect::<Vec<_>>();
            let mut tasks: Vec<_> =
                open_folders.into_iter().map(|child| list_folder(state, child)).collect();
            tasks.push(advance_reveal(app));
            if manual_refresh {
                tasks.push(app.show_localized_toast(
                    crate::app::state::ToastKind::Success,
                    "文件树已刷新",
                    vec![],
                ));
            }
            return Task::batch(tasks);
        }
        Event::FilterIndexReady(generation, result) => {
            if generation == state.files.listing_generation {
                state.files.filter_index_loading = false;
                match result {
                    Ok(index) => state.files.filter_index = Some(index),
                    Err(error) => return app.show_error_toast(error),
                }
            }
        }
        Event::RemoteChangesReady(result) => {
            let manual_refresh = std::mem::take(&mut state.files.changes_refreshing);
            state.git.git_changed_files_loading = false;
            let refresh = if std::mem::take(&mut state.files.changes_refresh_pending) {
                refresh_remote_changes(state)
            } else {
                Task::none()
            };
            let feedback = match result {
                Ok(paths) => {
                    state.files.refresh_change_dirs(&paths);
                    state.git.git_changed_files = paths;
                    if manual_refresh {
                        app.show_localized_toast(
                            crate::app::state::ToastKind::Success,
                            "Git 更改已刷新",
                            vec![],
                        )
                    } else {
                        Task::none()
                    }
                }
                Err(error) if manual_refresh => app.show_error_toast(error),
                Err(_) => Task::none(),
            };
            return Task::batch([refresh, feedback]);
        }
        Event::Opened(request, result) => return finish_open(app, request, result),
        Event::Editor(id, iced_code_editor::Message::WriteRequested) => {
            return save(state, id, SaveKind::Manual, None);
        }
        Event::Editor(id, event) => return editor_update(app, id, event),
        Event::ToggleMarkdownTask(id, toggle) => {
            if state.show_editor && !state.switching_branch && state.files.active_preview_id == Some(id)
                && let Some(document) = state.files.previews.iter_mut()
                    .find(|tab| tab.id == id).and_then(Preview::document)
                && document.editor.toggle_markdown_task(toggle)
            {
                return track_edit(document, id, mode, None);
            }
        }
        Event::EditorTool(id, action) => return editor_tool(app, id, action),
        Event::PickFile if state.show_editor && !state.switching_branch => {
            state.files.preview_menu = None;
            state.files.editor_popover = None;
            let target = desktop_search::FileTarget::Checkout(state.epoch);
            return crate::app::message::search::update(
                app,
                crate::app::message::SearchMessage::OpenFiles(target),
            );
        }
        Event::FindFiles(query) => {
            if !state.matches_picker(&app.search, &query) {
                return Task::none();
            }
            let Some(root) = state.checkout_directory().map(str::to_owned) else {
                return Task::none();
            };
            let client = state.client();
            let epoch = state.epoch;
            return Task::perform(
                async move {
                    let result = async {
                        let files =
                            gateway_files::GatewayFilesClient::new(client?.transport().clone())
                                .file_find_in_directory(
                                    Some(&root),
                                    &query,
                                    Some(false),
                                    Some("file"),
                                    Some(8),
                                )
                                .await?;
                        serde_json::from_value(files).map_err(|error| error.to_string())
                    }
                    .await;
                    (query, result)
                },
                move |(query, result)| {
                    message(super::Event::Files(epoch, Event::FilesFound(query, result)))
                },
            );
        }
        Event::FilesFound(query, result) => {
            if state.matches_picker(&app.search, &query) {
                match result {
                    Ok(paths) => state.files.picker_results = paths,
                    Err(error) => return app.show_error_toast(error),
                }
            }
        }
        Event::SelectPreview(id) => {
            state.files.preview_menu = None;
            return state.files.select_preview(id);
        }
        Event::ShowPreviewMenu(id, position)
            if state.files.previews.iter().any(|tab| tab.id == id) =>
        {
            state.files.editor_popover = None;
            state.files.preview_menu = Some((id, position));
        }
        Event::DismissPreviewMenu => state.files.preview_menu = None,
        Event::MovePreview { id, to } => {
            state.files.preview_menu = None;
            let tabs = &mut state.files.previews;
            if to < tabs.len()
                && let Some(from) = tabs.iter().position(|tab| tab.id == id)
                && from != to
            {
                let tab = tabs.remove(from);
                tabs.insert(to, tab);
            }
        }
        Event::PreviewFileAction(id, action) => {
            state.files.preview_menu = None;
            let Some((root, path)) = state.checkout_directory().zip(
                state.files.previews.iter().find(|tab| tab.id == id).and_then(Preview::path),
            ) else {
                return Task::none();
            };
            return match action {
                TabFileAction::CopyPath => iced::clipboard::write(absolute_path(root, path)),
                TabFileAction::CopyRelativePath => iced::clipboard::write(path.to_owned()),
                TabFileAction::RevealInFileTree => {
                    let path = path.to_owned();
                    reveal_file(app, path)
                }
                TabFileAction::RevealInFinder => {
                    let path = absolute_path(root, path);
                    actions::reveal_path(state, path)
                }
                #[cfg(not(target_arch = "wasm32"))]
                TabFileAction::OpenInTerminal => {
                    let directory = Path::new(root).join(path);
                    let directory = directory.parent().unwrap_or(Path::new(root)).to_path_buf();
                    actions::open_terminal(app, directory)
                }
            };
        }
        Event::ClosePreviews(group) => {
            let files = &mut state.files;
            files.preview_menu = None;
            let tabs = &files.previews;
            let targets = match group {
                PreviewGroup::All => tabs.as_slice(),
                PreviewGroup::LeftOf(id) | PreviewGroup::RightOf(id) => {
                    let Some(index) = tabs.iter().position(|tab| tab.id == id) else {
                        return Task::none();
                    };
                    if matches!(group, PreviewGroup::LeftOf(_)) {
                        &tabs[..index]
                    } else {
                        &tabs[index + 1..]
                    }
                }
            };
            files.pending_preview_closes = targets.iter().map(|tab| tab.id).collect();
            return continue_closing_previews(state, mode);
        }
        Event::ClosePreview(id) => {
            state.files.preview_menu = None;
            state.files.pending_preview_closes = VecDeque::from([id]);
            return continue_closing_previews(state, mode);
        }
        Event::ConfirmClosePreview(discard) => {
            if let Some(id) = state.files.closing_preview_id.take()
                && discard
                && !state.files.previews.iter().any(|tab| {
                    tab.id == id && tab.editor().is_some_and(|document| document.saving.is_some())
                })
            {
                return Task::batch([
                    state.files.close_preview(id),
                    continue_closing_previews(state, mode),
                ]);
            }
            state.files.pending_preview_closes.clear();
        }
        Event::RefreshTick => {
            if state.files.files_refreshing || state.files.changes_refreshing {
                state.files.refresh_frame = state.files.refresh_frame.wrapping_add(1);
                return schedule_tick(state);
            }
        }
        Event::SearchReady(completion) => super::find::complete(state, *completion),
        Event::FolderReady(..) | Event::PickFile | Event::ShowPreviewMenu(..) => {}
    }
    Task::none()
}

fn tree_event(app: &mut App, event: ProjectMessage) -> Task<Message> {
    let state = &mut app.git_workbench;
    let Some(root) = state.files.root.clone() else {
        return Task::none();
    };
    if state.switching_branch {
        return Task::none();
    }
    match event {
        ProjectMessage::FileManagerFilterChanged(value) => {
            state.files.file_filter = value;
            load_filter_index(state)
        }
        ProjectMessage::FileManagerShowChanges(changes) => {
            if state.tab != Tab::Combined && changes != (state.tab == Tab::Changes) {
                return Task::none();
            }
            if changes {
                show_git_changes(state);
            } else {
                set_editor_visible(state, true);
            }
            select_tree_mode(state, !changes)
        }
        ProjectMessage::FileManagerRefreshFileTree if !state.files.files_refreshing => {
            let tick = begin_refresh(state);
            state.files.files_refreshing = true;
            Task::batch([refresh_tree(state), tick])
        }
        ProjectMessage::FileManagerRefreshChanges
            if !state.files.changes_refreshing && !state.git.git_changed_files_loading =>
        {
            if state.local() && state.repo.is_none() {
                return Task::none();
            }
            let tick = begin_refresh(state);
            state.files.changes_refreshing = true;
            if state.local() {
                let source = state.source();
                Task::batch([
                    Task::done(source.message(GitMessage::RefreshChangedFiles)),
                    Task::done(source.message(GitMessage::RefreshDiffFileMetas)),
                    tick,
                ])
            } else {
                Task::batch([refresh_remote_changes(state), tick])
            }
        }
        ProjectMessage::FileManagerRefreshFileTree | ProjectMessage::FileManagerRefreshChanges => {
            Task::none()
        }
        ProjectMessage::ToggleTreeDir(path) => {
            state.files.interaction.file_tree_create = None;
            state.files.reveal_path = None;
            toggle_directory(state, path)
        }
        ProjectMessage::FileTreeSelected { project_path, path, directory, modifiers } => {
            if root != project_path
                || (path != root
                    && (!state.files.show_all_files || state.files.file_filter.trim().is_empty())
                    && state.files.interaction.collapsed_project_roots.contains(&root))
            {
                return Task::none();
            }
            let command = modifiers.command();
            let shift = modifiers.shift();
            let visible = state.files.visible_paths(&root);
            state.files.interaction.file_tree_create = None;
            state.files.interaction.file_tree_selection.select(
                &root,
                path.clone(),
                command,
                shift,
                &visible,
            );
            state.files.reveal_path = None;
            if command || shift {
                return Task::none();
            }
            if path == root {
                state.files.interaction.toggle_project_root(&root);
                return Task::none();
            }
            let Some(relative) = relative_path(&root, &path) else {
                return Task::none();
            };
            if directory {
                toggle_directory(state, relative)
            } else {
                open_file(state, relative, None)
            }
        }
        ProjectMessage::OpenChangedFile(path) => {
            state.files.interaction.file_tree_create = None;
            if state.files.show_all_files {
                for dir in desktop_file_tree::tree_list::change_list_expand_keys([path.as_str()]) {
                    state.files.collapsed_change_dirs.remove(&dir);
                    state.files.expanded.insert(dir);
                }
                if state.tab == Tab::Files {
                    open_tab(app, Tab::Changes);
                    app.git_workbench.panel_hidden = false;
                }
                let tree = select_tree_mode(&mut app.git_workbench, false);
                return Task::batch([tree, open_changed(app, path)]);
            }
            open_changed(app, path)
        }
        ProjectMessage::FileTreeRightClicked(path, source, x, y) => {
            if relative_path(&root, &path)
                .is_some_and(|path| !path.is_empty() || source == "tree-root")
            {
                let visible = state.files.visible_paths(&root);
                state.files.interaction.right_click(
                    Some(&root),
                    path,
                    source,
                    Point::new(x, y),
                    &visible,
                );
            }
            Task::none()
        }
        ProjectMessage::FileTreeMenuClose => {
            state.files.interaction.close_menu();
            Task::none()
        }
        ProjectMessage::FileTreeAction(action) => actions::run(app, &root, action),
        ProjectMessage::FileTreeCreateChanged(value) => {
            state.files.interaction.change_create_name(&value);
            Task::none()
        }
        ProjectMessage::FileTreeCreateSave => actions::create(app, &root),
        ProjectMessage::FileTreeRenameChanged(value) => {
            state.files.interaction.file_tree_rename_value = value;
            Task::none()
        }
        ProjectMessage::FileTreeRenameSave => actions::rename(app, &root),
        event => super::find::update(state, event),
    }
}

fn open_changed(app: &mut App, path: String) -> Task<Message> {
    let state = &mut app.git_workbench;
    if state.repo.is_some() {
        show_git_changes(state);
        state.git.git_diff_scroll_offset_y = 0.0;
        return update_git(app, GitMessage::FocusFile(path));
    }
    open_file(state, path, None)
}

fn show_git_changes(state: &mut Workbench) {
    set_editor_visible(state, false);
    state.git.git_repository.history = false;
}

fn set_editor_visible(state: &mut Workbench, visible: bool) {
    state.show_editor = visible;
    state.files.editor_popover = None;
    state.files.preview_menu = None;
}

fn select_tree_mode(state: &mut Workbench, show_all_files: bool) -> Task<Message> {
    state.files.show_all_files = show_all_files;
    state.files.find.active_find_results_tab_id = None;
    state.files.dismiss_menus();
    ensure_tree(state)
}

pub(super) fn ensure_tree(state: &mut Workbench) -> Task<Message> {
    if !state.files.show_all_files || state.files.root.is_none() {
        return Task::none();
    }
    let index = load_filter_index(state);
    if !state.files.loaded.contains("") {
        Task::batch([list_folder(state, String::new()), index])
    } else {
        index
    }
}

fn reveal_file(app: &mut App, path: String) -> Task<Message> {
    if app.git_workbench.tab == Tab::Changes {
        open_tab(app, Tab::Files);
    }
    let state = &mut app.git_workbench;
    state.panel_hidden = false;
    let Some(root) = state.files.root.as_deref() else {
        return Task::none();
    };
    state.files.interaction.collapsed_project_roots.remove(root);
    state.files.expanded.extend(desktop_file_tree::reveal::ancestors(&path).map(str::to_owned));
    let show_tree = select_tree_mode(state, true);
    state.files.reveal_path = Some(path);
    Task::batch([show_tree, advance_reveal(app)])
}

fn advance_reveal(app: &mut App) -> Task<Message> {
    let visible = super::visible(app);
    let state = &mut app.git_workbench;
    let Some(path) = state.files.reveal_path.take() else {
        return Task::none();
    };
    let Some(root) = state.files.root.clone().filter(|_| {
        visible
            && state.files.show_all_files && state.files.find.active_find_results_tab_id.is_none()
    }) else {
        return Task::none();
    };
    let folder = std::iter::once("")
        .chain(desktop_file_tree::reveal::ancestors(&path))
        .find(|folder| !state.files.loaded.contains(*folder) || state.files.loading.contains(*folder))
        .map(str::to_owned);
    if let Some(folder) = folder {
        if folder_mut(&mut state.files.tree, &folder).is_some() {
            state.files.reveal_path = Some(path);
            return list_folder(state, folder);
        }
    } else {
        let target = absolute_path(&root, &path);
        let visible = state.files.visible_paths(&root);
        if state.files.interaction.select(&root, &target, false, false, &visible) {
            return desktop_file_tree::reveal::scroll_to_file(&root, &target).discard();
        }
    }
    app.show_localized_toast(crate::app::state::ToastKind::Error, "文件树中找不到此文件", vec![])
}

fn load_filter_index(state: &mut Workbench) -> Task<Message> {
    if !state.files.show_all_files || state.files.file_filter.trim().is_empty()
        || state.files.filter_index.is_some() || state.files.filter_index_loading
    {
        return Task::none();
    }
    let Some(root) = state.files.root.clone() else {
        return Task::none();
    };
    state.files.filter_index_loading = true;
    let client = state.client();
    let epoch = state.epoch;
    let generation = state.files.listing_generation;
    Task::perform(
        async move {
            let files = gateway_files::GatewayFilesClient::new(client?.transport().clone())
                .directory_file_paths(&root)
                .await?;
            Ok(desktop_file_tree::model::build_recursive_file_tree(&files))
        },
        move |result| {
            message(super::Event::Files(epoch, Event::FilterIndexReady(generation, result)))
        },
    )
}

pub(super) fn refresh_tree(state: &mut Workbench) -> Task<Message> {
    state.files.listing_generation = state.files.listing_generation.wrapping_add(1);
    state.files.loading.clear();
    state.files.filter_index = None;
    state.files.filter_index_loading = false;
    Task::batch([list_folder(state, String::new()), load_filter_index(state)])
}

pub(super) fn refresh_remote_changes(state: &mut Workbench) -> Task<Message> {
    let Some(directory) = state.files.root.clone() else {
        return Task::none();
    };
    if state.git.git_changed_files_loading {
        return Task::none();
    }
    state.git.git_changed_files_loading = true;
    let client = state.client();
    let epoch = state.epoch;
    Task::perform(
        async move {
            #[derive(serde::Deserialize)]
            struct Entry {
                path: String,
            }
            let status = gateway_files::GatewayFilesClient::new(client?.transport().clone())
                .file_status_in_directory(Some(&directory))
                .await?;
            let entries: Vec<Entry> =
                serde_json::from_value(status).map_err(|error| error.to_string())?;
            Ok(entries.into_iter().map(|entry| entry.path).collect())
        },
        move |result| message(super::Event::Files(epoch, Event::RemoteChangesReady(result))),
    )
}

pub(super) fn refresh_changes_after_edit(state: &mut Workbench) -> Task<Message> {
    let changes = if state.git.git_changed_files_loading {
        state.files.changes_refresh_pending = true;
        Task::none()
    } else if state.local() {
        Task::done(state.source().message(GitMessage::RefreshChangedFiles))
    } else {
        refresh_remote_changes(state)
    };
    let diff = if !state.local() {
        Task::none()
    } else if state.git.git_diff_file_metas_loading {
        state.files.diff_refresh_pending = true;
        Task::none()
    } else {
        Task::done(state.source().message(GitMessage::RefreshDiffFileMetas))
    };
    Task::batch([changes, diff])
}

fn begin_refresh(state: &Workbench) -> Task<Message> {
    if state.files.files_refreshing || state.files.changes_refreshing {
        Task::none()
    } else {
        schedule_tick(state)
    }
}

fn schedule_tick(state: &Workbench) -> Task<Message> {
    crate::app::message::after(
        std::time::Duration::from_millis(100),
        state.file_message(Event::RefreshTick),
    )
}

fn toggle_directory(state: &mut Workbench, path: String) -> Task<Message> {
    if state.files.expanded.remove(&path) {
        if path.starts_with("chg:") {
            state.files.collapsed_change_dirs.insert(path);
        }
        return Task::none();
    }
    state.files.collapsed_change_dirs.remove(&path);
    expand_directory(state, path)
}

fn expand_directory(state: &mut Workbench, path: String) -> Task<Message> {
    state.files.expanded.insert(path.clone());
    if path.starts_with("chg:") || state.files.loaded.contains(&path) {
        Task::none()
    } else {
        list_folder(state, path)
    }
}

fn list_folder(state: &mut Workbench, path: String) -> Task<Message> {
    let Some(directory) = state.files.root.clone() else {
        return Task::none();
    };
    if !state.files.loading.insert(path.clone()) {
        return Task::none();
    }
    let client = state.client();
    let epoch = state.epoch;
    let generation = state.files.listing_generation;
    Task::perform(
        async move {
            let result = async {
                gateway_files::GatewayFilesClient::new(client?.transport().clone())
                    .directory_file_entries(&directory, &path)
                    .await
            }
            .await;
            (path, result)
        },
        move |(path, result)| {
            message(super::Event::Files(epoch, Event::FolderReady(generation, path, result)))
        },
    )
}

fn folder_mut<'a>(mut tree: &'a mut FileTreeNode, path: &str) -> Option<&'a mut FileTreeNode> {
    for part in path.split('/').filter(|part| !part.is_empty()) {
        tree = tree.children.get_mut(part)?;
    }
    Some(tree)
}

pub(super) fn relative_path(root: &str, path: &str) -> Option<String> {
    let relative = Path::new(path).strip_prefix(root).ok()?;
    relative
        .components()
        .all(|part| matches!(part, std::path::Component::Normal(_)))
        .then(|| relative.to_string_lossy().replace('\\', "/"))
}

pub(super) fn absolute_path(root: &str, path: &str) -> String {
    Path::new(root).join(path).to_string_lossy().into_owned()
}

pub(super) fn open_file(
    state: &mut Workbench,
    path: String,
    location: Option<(usize, usize)>,
) -> Task<Message> {
    let Some(directory) = state.checkout_directory().map(str::to_owned) else {
        return Task::none();
    };
    if path.is_empty()
        || !std::path::Path::new(&path)
            .components()
            .all(|component| matches!(component, std::path::Component::Normal(_)))
        || state.switching_branch
    {
        return Task::none();
    }
    set_editor_visible(state, true);
    state.git.git_focused_file = Some(path.clone());
    if let Some(root) = state.files.root.as_deref() {
        state.files.interaction.file_tree_selection.select(
            root,
            absolute_path(root, &path),
            false,
            false,
            &[],
        );
    }
    let files = &mut state.files;
    let existing = files.previews.iter().position(|tab| tab.path() == Some(path.as_str()));
    if let Some(index) = existing {
        let tab = &mut files.previews[index];
        tab.location = location;
        if !matches!(&tab.content, Some(Err(_))) {
            let id = tab.id;
            let navigate = goto_location(tab, state.epoch);
            return Task::batch([files.select_preview(id), navigate]);
        }
    }
    state.preview_request = state.preview_request.wrapping_add(1);
    let request = state.preview_request;
    let preview = Preview {
        id: existing.map_or(request, |index| files.previews[index].id),
        title: path.clone(),
        content: None,
        location,
        source: PreviewSource::File(path.clone()),
        request,
    };
    files.active_preview_id = Some(preview.id);
    if let Some(index) = existing {
        files.previews[index] = preview;
    } else {
        files.previews.push(preview);
    }
    read_preview(state, request, directory, path, location)
}

fn reload_after_replace(state: &mut Workbench, ids: &[u64]) -> Task<Message> {
    let Some(root) = state.files.root.clone() else {
        return Task::none();
    };
    let mut tasks = Vec::new();
    for id in ids {
        let Some(tab) = state.files.previews.iter_mut().find(|tab| tab.id == *id) else {
            continue;
        };
        if tab.has_unsaved() {
            continue;
        }
        let Some(path) = tab.path().map(str::to_owned) else {
            continue;
        };
        state.preview_request = state.preview_request.wrapping_add(1);
        tab.request = state.preview_request;
        tab.content = None;
        tasks.push(read_preview(state, state.preview_request, root.clone(), path, None));
    }
    Task::batch(tasks)
}

fn read_preview(
    state: &Workbench,
    request: u64,
    directory: String,
    path: String,
    location: Option<(usize, usize)>,
) -> Task<Message> {
    let client = state.client();
    let epoch = state.epoch;
    Task::perform(
        async move {
            let client = client?;
            if desktop_ui_controls::selectable_text::markdown_links::is_raster_image_path(&path) {
                use desktop_workspace::project_message::gateway::resolve_gateway_file_context;
                use vw_api_file::file::{FileExportFormat, FileExportRequest};

                let context = resolve_gateway_file_context(
                    &client,
                    client.endpoint().tenant_scope(),
                    &directory,
                )
                .await?;
                let encoded = gateway_files::GatewayFilesClient::new(client.transport().clone())
                    .file_export(&FileExportRequest {
                        project_id: context.project_id,
                        worktree_id: context.worktree_id,
                        path,
                        format: FileExportFormat::Base64,
                        github_commit: None,
                    })
                    .await?;
                return crate::app::chat_image_preview::storage::decode_exported_image(encoded)
                    .await
                    .map(LoadedPreview::Image);
            }
            let file = client.file_read_in_directory(Some(&directory), None, &path).await?;
            if file.content.len() > preview_content::PREVIEW_MAX_BYTES {
                let excerpt =
                    preview_from_line(&file.content, location.map_or(1, |(line, _)| line));
                let (text, _) = preview_content::format_text_preview_content(excerpt);
                Ok(LoadedPreview::Text(text, true))
            } else {
                Ok(LoadedPreview::Text(file.content, false))
            }
        },
        move |result| message(super::Event::Files(epoch, Event::Opened(request, result))),
    )
}

fn finish_open(
    app: &mut App,
    request: u64,
    result: Result<LoadedPreview, String>,
) -> Task<Message> {
    let theme = app.effective_editor_theme();
    let state = &mut app.git_workbench;
    let epoch = state.epoch;
    let active_preview_id = state.files.active_preview_id;
    let Some((tab, active_project)) = state
        .files
        .previews
        .iter_mut()
        .map(|tab| (tab, true))
        .chain(state.project_workspaces.values_mut().flat_map(|workspace| {
            workspace.files.previews.iter_mut().map(|tab| (tab, false))
        }))
        .find(|(tab, _)| tab.request == request && tab.content.is_none())
    else {
        return Task::none();
    };
    tab.content = Some(result.map(|loaded| {
        let (text, truncated) = match loaded {
            LoadedPreview::Image(handle) => return PreviewContent::Image(handle),
            LoadedPreview::Text(text, truncated) => (text, truncated),
        };
        if truncated {
            return PreviewContent::read_only(&tab.title, text, truncated);
        }
        let syntax = Path::new(&tab.title)
            .extension()
            .and_then(|ext| ext.to_str())
            .unwrap_or("plaintext")
            .to_ascii_lowercase();
        let mut editor = Editor::new(&text, &syntax);
        editor.set_font(iced::Font::with_name("JetBrains Mono"));
        editor.set_theme(theme);
        editor.set_font_size(app.preview_state.current_font_size);
        editor.set_line_height(app.preview_state.current_line_height.clamp(10.0, 60.0));
        editor.set_ui_language(app.preview_state.current_language);
        editor.inner.set_custom_context_menu_entries(
            desktop_editor::components::editor::note_context_menu_entries(
                desktop_i18n::I18n::new(app.general_settings.desktop_locale),
            ),
        );
        editor.set_search_replace_enabled(true);
        PreviewContent::Editor(Document {
            editor,
            saved_content: text,
            dirty: false,
            auto_save_revision: 0,
            saving: None,
            pending_save: None,
        })
    }));
    let navigation = goto_location(tab, epoch);
    if !active_project {
        Task::none()
    } else if active_preview_id == Some(tab.id) {
        Task::batch([State::reset_preview_scroll(), navigation])
    } else {
        navigation
    }
}

fn goto_location(tab: &mut Preview, epoch: u64) -> Task<Message> {
    let (Some((line, column)), id) = (tab.location, tab.id) else {
        return Task::none();
    };
    let Some(document) = tab.document() else {
        return Task::none();
    };
    document.editor.close_markdown_preview();
    document
        .editor
        .inner
        .update(&iced_code_editor::Message::GotoPosition(
            line.saturating_sub(1),
            column.saturating_sub(1),
        ))
        .map(move |event| message(super::Event::Files(epoch, Event::Editor(id, event))))
}

fn editor_update(app: &mut App, id: u64, event: iced_code_editor::Message) -> Task<Message> {
    if matches!(event, iced_code_editor::Message::CanvasFocusLost) {
        return editor_lost_focus(app, id);
    }
    let state = &mut app.git_workbench;
    if state.switching_branch {
        return Task::none();
    }
    if let iced_code_editor::Message::JumpClick(point) = &event
        && state.files.editor_popover.is_none()
        && state.files.preview_menu.is_none()
        && let Some(document) =
            state.files.active_preview().filter(|tab| tab.id == id).and_then(Preview::editor)
        && document.editor.markdown_preview().is_none()
        && let Some(link) =
            desktop_editor::preview::links::editor_link_at(&document.editor.inner, *point)
    {
        return crate::app::message::preview::update(app, PreviewMessage::DocumentLink(link));
    }
    let Some(document) =
        state.files.previews.iter_mut().find(|tab| tab.id == id).and_then(Preview::document)
    else {
        return Task::none();
    };
    if document.editor.markdown_preview().is_some() {
        return Task::none();
    }
    if let iced_code_editor::Message::CustomContextMenuAction(id) = &event
        && let Some(target) = desktop_ui_controls::text_editor_context_menu::NoteTarget::from_editor_action(id)
    {
        return Task::done(crate::app::resource_tabs::add_note(target, document.editor.note_text()));
    }
    let may_edit = desktop_editor::preview::selection::editor_message_may_change_content(&event);
    let mode = app.preview_state.preview_auto_save_mode;
    let before =
        (may_edit && mode == PreviewAutoSaveMode::AfterDelay).then(|| document.editor.content());
    let response = document.editor.update_input(&event);
    let auto_save = if may_edit {
        track_edit(document, id, mode, before)
    } else {
        Task::none()
    };
    let epoch = app.git_workbench.epoch;
    Task::batch([
        response.map(move |event| message(super::Event::Files(epoch, Event::Editor(id, event)))),
        auto_save,
    ])
}

fn track_edit(
    document: &mut Document,
    id: u64,
    mode: PreviewAutoSaveMode,
    before: Option<String>,
) -> Task<Message> {
    let mut auto_save = Task::none();
    let content = document.editor.content();
    document.dirty = content != document.saved_content;
    if before.as_ref().is_none_or(|before| before != &content) {
        document.auto_save_revision = document.auto_save_revision.wrapping_add(1);
        if mode == PreviewAutoSaveMode::AfterDelay {
            if document.pending_save == Some(SaveKind::Automatic) {
                document.pending_save = None;
            }
            if document.dirty || document.saving.is_some() {
                auto_save = crate::app::message::after(
                    Duration::from_millis(700),
                    message(super::Event::AutoSaveDelayElapsed(
                        id,
                        document.auto_save_revision,
                    )),
                );
            }
        }
    }
    auto_save
}

fn editor_tool(app: &mut App, id: u64, action: EditorTool) -> Task<Message> {
    use crate::app::message::editor::{self, EditorMessage};
    use iced_code_editor::Message as CodeEvent;

    let state = &mut app.git_workbench;
    if !state.show_editor || state.switching_branch || state.files.active_preview_id != Some(id) {
        return Task::none();
    }
    if matches!(action, EditorTool::OpenStandalone) {
        return open_in_standalone(app);
    }
    let files = &mut state.files;
    if matches!(action, EditorTool::ToggleMarkdownPreview) {
        files.editor_popover = None;
        files.preview_menu = None;
        if let Some(Ok(content)) = files
            .previews
            .iter_mut()
            .find(|tab| tab.id == id)
            .and_then(|tab| tab.content.as_mut())
        {
            content.toggle_markdown_preview();
        }
        return Task::none();
    }
    let document = files.previews.iter_mut().find(|tab| tab.id == id).and_then(Preview::document);
    if let EditorTool::TogglePopover(kind) = action {
        let has_editor = document.is_some();
        if let Some(document) = document {
            document.editor.close_markdown_preview();
        }
        desktop_editor::message::editor::toggle_popover(
            &mut files.editor_popover,
            has_editor,
            kind,
        );
        return editor_update(app, id, CodeEvent::CloseCommandPalette);
    }
    if !matches!(action, EditorTool::SetOption(..) | EditorTool::SetIndentStyle(_)) {
        files.editor_popover = None;
    }
    let Some(document) = document else {
        return Task::none();
    };
    let event = match action {
        EditorTool::EditorEvent(event) => {
            document.editor.inner.request_focus();
            let _ = document.editor.inner.update(&CodeEvent::CanvasFocusGained);
            event
        }
        EditorTool::OpenSearch => {
            document.editor.close_markdown_preview();
            CodeEvent::OpenSearch
        }
        EditorTool::OpenReplace => {
            document.editor.close_markdown_preview();
            CodeEvent::OpenSearchReplace
        }
        EditorTool::SetOption(option, enabled) => {
            option.set(&mut document.editor.inner, enabled);
            return Task::none();
        }
        EditorTool::SetIndentStyle(style) => {
            document.editor.inner.set_indent_style(style);
            return Task::none();
        }
        EditorTool::ToggleSettings => return editor::update(app, EditorMessage::ToggleSettings),
        EditorTool::ClosePopover
        | EditorTool::TogglePopover(_)
        | EditorTool::ToggleMarkdownPreview
        | EditorTool::OpenStandalone => {
            return Task::none();
        }
    };
    editor_update(app, id, event)
}

fn open_in_standalone(app: &mut App) -> Task<Message> {
    let state = &mut app.git_workbench;
    state.files.editor_popover = None;
    let Some(preview) = state.files.active_preview() else {
        return Task::none();
    };
    let Some((root, relative)) = state.checkout_directory().zip(preview.path()) else {
        return Task::none();
    };
    if !state.local() || state.client().is_err() || !matches!(&preview.content, Some(Ok(_))) {
        return Task::none();
    }
    if preview.has_unsaved() {
        return super::unsaved_toast(app);
    }
    let path = absolute_path(root, relative);
    let cursor = preview.editor().map(|document| document.editor.cursor_position()).or_else(|| {
        preview.location.map(|(line, column)| (line.saturating_sub(1), column.saturating_sub(1)))
    });
    let saved = preview.editor().map(|document| document.saved_content.clone());
    let project_root = Some(root.to_owned());
    crate::app::message::preview::tab::open_standalone(app, path, cursor, saved.as_deref(), project_root)
}

pub(crate) fn clipboard_shortcut(
    app: &mut App,
    kind: crate::app::ui_types::ClipboardShortcutKind,
) -> Task<Message> {
    use crate::app::ui_types::ClipboardShortcutKind;
    use iced_code_editor::Message as EditorMessage;

    let state = &app.git_workbench;
    let Some(tab) = state
        .files
        .active_preview()
        .filter(|tab| tab.editor().is_some_and(|document| document.editor.inner.is_focused()))
    else {
        return Task::none();
    };
    if !state.show_editor
        || state.files.closing_preview_id.is_some()
        || app.navigation_panels.show_system_settings
    {
        return Task::none();
    }
    let id = tab.id;
    let epoch = state.epoch;
    match kind {
        ClipboardShortcutKind::Copy => editor_update(app, id, EditorMessage::Copy),
        ClipboardShortcutKind::Cut => editor_update(app, id, EditorMessage::Cut),
        ClipboardShortcutKind::Paste => iced::clipboard::read().map(move |text| {
            text.map_or(Message::None, |text| {
                message(super::Event::Files(epoch, Event::Editor(id, EditorMessage::Paste(text))))
            })
        }),
    }
}

pub(crate) fn save_active(app: &mut App) -> Task<Message> {
    let state = &mut app.git_workbench;
    if state.show_editor
        && state.files.closing_preview_id.is_none()
        && let Some(id) = state.files.active_preview_id
    {
        return save(state, id, SaveKind::Manual, None);
    }
    Task::none()
}

pub(crate) fn visible_editor(app: &App) -> Option<u64> {
    let state = &app.git_workbench;
    if !super::visible(app)
        || app.navigation_panels.show_system_settings
        || app.terminal.is_fullscreen
        || !state.show_editor
        || state.switching_branch
    {
        return None;
    }
    state.files.active_preview().filter(|tab| {
        tab.editor().is_some_and(|document| document.editor.markdown_preview().is_none())
    }).map(|tab| tab.id)
}

pub(crate) fn focus_context_changed(app: &mut App, previous: Option<u64>) -> Task<Message> {
    if let Some(id) = previous
        && visible_editor(app) != Some(id)
    {
        return editor_lost_focus(app, id);
    }
    Task::none()
}

fn editor_lost_focus(app: &mut App, id: u64) -> Task<Message> {
    let state = &mut app.git_workbench;
    if let Some(document) = state.editor_save_target(id).and_then(|(_, tab)| tab.document()) {
        let _ = document.editor.inner.update(&iced_code_editor::Message::CanvasFocusLost);
        document.editor.lose_focus();
    }
    if app.preview_state.preview_auto_save_mode == PreviewAutoSaveMode::OnFocusChange {
        return save(state, id, SaveKind::Automatic, None);
    }
    Task::none()
}

pub(crate) fn window_unfocused(app: &mut App) -> Task<Message> {
    match app.preview_state.preview_auto_save_mode {
        PreviewAutoSaveMode::OnFocusChange => {
            let Some(id) = visible_editor(app) else { return Task::none(); };
            return save(&mut app.git_workbench, id, SaveKind::Automatic, None);
        }
        PreviewAutoSaveMode::OnWindowChange => {}
        _ => return Task::none(),
    }
    let state = &mut app.git_workbench;
    let ids = state
        .files
        .previews
        .iter()
        .chain(state.project_workspaces.values().flat_map(|workspace| &workspace.files.previews))
        .filter(|tab| tab.has_unsaved())
        .map(|tab| tab.id)
        .collect::<Vec<_>>();
    Task::batch(ids.into_iter().map(|id| save(state, id, SaveKind::Automatic, None)))
}

pub(super) fn auto_save_elapsed(app: &mut App, id: u64, revision: u64) -> Task<Message> {
    if app.preview_state.preview_auto_save_mode == PreviewAutoSaveMode::AfterDelay {
        return save(&mut app.git_workbench, id, SaveKind::Automatic, Some(revision));
    }
    Task::none()
}

impl Workbench {
    fn editor_save_target(&mut self, id: u64) -> Option<(&str, &mut Preview)> {
        if let Some(tab) = self.files.previews.iter_mut().find(|tab| tab.id == id) {
            return self.files.root.as_deref().map(|directory| (directory, tab));
        }
        self.project_workspaces.iter_mut().find_map(|(project, workspace)| {
            let directory = workspace.worktree.as_deref().unwrap_or(project);
            workspace.files.previews.iter_mut().find(|tab| tab.id == id).map(|tab| (directory, tab))
        })
    }
}

fn resume_pending_saves(app: &mut App) -> Task<Message> {
    let state = &mut app.git_workbench;
    let mode = app.preview_state.preview_auto_save_mode;
    let pending = state
        .files
        .previews
        .iter_mut()
        .filter_map(|tab| {
            let id = tab.id;
            let document = tab.document()?;
            if document.saving.is_some() {
                return None;
            }
            document.pending_save.take().map(|kind| (id, kind))
        })
        .collect::<Vec<_>>();
    Task::batch(pending.into_iter().filter_map(|(id, kind)| {
        (kind == SaveKind::Manual || mode != PreviewAutoSaveMode::Off)
            .then(|| save(state, id, kind, None))
    }))
}

fn save(state: &mut Workbench, id: u64, kind: SaveKind, revision: Option<u64>) -> Task<Message> {
    let blocked = (state.switching_branch
        || state.files.interaction.file_tree_operation_in_progress)
        && state.files.previews.iter().any(|tab| tab.id == id);
    let Some((directory, tab)) = state.editor_save_target(id) else {
        return Task::none();
    };
    let Some(path) = tab.path().map(str::to_owned) else {
        return Task::none();
    };
    let Some(document) = tab.document() else {
        return Task::none();
    };
    if revision.is_some_and(|revision| document.auto_save_revision != revision) {
        return Task::none();
    }
    if document.saving.is_some() || (blocked && document.dirty) {
        if document.pending_save != Some(SaveKind::Manual) {
            document.pending_save = Some(kind);
        }
        return Task::none();
    }
    if !document.dirty {
        return Task::none();
    }
    document.saving = Some(kind);
    let content = document.editor.content();
    let expected = document.saved_content.clone();
    let directory = directory.to_owned();
    let client = state.client();
    Task::perform(
        async move {
            let result = async {
                gateway_files::GatewayFilesClient::new(client?.transport().clone())
                    .replace_file_in_directory(directory, path, expected, content.clone())
                    .await
            }
            .await;
            (content, result)
        },
        move |(content, result)| message(super::Event::FileSaved(id, content, result)),
    )
}

pub(super) fn finish_save(
    app: &mut App,
    id: u64,
    content: String,
    result: Result<(), String>,
) -> Task<Message> {
    let state = &mut app.git_workbench;
    let active_project = state.files.previews.iter().any(|tab| tab.id == id);
    let Some(document) = state.editor_save_target(id).and_then(|(_, tab)| tab.document()) else {
        return Task::none();
    };
    let Some(kind) = document.saving.take() else {
        return Task::none();
    };
    let pending = document.pending_save.take();
    if let Err(error) = result {
        if active_project && state.files.pending_preview_closes.front() == Some(&id) {
            state.files.pending_preview_closes.pop_front();
            state.files.closing_preview_id = Some(id);
        }
        return app.show_localized_toast(
            crate::app::state::ToastKind::Error,
            "保存失败: %s",
            vec![error.into()],
        );
    }
    document.dirty = document.editor.content() != content;
    if !document.dirty {
        document.editor.inner.mark_saved();
    }
    document.saved_content = content;
    let refresh = if active_project { refresh_changes_after_edit(state) } else { Task::none() };
    let follow_up = match pending {
        Some(pending)
            if pending == SaveKind::Manual
                || app.preview_state.preview_auto_save_mode != PreviewAutoSaveMode::Off =>
        {
            save(state, id, pending, None)
        }
        _ => Task::none(),
    };
    let close = if active_project && state.files.pending_preview_closes.front() == Some(&id) {
        continue_closing_previews(state, app.preview_state.preview_auto_save_mode)
    } else {
        Task::none()
    };
    let feedback = if kind == SaveKind::Manual {
        app.show_localized_toast(crate::app::state::ToastKind::Success, "已保存", vec![])
    } else {
        Task::none()
    };
    Task::batch([refresh, follow_up, close, feedback])
}

fn preview_from_line(content: &str, line: usize) -> &str {
    if line <= 1 {
        return content;
    }
    content.match_indices('\n').nth(line - 2).map_or(content, |(index, _)| &content[index + 1..])
}

pub(crate) fn preview_diff_file(app: &mut App, path: String) -> Task<Message> {
    let state = &mut app.git_workbench;
    let Some(relative) = state.files.root.as_deref().and_then(|root| relative_path(root, &path))
    else {
        return Task::none();
    };
    let mut expand = Task::none();
    if state.files.show_all_files {
        let mut first_unloaded_folder = None;
        for (index, _) in relative.match_indices('/') {
            let folder = &relative[..index];
            state.files.expanded.insert(folder.to_owned());
            if first_unloaded_folder.is_none() && !state.files.loaded.contains(folder) {
                first_unloaded_folder = Some(folder.to_owned());
            }
        }
        if state.files.loaded.contains("")
            && let Some(folder) = first_unloaded_folder
        {
            expand = list_folder(state, folder);
        }
    }
    Task::batch([expand, open_file(state, relative, None)])
}

pub(crate) fn preview_snapshot(
    app: &mut App,
    key: String,
    path: String,
    title: String,
    content: String,
) -> Task<Message> {
    let state = &mut app.git_workbench;
    state.show_editor = true;
    let source = PreviewSource::Snapshot(key);
    if let Some(id) = state.files.previews.iter().find(|tab| tab.source == source).map(|tab| tab.id)
    {
        return state.files.select_preview(id);
    }
    state.preview_request = state.preview_request.wrapping_add(1);
    let id = state.preview_request;
    let (content, truncated) = preview_content::format_text_preview_content(&content);
    state.files.previews.push(Preview {
        id,
        title,
        content: Some(Ok(PreviewContent::read_only(&path, content, truncated))),
        location: None,
        source,
        request: id,
    });
    state.files.select_preview(id)
}
