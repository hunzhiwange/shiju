mod editor;
mod gallery;
pub(crate) mod storage;
#[cfg(test)]
mod tests;
mod view;

use crate::app::message::{EditorMessage, ViewMessage};
use crate::app::state::ToastKind;
use crate::app::{App, Message, Screen};
use desktop_ui_controls::text_editor_context_menu as context_menu;
use gateway_endpoint::GatewayEndpoint;
use iced::Task;
use iced::keyboard::{Key, Modifiers, key::Named};
use iced::widget::image::Handle;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use editor::{Edit, Editor, Tool, Zoom};
use gallery::Gallery;
use storage::Loaded;
pub(crate) use storage::Source;
pub(crate) use view::inline_thumbnail;
pub(super) use view::with_preview;

#[derive(Default)]
pub(crate) struct State {
    serial: u64,
    active: Option<Preview>,
    edited_handles: std::collections::HashMap<PathBuf, Handle>,
    edited_handle_order: std::collections::VecDeque<PathBuf>,
}

const MAX_EDITED_HANDLE_CACHE: usize = 128;

impl State {
    pub(crate) fn is_open(&self) -> bool {
        self.active.is_some()
    }

    pub(crate) fn close(&mut self) {
        self.active = None;
    }

    fn next_serial(&mut self) -> u64 {
        self.serial = self.serial.wrapping_add(1);
        self.serial
    }

    fn record_edited_handle(&mut self, path: PathBuf, handle: Handle) {
        self.edited_handles.insert(path.clone(), handle);
        if let Some(pos) = self.edited_handle_order.iter().position(|existing| existing == &path) {
            self.edited_handle_order.remove(pos);
        }
        self.edited_handle_order.push_back(path);
        while self.edited_handles.len() > MAX_EDITED_HANDLE_CACHE {
            let Some(oldest) = self.edited_handle_order.pop_front() else {
                break;
            };
            self.edited_handles.remove(&oldest);
        }
    }
}

struct Preview {
    id: u64,
    gallery: Gallery,
    load_error: Option<&'static str>,
    endpoint: GatewayEndpoint,
    project: Option<String>,
    session: Option<String>,
    screen: Screen,
    gateway_generation: u64,
    image: Option<Arc<Loaded>>,
    editor: Editor,
    color_hex: String,
    zoom: Zoom,
    fit_percent: Option<u16>,
    popup: Option<Popup>,
    copy_menu: context_menu::TextEditorContextMenuState,
    busy: Option<Operation>,
    saved_edits: bool,
    pending: Option<Destination>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Destination {
    Close,
    Image(usize),
}

impl Preview {
    fn previous(&self) -> Option<Event> {
        let index = self.gallery.index.checked_sub(1)?;
        Some(Event::Leave(Destination::Image(index)))
    }

    fn next(&self) -> Option<Event> {
        let index = self.gallery.index + 1;
        (index < self.gallery.items.len()).then_some(Event::Leave(Destination::Image(index)))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Popup {
    Zoom,
    Shape,
    Color,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Operation {
    Save,
    Download,
    Copy,
}

#[derive(Clone, Debug)]
#[allow(private_interfaces)]
pub(crate) enum Event {
    Open(Source),
    OpenGallery(Gallery),
    Loaded(u64, Result<Arc<Loaded>, &'static str>),
    SetTool(Tool),
    ColorDraftChanged(String),
    SetColor(iced::Color),
    SetZoom(Zoom),
    Popup(Popup),
    DismissPopup,
    CopyMenu(Option<iced::Point>),
    CopyImage,
    Copied(u64, Result<(), &'static str>),
    Canvas(Edit),
    TextChanged(String),
    TextConfirmed,
    TextCanceled,
    Undo,
    Redo,
    Delete,
    Save,
    Saved(u64, Result<PathBuf, &'static str>),
    NoteSaved(u64, Result<gateway_desktop_settings::note_files::Attachment, &'static str>),
    EditedHandleCached(PathBuf, Handle),
    Download,
    ExportDiagram(desktop_ui_controls::mermaid::Export),
    DiagramExported(Result<Option<PathBuf>, &'static str>),
    Downloaded(u64, Result<Option<PathBuf>, &'static str>),
    Leave(Destination),
    KeepEditing,
    Discard,
}

pub(crate) fn open(source: Source) -> Message {
    event(Event::Open(source))
}

pub(crate) fn open_note(
    kind: &'static str,
    files: &[gateway_desktop_settings::note_files::Attachment],
    selected: &str,
    window: Option<iced::window::Id>,
    target: Option<u64>,
) -> Option<Event> {
    Gallery::note(kind, files, selected, window, target).map(Event::OpenGallery)
}

fn event(action: Event) -> Message {
    Message::ChatImagePreview(Box::new(action))
}

fn feedback(app: &mut App, kind: ToastKind, label: &'static str) -> Task<Message> {
    app.show_localized_toast(kind, label, vec![])
}

pub(super) fn close_if_stale(app: &mut App) {
    if app.chat_image_preview.active.as_ref().is_some_and(|preview| !scope_is_current(app, preview))
    {
        app.chat_image_preview.close();
    }
}

fn scope_is_current(app: &App, preview: &Preview) -> bool {
    if let Some(id) = preview.gallery.window()
        && !crate::app::resource_tabs::memos::owns_window(app, id)
        && !crate::app::resource_tabs::stickies::owns_window(app, id)
    {
        return false;
    }
    if let Source::TaskAttachment { project, task, .. } = preview.gallery.current()
        && (app.navigation_tabs.project_path.as_ref() != Some(project)
            || !app
                .task_board
                .task_board_viewing_logs
                .as_ref()
                .is_some_and(|item| &item.id == task))
    {
        return false;
    }
    preview.project == app.navigation_tabs.project_path
        && preview.session == app.session_state.active_session_id
        && preview.screen == app.navigation_tabs.screen
        && preview.gateway_generation == app.session_state.session_view_cache.navigation_generation
}

pub(super) fn intercept(app: &mut App, message: &Message) -> Option<Task<Message>> {
    let preview = app.chat_image_preview.active.as_ref()?;
    match message {
        Message::View(view) => match view.as_ref() {
            ViewMessage::GlobalKeyPressed(key, modifiers) => {
                let action = shortcut(preview, key, *modifiers);
                Some(action.map_or_else(Task::none, |action| update(app, action)))
            }
            ViewMessage::DroppedFilePath(_) | ViewMessage::NavigateHistory(..) => {
                Some(Task::none())
            }
            _ => None,
        },
        Message::Editor(editor)
            if matches!(
                editor.as_ref(),
                EditorMessage::OpenSearch | EditorMessage::OpenReplace
            ) =>
        {
            Some(Task::none())
        }
        Message::CopyShortcut
        | Message::CutShortcut
        | Message::PasteShortcut
        | Message::ClipboardShortcutRouted { .. } => Some(Task::none()),
        _ => None,
    }
}

fn shortcut(preview: &Preview, key: &Key, modifiers: Modifiers) -> Option<Event> {
    if *key == Key::Named(Named::Escape) {
        return Some(if preview.copy_menu.open {
            Event::CopyMenu(None)
        } else if preview.pending.is_some() {
            Event::KeepEditing
        } else if preview.popup.is_some() {
            Event::DismissPopup
        } else if preview.editor.text_draft().is_some() {
            Event::TextCanceled
        } else {
            Event::Leave(Destination::Close)
        });
    }
    if preview.copy_menu.open
        || preview.pending.is_some()
        || preview.popup.is_some()
        || preview.editor.text_draft().is_some()
    {
        return None;
    }
    if modifiers.is_empty() {
        match key {
            Key::Named(Named::ArrowLeft) => return preview.previous(),
            Key::Named(Named::ArrowRight) => return preview.next(),
            _ => {}
        }
    }
    if let Key::Character(character) = key
        && modifiers.command()
        && !modifiers.alt()
    {
        if character.eq_ignore_ascii_case("s") {
            return Some(Event::Save);
        }
        if character.eq_ignore_ascii_case("z") {
            return Some(if modifiers.shift() { Event::Redo } else { Event::Undo });
        }
        if character.eq_ignore_ascii_case("y") {
            return Some(Event::Redo);
        }
    }
    matches!(key, Key::Named(Named::Delete | Named::Backspace)).then_some(Event::Delete)
}

pub(super) fn update(app: &mut App, action: Event) -> Task<Message> {
    match action {
        Event::Open(_) | Event::OpenGallery(_) if app.chat_image_preview.is_open() => {
            return Task::none();
        }
        Event::OpenGallery(gallery) => {
            return start(app, gallery, crate::app::gateway_client_endpoint());
        }
        Event::Open(source) => {
            let gallery = Gallery::new(app, source);
            return start(app, gallery, crate::app::gateway_client_endpoint());
        }
        Event::Copied(id, result) => {
            let Some(preview) = app.chat_image_preview.active.as_mut().filter(|p| p.id == id)
            else { return Task::none() };
            preview.busy = None;
            return match result {
                Ok(()) => feedback(app, ToastKind::Success, "已复制"),
                Err(label) => feedback(app, ToastKind::Error, label),
            };
        }
        Event::ExportDiagram(export) => {
            return Task::perform(storage::export_diagram(export), |result| {
                event(Event::DiagramExported(result))
            });
        }
        Event::DiagramExported(result) => return match result {
            Ok(Some(_)) => feedback(app, ToastKind::Success, "图片已保存"),
            Ok(None) => Task::none(),
            Err(label) => feedback(app, ToastKind::Error, label),
        },
        Event::Saved(id, result) => return finish_save(app, id, result),
        Event::NoteSaved(id, result) => return finish_note_save(app, id, result),
        Event::EditedHandleCached(path, handle) => {
            app.chat_image_preview.record_edited_handle(path, handle);
            return Task::none();
        }
        Event::Downloaded(id, result) => return finish_download(app, id, result),
        _ => {}
    }
    let Some(preview) = app.chat_image_preview.active.as_mut() else {
        return Task::none();
    };
    if preview.busy.is_some() {
        return Task::none();
    }
    if preview.pending.is_some() && !matches!(action, Event::KeepEditing | Event::Discard) {
        return Task::none();
    }
    match action {
        Event::Loaded(id, result) if id == preview.id => match result {
            Ok(data) => {
                let thumbnail = data.thumbnail.clone();
                preview.image = Some(data);
                if let Some(thumbnail) = thumbnail {
                    let source = preview.gallery.current().clone();
                    crate::app::message::chat::media_jobs::record_image_thumbnail(
                        app, &source, thumbnail,
                    );
                }
            }
            Err(label) if preview.gallery.items.len() > 1 => preview.load_error = Some(label),
            Err(label) => {
                app.chat_image_preview.active = None;
                return feedback(app, ToastKind::Error, label);
            }
        },
        Event::SetTool(tool) => {
            preview.editor.commit_text();
            preview.editor.tool = tool;
            preview.popup = None;
        }
        Event::ColorDraftChanged(value) => preview.color_hex = value,
        Event::SetColor(color) => {
            preview.editor.set_color(color);
            preview.color_hex = color_hex(color);
        }
        Event::SetZoom(zoom) => {
            if preview.zoom != zoom {
                preview.editor.reset_pan();
            }
            preview.zoom = zoom;
            preview.popup = None;
        }
        Event::Popup(popup) => {
            if popup == Popup::Color {
                preview.color_hex = color_hex(preview.editor.color);
            }
            preview.popup = (preview.popup != Some(popup)).then_some(popup);
        }
        Event::DismissPopup => preview.popup = None,
        Event::CopyMenu(Some(point)) => {
            preview.popup = None;
            context_menu::open_menu(&mut preview.copy_menu, point);
        }
        Event::CopyMenu(None) => context_menu::close_menu(&mut preview.copy_menu),
        Event::CopyImage => {
            context_menu::close_menu(&mut preview.copy_menu);
            let Some(data) = preview.image.clone() else { return Task::none() };
            let id = preview.id;
            preview.busy = Some(Operation::Copy);
            let saved = preview.saved_edits;
            let mut editor = preview.editor.clone();
            return Task::perform(
                async move {
                    tokio::task::spawn_blocking(move || {
                        editor.commit_text();
                        if editor.is_dirty() || saved {
                            let pixels = editor.composite(&data.image).ok_or("无法生成编辑后的图片")?;
                            storage::copy_image(&pixels)
                        } else {
                            storage::copy_image(&data.image)
                        }
                    }).await.map_err(|_| "复制失败：系统剪贴板不可用或访问被拒绝")?
                },
                move |result| event(Event::Copied(id, result)),
            );
        }
        Event::Canvas(Edit::FitPercent { image_id, percent }) => {
            if image_id == preview.id {
                preview.fit_percent = Some(percent);
            }
        }
        Event::Canvas(edit) => {
            if preview.popup.is_none() {
                let editing_text = preview.editor.text_draft().is_some();
                let previous_color = preview.editor.color;
                preview.editor.apply(edit);
                if previous_color != preview.editor.color {
                    preview.color_hex = color_hex(preview.editor.color);
                }
                if !editing_text && preview.editor.text_draft().is_some() {
                    return iced::widget::operation::focus(view::TEXT_INPUT);
                }
            }
        }
        Event::TextChanged(value) => preview.editor.set_text_draft(value),
        Event::TextConfirmed => {
            preview.editor.commit_text();
        }
        Event::TextCanceled => {
            preview.editor.cancel_text();
        }
        Event::Undo => preview.editor.undo(),
        Event::Redo => preview.editor.redo(),
        Event::Delete => {
            if preview.editor.text_draft().is_none() {
                preview.editor.delete_selected();
            }
        }
        Event::Save => return save(app),
        Event::Download => return download(preview),
        Event::Leave(destination) => {
            if let Destination::Image(index) = destination
                && (index >= preview.gallery.items.len()
                    || index.abs_diff(preview.gallery.index) != 1)
            {
                return Task::none();
            }
            if preview.editor.is_dirty() {
                preview.popup = None;
                preview.pending = Some(destination);
            } else {
                return leave(app, destination);
            }
        }
        Event::KeepEditing => {
            preview.pending = None;
            if preview.editor.text_draft().is_some() {
                return iced::widget::operation::focus(view::TEXT_INPUT);
            }
        }
        Event::Discard => {
            if let Some(destination) = preview.pending.take() {
                return leave(app, destination);
            }
        }
        Event::ExportDiagram(_) | Event::DiagramExported(..)
        | Event::Copied(..) | Event::Loaded(..) | Event::OpenGallery(_) | Event::Open(_) | Event::Saved(..) | Event::NoteSaved(..) | Event::EditedHandleCached(..) | Event::Downloaded(..) => {}
    }
    Task::none()
}

fn leave(app: &mut App, destination: Destination) -> Task<Message> {
    let Some(preview) = app.chat_image_preview.active.take() else {
        return Task::none();
    };
    let Destination::Image(index) = destination else {
        return Task::none();
    };
    if !scope_is_current(app, &preview) {
        return Task::none();
    }
    let mut gallery = preview.gallery;
    gallery.index = index;
    start(app, gallery, preview.endpoint)
}

fn start(app: &mut App, gallery: Gallery, endpoint: GatewayEndpoint) -> Task<Message> {
    let source = gallery.current().clone();
    let state = &mut app.chat_image_preview;
    state.serial = state.serial.wrapping_add(1);
    let id = state.serial;
    let editor = Editor::default();
    let color_hex = color_hex(editor.color);
    state.active = Some(Preview {
        id,
        gallery,
        load_error: None,
        endpoint: endpoint.clone(),
        project: app.navigation_tabs.project_path.clone(),
        session: app.session_state.active_session_id.clone(),
        screen: app.navigation_tabs.screen,
        gateway_generation: app.session_state.session_view_cache.navigation_generation,
        image: None,
        editor,
        color_hex,
        zoom: Zoom::Fit,
        fit_percent: None,
        popup: None,
        copy_menu: Default::default(),
        busy: None,
        saved_edits: false,
        pending: None,
    });
    let edited = storage::edited_path(&source, &endpoint);
    let load_task = Task::perform(storage::load(source, endpoint), move |result| {
        event(Event::Loaded(id, result.map(Arc::new)))
    });
    let Some(edited_path) = edited else {
        return load_task;
    };
    let probe_task = Task::perform(
        async move {
            crate::app::spawn_blocking_opt(move || {
                edited_handle(&edited_path).map(|handle| (edited_path, handle))
            })
            .await
        },
        |resolved| match resolved {
            Some((path, handle)) => event(Event::EditedHandleCached(path, handle)),
            None => Message::None,
        },
    );
    Task::batch([load_task, probe_task])
}

fn color_hex(color: iced::Color) -> String {
    let hex = desktop_ui_controls::color_picker::format_rgba_to_hex(color.r, color.g, color.b, 1.0);
    hex[..7].to_owned()
}

fn save(app: &mut App) -> Task<Message> {
    let max_draft_bytes =
        (app.multimodal_settings.max_image_size_mb as usize).clamp(1, 20) * 1024 * 1024;
    let Some(preview) = app.chat_image_preview.active.as_mut() else {
        return Task::none();
    };
    if !preview.gallery.current().can_save() {
        return Task::none();
    }
    let Some(image) = &preview.image else {
        return Task::none();
    };
    preview.editor.commit_text();
    if !preview.editor.is_dirty() {
        return Task::none();
    }
    preview.popup = None;
    preview.busy = Some(Operation::Save);
    let id = preview.id;
    let source = preview.gallery.current().clone();
    let endpoint = preview.endpoint.clone();
    let data = Arc::clone(image);
    let editor = preview.editor.clone();
    if let Source::NoteAttachment { kind, ref file, .. } = source {
        let name = file.name.clone();
        return Task::perform(
            async move {
                let pixels = composite(editor, data).await?;
                storage::upload_note_image(endpoint, kind, name, pixels).await
            },
            move |result| event(Event::NoteSaved(id, result)),
        );
    }
    Task::perform(
        async move {
            let pixels = composite(editor, data).await?;
            storage::save(source, endpoint, pixels, max_draft_bytes).await
        },
        move |result| event(Event::Saved(id, result)),
    )
}

async fn composite(editor: Editor, data: Arc<Loaded>) -> Result<image::RgbaImage, &'static str> {
    crate::app::spawn_blocking_opt(move || editor.composite(&data.image))
        .await
        .ok_or("无法生成编辑后的图片")
}

fn download(preview: &mut Preview) -> Task<Message> {
    let Some(image) = &preview.image else {
        return Task::none();
    };
    preview.editor.commit_text();
    preview.popup = None;
    preview.busy = Some(Operation::Download);
    let id = preview.id;
    let data = Arc::clone(image);
    let editor = (preview.saved_edits || preview.editor.is_dirty()).then(|| preview.editor.clone());
    Task::perform(
        async move {
            let edited = if let Some(editor) = editor {
                Some(composite(editor, Arc::clone(&data)).await?)
            } else {
                None
            };
            storage::download(data.original.clone(), edited).await
        },
        move |result| event(Event::Downloaded(id, result)),
    )
}

fn finish_download(app: &mut App, id: u64, result: Result<Option<PathBuf>, &'static str>) -> Task<Message> {
    let Some(preview) = app.chat_image_preview.active.as_mut().filter(|preview| preview.id == id)
    else {
        return Task::none();
    };
    preview.busy = None;
    match result {
        Ok(Some(path)) => {
            let source = preview.gallery.current().clone();
            crate::app::message::chat::media_jobs::record_saved_path(app, &source, path);
            feedback(app, ToastKind::Success, "图片已下载")
        }
        Ok(None) => Task::none(),
        Err(label) => feedback(app, ToastKind::Error, label),
    }
}

fn finish_save(app: &mut App, id: u64, result: Result<PathBuf, &'static str>) -> Task<Message> {
    let Some(mut preview) = app.chat_image_preview.active.take() else {
        return Task::none();
    };
    if preview.id != id {
        app.chat_image_preview.active = Some(preview);
        return Task::none();
    }
    preview.busy = None;
    let outcome = result.and_then(|path| {
        let rev = app.chat_image_preview.next_serial();
        let key = path.with_extension(format!("edit-{rev}.png"));
        let handle = Handle::Path(Handle::from_path(key).id(), path.clone());
        let saved_for_history = storage::edited_path(preview.gallery.current(), &preview.endpoint)
            .is_some_and(|expected| expected == path);
        apply_saved_path(app, &mut preview, path.clone())?;
        if saved_for_history {
            app.chat_image_preview.record_edited_handle(path, handle);
        }
        Ok(())
    });
    if outcome.is_ok() {
        preview.editor.mark_saved();
        preview.saved_edits = true;
    }
    app.chat_image_preview.active = Some(preview);
    match outcome {
        Ok(()) => feedback(app, ToastKind::Success, "图片已保存"),
        Err(label) => feedback(app, ToastKind::Error, label),
    }
}

fn finish_note_save(
    app: &mut App,
    id: u64,
    result: Result<gateway_desktop_settings::note_files::Attachment, &'static str>,
) -> Task<Message> {
    let Some(mut preview) = app.chat_image_preview.active.take() else {
        return Task::none();
    };
    if preview.id != id || preview.busy != Some(Operation::Save) {
        app.chat_image_preview.active = Some(preview);
        return Task::none();
    }
    preview.busy = None;
    let outcome = result.and_then(|replacement| {
        let error = "无法保存附件";
        if !scope_is_current(app, &preview) {
            return Err(error);
        }
        let Source::NoteAttachment { kind, file, target: Some(target), .. } =
            &mut preview.gallery.items[preview.gallery.index]
        else {
            return Err(error);
        };
        let task = crate::app::resource_tabs::replace_note_image(
            app,
            kind,
            *target,
            file,
            replacement.clone(),
        )
        .ok_or(error)?;
        *file = replacement;
        preview.editor.mark_saved();
        preview.saved_edits = true;
        Ok(task)
    });
    app.chat_image_preview.active = Some(preview);
    match outcome {
        Ok(task) => task,
        Err(label) => feedback(app, ToastKind::Error, label),
    }
}

fn apply_saved_path(
    app: &mut App,
    preview: &mut Preview,
    path: PathBuf,
) -> Result<(), &'static str> {
    if !matches!(
        preview.gallery.current(),
        Source::Draft(_) | Source::SubagentDraft { .. } | Source::Queued { .. }
    ) {
        return Ok(());
    }
    let missing = "原图片已从草稿或队列移除";
    if !scope_is_current(app, preview) {
        return Err(missing);
    }
    let replacement = path.to_str().ok_or(missing)?.to_owned();
    match &mut preview.gallery.items[preview.gallery.index] {
        Source::Draft(old) => {
            replace_attachment(&mut app.session_state.files, old, &replacement).ok_or(missing)?;
            *old = replacement;
        }
        Source::SubagentDraft { path: old, composer } => {
            let files = crate::app::subagents::draft_attachments_mut(app, composer).ok_or(missing)?;
            replace_attachment(files, old, &replacement).ok_or(missing)?;
            *old = replacement;
        }
        Source::Queued { path: old, created_ms } => {
            let attachment = app
                .current_session_runtime_mut()
                .request_lifecycle
                .queue
                .iter_mut()
                .filter(|item| item.created_ms == *created_ms)
                .find_map(|item| replace_attachment(&mut item.attachments, old, &replacement));
            attachment.ok_or(missing)?;
            *old = replacement;
        }
        _ => {}
    }
    Ok(())
}

fn replace_attachment(files: &mut [String], old: &str, replacement: &str) -> Option<()> {
    let file = files.iter_mut().find(|file| file.as_str() == old)?;
    replacement.clone_into(file);
    Some(())
}

pub(crate) fn display_handle(app: &App, source: &Source) -> Option<Handle> {
    if app.chat_image_preview.edited_handles.is_empty() {
        return None;
    }
    let settings = &app.gateway_client_settings;
    let server = settings.servers.iter().find(|server| server.id == settings.selected_server_id)?;
    let config = config_ui::GatewayClientSystemSettingsConfig {
        active_server_id: server.id.clone(),
        servers: vec![server.to_config()],
        ..Default::default()
    };
    let endpoint = desktop_config::config_gateway::gateway_client_endpoint_from_config(&config);
    let path = storage::edited_path(source, &endpoint)?;
    app.chat_image_preview.edited_handles.get(&path).cloned()
}

fn edited_handle(path: &Path) -> Option<Handle> {
    let metadata = path.metadata().ok()?;
    let modified = metadata.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?;
    let key = path.with_extension(format!("{}-{}.png", modified.as_nanos(), metadata.len()));
    Some(Handle::Path(Handle::from_path(key).id(), path.to_path_buf()))
}
