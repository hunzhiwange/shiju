use super::Message;
use iced::widget::{image, text_editor};
pub(super) mod inline;
use crate::app::message::task_board::is_supported_image_attachment;
use crate::app::views::task_board::{attachment_drop_zone, file_chip, upload_progress};
use desktop_i18n::I18n;
use desktop_ui_controls::selectable_text::markdown_selection::SelectedContent;
use desktop_task_board::detail::AttachmentUploadProgress as Progress;
use gateway_desktop_settings::note_files::{Attachment, MAX_FILES};
use iced::{
    Element, Length, Task,
    widget::{column, container, row, scrollable},
};
use inline::{Anchor, Change};
use std::path::PathBuf;

type SendAction = fn(Action) -> Message;

#[derive(Clone)]
pub enum Action {
    Pick(usize, Option<text_editor::Cursor>),
    Drop(usize, PathBuf, Option<text_editor::Cursor>),
    Paste(usize, Option<text_editor::Cursor>),
    Text(u64, String),
    Load(usize, String),
    Thumbnail(String, Option<image::Handle>),
    Flush(u64),
    Menu(usize, String, bool),
    Copy(usize, SelectedContent),
    Open(usize, String, bool, Option<iced::window::Id>),
    Insert(usize, String, text_editor::Cursor),
    Remove(usize, String),
    Progress(u64, Progress),
    Finished(u64, Vec<Attachment>, Option<String>),
    Opened(Result<bool, String>),
}

#[derive(Default)]
pub(super) struct State {
    menu: Option<(usize, String)>,
    uploads: Vec<Upload>,
    images: std::collections::HashMap<String, Option<image::Handle>>,
    preview_target: Option<(u64, usize)>,
}

struct Upload {
    request: u64,
    index: usize,
    progress: Option<Progress>,
    paths: Option<Vec<PathBuf>>,
    anchor: Option<Anchor>,
}

pub(super) trait Note {
    const KIND: &'static str;
    fn source(&self) -> Option<&str>;
    fn files(&mut self) -> &mut Vec<Attachment>;
    fn editable(&self) -> bool {
        true
    }
}

impl Note for gateway_desktop_settings::memos::Note {
    const KIND: &'static str = "memos";
    fn editable(&self) -> bool {
        !self.placement.trashed
    }
    fn source(&self) -> Option<&str> {
        if let gateway_desktop_settings::memos::Body::Text(text) = &self.body {
            Some(text)
        } else {
            None
        }
    }
    fn files(&mut self) -> &mut Vec<Attachment> {
        &mut self.attachments
    }
}

impl Note for gateway_desktop_settings::stickies::Note {
    const KIND: &'static str = "stickies";
    fn source(&self) -> Option<&str> {
        Some(&self.text)
    }
    fn files(&mut self) -> &mut Vec<Attachment> {
        &mut self.attachments
    }
    fn editable(&self) -> bool {
        self.folder != gateway_desktop_settings::stickies::Folder::Trash
    }
}

impl State {
    pub(super) fn busy(&self) -> bool {
        !self.uploads.is_empty()
    }

    pub(super) fn removed(&mut self, index: usize) {
        self.menu = None;
        if let Some((_, target)) = &mut self.preview_target {
            if *target == index {
                self.preview_target = None;
            } else if *target > index {
                *target -= 1;
            }
        }
        self.uploads.retain_mut(|job| {
            if job.index == index {
                return false;
            }
            if job.index > index {
                job.index -= 1;
            }
            true
        });
    }

    pub(super) fn front(&mut self, from: Option<usize>) {
        self.menu = None;
        let indices = self
            .uploads
            .iter_mut()
            .map(|job| &mut job.index)
            .chain(self.preview_target.iter_mut().map(|(_, index)| index));
        for index in indices {
            if Some(*index) == from {
                *index = 0;
            } else if from.is_none_or(|i| *index < i) {
                *index += 1;
            }
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn replace_image<N: Note>(
        &mut self,
        notes: &mut [N],
        target: u64,
        old: &Attachment,
        replacement: Attachment,
    ) -> Option<usize> {
        let (current, index) = self.preview_target?;
        if current != target {
            return None;
        }
        let note = notes.get_mut(index).filter(|note| note.editable())?;
        let file = note.files().iter_mut().find(|file| **file == *old)?;
        *file = replacement;
        Some(index)
    }

    pub(super) fn wrap<'a>(
        &'a self,
        index: usize,
        files: &'a [Attachment],
        editable: bool,
        cursor: Option<text_editor::Cursor>,
        body: Element<'a, Message>,
        i18n: I18n,
        send: SendAction,
    ) -> Element<'a, Message> {
        let mut panel = column![].width(Length::Fill).height(Length::Fill);
        if !files.is_empty() {
            let chips = row(files.iter().map(|file| {
                let id = &file.id;
                let open = self.menu.as_ref().is_some_and(|(i, f)| *i == index && f == id);
                let action = |preview| {
                    (!cfg!(target_arch = "wasm32"))
                        .then(|| send(Action::Open(index, id.clone(), preview, None)))
                };
                file_chip(
                    i18n,
                    &file.name,
                    open,
                    send(Action::Menu(index, id.clone(), true)),
                    send(Action::Menu(index, id.clone(), false)),
                    action(false),
                    action(true),
                    cursor
                        .filter(|_| editable && is_supported_image_attachment(&file.name))
                        .map(|cursor| send(Action::Insert(index, id.clone(), cursor))),
                    editable.then(|| send(Action::Remove(index, id.clone()))),
                )
            }))
            .spacing(5)
            .wrap();
            let list = scrollable(container(chips).padding([4, 12]).width(Length::Fill)).direction(
                scrollable::Direction::Vertical(
                    scrollable::Scrollbar::new().width(4).scroller_width(4),
                ),
            );
            panel = panel.push(container(list).max_height(104));
        }
        if let Some(progress) = self
            .uploads
            .iter()
            .filter(|job| job.index == index)
            .find_map(|job| job.progress.as_ref())
        {
            panel = panel.push(container(upload_progress(progress, i18n)).padding([4, 10]));
        }
        attachment_drop_zone(
            panel.push(body),
            8.0,
            editable.then_some(move |path| send(Action::Drop(index, path, cursor))),
        )
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) fn remap_image_link(old: &str, replacement: &str) -> (String, String) {
    (format!("{}{old}", inline::PREFIX), format!("{}{replacement}", inline::PREFIX))
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) fn remap_image_in_editor(
    editor: Option<&mut text_editor::Content>,
    toolbar: &mut super::note_markdown::Toolbar,
    old: &str,
    replacement: &str,
) {
    toolbar.history.remap_ascii_text(old, replacement);
    if let Some(editor) = editor {
        let source = editor.text();
        if source.contains(old) {
            let cursor = editor.cursor();
            *editor = text_editor::Content::with_text(&source.replace(old, replacement));
            editor.move_to(cursor);
            toolbar.close();
        }
    }
}

#[derive(Default)]
pub(super) struct Outcome {
    pub changed: Option<usize>,
    change: Option<Change>,
    pub task: Task<Message>,
    #[cfg(not(target_arch = "wasm32"))]
    pub preview: Option<crate::app::chat_image_preview::Event>,
    pub error: Option<String>,
    pub downloaded: bool,
}

impl State {
    pub(super) fn handle<N: Note>(
        &mut self,
        notes: &mut [N],
        action: Action,
        i18n: I18n,
        send: SendAction,
    ) -> Outcome {
        let mut out = Outcome::default();
        match action {
            #[cfg(not(target_arch = "wasm32"))]
            Action::Load(index, id) => {
                if !self.images.contains_key(&id)
                    && let Some(file) = notes
                        .get_mut(index)
                        .and_then(|n| n.files().iter().find(|f| f.id == id))
                        .cloned()
                {
                    self.images.insert(id, None);
                    out.task = native::thumbnail(N::KIND, file, i18n, send);
                }
            }
            Action::Thumbnail(id, handle) => {
                if let Some(slot) = self.images.get_mut(&id) {
                    *slot = handle;
                }
            }
            Action::Text(request, value) => {
                if let Some(pos) = self.uploads.iter().position(|job| job.request == request) {
                    let job = self.uploads.remove(pos);
                    if let Some(anchor) = job.anchor
                        && anchor.cursor.is_some()
                        && notes.get(job.index).is_some_and(|n| n.editable())
                    {
                        out.changed = Some(job.index);
                        out.change = Some(Change::Text(anchor, value));
                    }
                }
            }
            Action::Menu(index, id, show) => {
                if show {
                    self.menu = Some((index, id));
                } else if self.menu.as_ref() == Some(&(index, id)) {
                    self.menu = None;
                }
            }
            Action::Insert(index, id, cursor) => {
                self.menu = None;
                if let Some(note) = notes.get_mut(index).filter(|n| n.editable())
                    && let Some(file) = note
                        .files()
                        .iter()
                        .find(|f| f.id == id && is_supported_image_attachment(&f.name))
                        .cloned()
                    && let Some(source) = note.source()
                {
                    let anchor = Anchor { source: source.to_owned(), cursor: Some(cursor) };
                    out.change = Some(Change::Images(anchor, vec![file]));
                    out.changed = Some(index);
                }
            }
            Action::Remove(index, id) => {
                self.menu = None;
                if let Some(note) = notes.get_mut(index).filter(|n| n.editable()) {
                    let files = note.files();
                    if let Some(pos) = files.iter().position(|f| f.id == id) {
                        files.remove(pos);
                        self.images.remove(&id);
                        out.change = Some(Change::Remove(id));
                        out.changed = Some(index);
                    }
                }
            }
            #[cfg(not(target_arch = "wasm32"))]
            Action::Copy(index, selected) => {
                if let Some(note) = notes.get_mut(index) {
                    out.task = native::copy(N::KIND, note.files(), selected, i18n, send);
                }
            }
            #[cfg(not(target_arch = "wasm32"))]
            Action::Open(index, id, preview, window) => {
                self.menu = None;
                let Some(note) = notes.get_mut(index) else { return out };
                let target = note.editable().then(rand::random::<u64>);
                if preview
                    && let Some(event) = crate::app::chat_image_preview::open_note(
                        N::KIND,
                        &inline::preview_files(note),
                        &id,
                        window,
                        target,
                    )
                {
                    self.preview_target = target.map(|target| (target, index));
                    out.preview = Some(event);
                } else if let Some(file) = note.files().iter().find(|f| f.id == id).cloned() {
                    out.task =
                        Task::perform(native::open(N::KIND, file, preview, i18n), move |result| {
                            send(Action::Opened(result))
                        });
                }
            }
            Action::Opened(Ok(downloaded)) => out.downloaded = downloaded,
            Action::Opened(Err(error)) => out.error = Some(error),
            #[cfg(not(target_arch = "wasm32"))]
            Action::Pick(index, cursor)
            | Action::Drop(index, _, cursor)
            | Action::Paste(index, cursor) => {
                let Some(note) = notes.get_mut(index).filter(|n| n.editable()) else { return out };
                let remaining = MAX_FILES.saturating_sub(note.files().len());
                if let Some(job) = self.uploads.iter_mut().find(|job| job.index == index) {
                    if let (Action::Drop(_, path, _), Some(paths)) = (action, &mut job.paths) {
                        if !paths.contains(&path) {
                            if paths.len() < remaining {
                                paths.push(path);
                            } else {
                                out.error = Some(i18n.__("每条记录最多添加 100 个附件").into());
                            }
                        }
                    } else {
                        out.error = Some(i18n.__("请等待当前附件上传完成").into());
                    }
                    return out;
                }
                if remaining == 0 && !matches!(action, Action::Paste(..)) {
                    out.error = Some(i18n.__("每条记录最多添加 100 个附件").into());
                    return out;
                }
                let anchor = note.source().map(|s| Anchor { source: s.to_owned(), cursor });
                let request = rand::random();
                // Iced delivers one event per dropped file. Group a gesture before reading files.
                let paths = if let Action::Drop(_, path, _) = action {
                    out.task = crate::app::message::after(
                        std::time::Duration::from_millis(80),
                        send(Action::Flush(request)),
                    );
                    Some(vec![path])
                } else {
                    let source = if matches!(action, Action::Paste(..)) {
                        native::Source::Paste(
                            note.files().iter().map(|file| file.name.clone()).collect(),
                        )
                    } else {
                        native::Source::Pick
                    };
                    out.task = native::upload(N::KIND, request, source, remaining, i18n, send);
                    None
                };
                self.uploads.push(Upload { request, index, progress: None, paths, anchor });
            }
            #[cfg(not(target_arch = "wasm32"))]
            Action::Flush(request) => {
                let Some(job) = self.uploads.iter_mut().find(|job| job.request == request) else {
                    return out;
                };
                let Some(paths) = job.paths.take() else { return out };
                let Some(note) = notes.get_mut(job.index).filter(|n| n.editable()) else {
                    self.uploads.retain(|job| job.request != request);
                    return out;
                };
                let remaining = MAX_FILES.saturating_sub(note.files().len());
                out.task = native::upload(
                    N::KIND,
                    request,
                    native::Source::Drop(paths),
                    remaining,
                    i18n,
                    send,
                );
            }
            Action::Progress(request, progress) => {
                if let Some(job) = self.uploads.iter_mut().find(|job| job.request == request) {
                    job.progress = Some(progress);
                }
            }
            Action::Finished(request, mut uploaded, error) => {
                let Some(pos) = self.uploads.iter().position(|job| job.request == request) else {
                    return out;
                };
                let job = self.uploads.remove(pos);
                let index = job.index;
                out.error = error;
                if !uploaded.is_empty()
                    && let Some(note) = notes.get_mut(index).filter(|n| n.editable())
                {
                    let files = note.files();
                    if files.len() + uploaded.len() > MAX_FILES {
                        out.error = Some(i18n.__("每条记录最多添加 100 个附件").into());
                    } else {
                        if let Some(anchor) = job.anchor {
                            let images: Vec<_> = uploaded
                                .iter()
                                .filter(|file| is_supported_image_attachment(&file.name))
                                .cloned()
                                .collect();
                            if !images.is_empty() {
                                out.change = Some(Change::Images(anchor, images));
                            }
                        }
                        files.append(&mut uploaded);
                        out.changed = Some(index);
                    }
                }
            }
            #[cfg(target_arch = "wasm32")]
            _ => {}
        }
        out
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod native;

#[cfg(test)]
mod tests;
