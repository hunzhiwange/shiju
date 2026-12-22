use super::*;
use desktop_editor::components::markdown_editor::MarkdownFormat;
use iced::widget::{button, image, sensor, text};
use pulldown_cmark::{Event, Parser, Tag};

pub(in crate::app::resource_tabs) const PREFIX: &str = "note-attachment://";

pub(in crate::app::resource_tabs) fn images(
    source: &str,
) -> impl Iterator<Item = (std::ops::Range<usize>, String)> + '_ {
    let mut end = 0;
    Parser::new(source).into_offset_iter().filter_map(move |(event, range)| {
        if range.start < end {
            return None;
        }
        let Event::Start(Tag::Image { dest_url, .. }) = event else { return None };
        let id = dest_url.strip_prefix(PREFIX)?;
        end = range.end;
        Some((range, id.to_owned()))
    })
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) fn preview_files(note: &mut impl Note) -> Vec<Attachment> {
    // Match the task detail gallery: first occurrence in the body, then unlinked files.
    let mut order = std::collections::HashMap::new();
    if let Some(source) = note.source() {
        for (position, (_, id)) in images(source).enumerate() {
            order.entry(id).or_insert(position);
        }
    }
    let mut files = note.files().clone();
    files.sort_by_key(|file| order.get(&file.id).copied().unwrap_or(usize::MAX));
    files
}

pub(in crate::app::resource_tabs) fn paste(key: &text_editor::KeyPress) -> bool {
    !cfg!(target_arch = "wasm32")
        && matches!(key.status, text_editor::Status::Focused { .. })
        && (key.modifiers.command() || key.modifiers.control())
        && !key.modifiers.alt()
        && !key.modifiers.shift()
        && matches!(key.key.as_ref(),iced::keyboard::Key::Character(c) if c.eq_ignore_ascii_case("v"))
}

pub(super) struct Anchor {
    pub source: String,
    pub cursor: Option<text_editor::Cursor>,
}

impl Anchor {
    fn restore(&self, editor: &mut text_editor::Content) {
        let Some(mut cursor) = self.cursor else {
            editor.perform(text_editor::Action::Move(text_editor::Motion::DocumentEnd));
            return;
        };
        let current = editor.text();
        if current != self.source {
            // Keep new typing intact, including when the old selection has changed.
            cursor.selection = None;
            let mut offset = self
                .source
                .split_inclusive('\n')
                .take(cursor.position.line)
                .map(str::len)
                .sum::<usize>()
                + cursor.position.column;
            offset = offset.min(self.source.len());
            let Some(prefix) = self.source.get(..offset) else { return };
            if !current.starts_with(prefix) {
                let suffix = &self.source[offset..];
                let before = current.strip_suffix(suffix).unwrap_or(&current);
                cursor.position = text_editor::Position {
                    line: before.matches('\n').count(),
                    column: before.rsplit('\n').next().unwrap_or_default().len(),
                };
            }
        }
        editor.move_to(cursor);
    }
}

pub(super) enum Change {
    Images(Anchor, Vec<Attachment>),
    Text(Anchor, String),
    Remove(String),
}

impl Outcome {
    pub(in crate::app::resource_tabs) fn apply(
        &mut self,
        source: &mut String,
        editor: Option<&mut text_editor::Content>,
    ) -> bool {
        let Some(change) = self.change.take() else { return false };
        let mut temporary;
        let editor = match editor {
            Some(editor) => editor,
            None => {
                temporary = text_editor::Content::with_text(source);
                &mut temporary
            }
        };
        let mut preview = false;
        match change {
            Change::Images(anchor, files) => {
                preview = *source == anchor.source;
                anchor.restore(editor);
                for file in files {
                    MarkdownFormat::insert_image(
                        editor,
                        &file.name,
                        &format!("{PREFIX}{}", file.id),
                    );
                }
            }
            Change::Text(anchor, value) => {
                anchor.restore(editor);
                editor.perform(text_editor::Action::Edit(text_editor::Edit::Paste(value.into())));
            }
            Change::Remove(id) => {
                let ranges: Vec<_> = images(source)
                    .filter_map(|(range, found)| (found == id).then_some(range))
                    .collect();
                if ranges.is_empty() {
                    return false;
                }
                for range in ranges.into_iter().rev() {
                    source.replace_range(range, "");
                }
                *editor = text_editor::Content::with_text(source);
            }
        }
        *source = editor.text();
        preview
    }
}

impl State {
    pub(in crate::app::resource_tabs) fn picture(
        &self,
        index: usize,
        file: &Attachment,
        send: SendAction,
    ) -> Element<'static, Message> {
        let id = file.id.clone();
        let open = send(Action::Open(index, id.clone(), true, None));
        let preview: Element<'static, Message> = match self.images.get(&id) {
            Some(Some(handle)) => button(
                image(handle.clone())
                    .width(Length::Shrink)
                    .height(Length::Shrink)
                    .content_fit(iced::ContentFit::ScaleDown),
            )
            .style(|theme, status| {
                let mut style = button::text(theme, status);
                style.border = iced::Border {
                    color: theme.palette().text.scale_alpha(0.18),
                    width: 1.0,
                    ..Default::default()
                };
                style
            })
            .padding(1)
            .on_press(open)
            .into(),
            _ => button(text(file.name.clone()).size(14))
                .style(button::text)
                .padding(4)
                .on_press(open)
                .into(),
        };
        sensor(preview)
            .key(id.clone())
            .on_show(move |_| send(Action::Load(index, id.clone())))
            .into()
    }
}
