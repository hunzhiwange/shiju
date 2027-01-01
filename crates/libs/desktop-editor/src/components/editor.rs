use desktop_ui_controls::text_editor_context_menu::NoteTarget;
use iced::{Element, Task};
use iced_code_editor::{CodeEditor, ContextMenuEntry, i18n, theme};

use super::markdown_editor::{PreviewDocument, is_markdown_extension, parse_preview};

mod focus_view;

pub const APP_CONTEXT_MENU_INSERT_SELECTION: &str = "app.insert_selection";
pub const APP_CONTEXT_MENU_INSERT_SELECTION_POSITIONS: &str =
    "app.insert_selection_positions";

pub struct Editor {
    pub inner: CodeEditor,

    #[cfg(not(target_arch = "wasm32"))]
    lsp_attached: bool,

    preview_context_menu_configured: bool,
    markdown_preview: Option<(String, PreviewDocument)>,
    composing: bool,
}

impl Editor {
    pub fn new(content: &str, syntax: &str) -> Self {
        let mut inner = CodeEditor::new(content, syntax);
        inner.set_show_whitespace(false);
        inner.set_minimap_enabled(true);
        Self {
            inner,
            #[cfg(not(target_arch = "wasm32"))]
            lsp_attached: false,
            preview_context_menu_configured: false,
            markdown_preview: None,
            composing: false,
        }
    }

    pub fn update_input(
        &mut self,
        event: &iced_code_editor::Message,
    ) -> Task<iced_code_editor::Message> {
        use iced_code_editor::Message;

        match event {
            Message::ImePreedit(text, _) => self.composing = !text.is_empty(),
            Message::ImeOpened
            | Message::ImeClosed
            | Message::ImeCommit(_)
            | Message::CanvasFocusLost => self.composing = false,
            Message::MouseClick(_) | Message::DoubleClick(_) | Message::TripleClick(_) => {
                if self.composing {
                    self.composing = false;
                    let _ = self.inner.update(&Message::ImeClosed);
                }
                self.inner.reset_focus_lock();
            }
            _ => {}
        }
        self.inner.update(event)
    }

    pub fn lose_focus(&mut self) {
        self.composing = false;
        self.inner.lose_focus();
    }

    pub fn content(&self) -> String {
        self.inner.content()
    }

    pub fn note_text(&self) -> String {
        self.inner.selected_text().filter(|text| !text.is_empty()).unwrap_or_else(|| self.content())
    }

    pub fn supports_markdown_preview(&self) -> bool {
        is_markdown_extension(self.inner.syntax())
    }

    pub fn markdown_preview(&self) -> Option<(&str, &PreviewDocument)> {
        self.markdown_preview.as_ref().map(|(source, document)| (source.as_str(), document))
    }

    pub fn toggle_markdown_preview(&mut self) {
        if self.markdown_preview.take().is_none() && self.supports_markdown_preview() {
            let source = self.content();
            let document = parse_preview(&source);
            self.markdown_preview = Some((source, document));
            self.lose_focus();
        }
    }

    pub fn toggle_markdown_task(&mut self, toggle: super::markdown_editor::TaskToggle) -> bool {
        let Some((source, document)) = &mut self.markdown_preview else {
            return false;
        };
        if self.inner.content() != *source {
            return false;
        }
        let Some(offset) = toggle.offset(source) else {
            return false;
        };
        // Apply a single undoable edit without resetting the source editor.
        let prefix = &source[..offset];
        let line = prefix.bytes().filter(|&byte| byte == b'\n').count() as u32;
        let character = prefix.rsplit('\n').next().unwrap_or_default().chars().count() as u32;
        let range = iced_code_editor::LspRange {
            start: iced_code_editor::LspPosition { line, character },
            end: iced_code_editor::LspPosition { line, character: character + 1 },
        };
        let edit = iced_code_editor::LspTextChange { range, text: toggle.marker().into() };
        if !self.inner.apply_lsp_text_edits(&[edit]) {
            return false;
        }
        source.replace_range(offset..offset + 1, toggle.marker());
        *document = parse_preview(source);
        true
    }

    pub fn close_markdown_preview(&mut self) {
        self.markdown_preview = None;
    }

    pub fn set_font(&mut self, font: iced::Font) {
        self.inner.set_font(font);
    }

    pub fn set_font_size(&mut self, size: f32) {
        self.inner.set_font_size(size, true);
    }

    pub fn set_line_height(&mut self, height: f32) {
        self.inner.set_line_height(height);
    }

    pub fn set_theme(&mut self, theme: iced::Theme) {
        self.inner.set_theme(theme::from_iced_theme(&theme));
    }

    pub fn set_ui_language(&mut self, language: i18n::Language) {
        self.inner.set_language(language);
        if self.preview_context_menu_configured {
            self.inner.set_custom_context_menu_entries(preview_context_menu_entries(
                match language {
                    i18n::Language::ChineseSimplified => {
                        config_ui::DesktopLocale::SimplifiedChinese
                    }
                    _ => config_ui::DesktopLocale::English,
                },
            ));
        }
    }

    pub fn configure_preview_context_menu(
        &mut self,
        locale: config_ui::DesktopLocale,
        reveal_in_file_manager_enabled: bool,
    ) {
        self.preview_context_menu_configured = true;
        self.inner.set_custom_context_menu_entries(preview_context_menu_entries(locale));
        self.inner.set_default_context_menu_enabled(true);
        self.inner.set_reveal_in_file_manager_enabled(reveal_in_file_manager_enabled);
    }

    pub fn can_undo(&self) -> bool {
        self.inner.can_undo()
    }

    pub fn can_redo(&self) -> bool {
        self.inner.can_redo()
    }

    pub fn set_line_numbers_enabled(&mut self, enabled: bool) {
        self.inner.set_line_numbers_enabled(enabled);
    }

    pub fn set_search_replace_enabled(&mut self, enabled: bool) {
        self.inner.set_search_replace_enabled(enabled);
    }

    pub fn open_search_dialog(&mut self) -> Task<iced_code_editor::Message> {
        self.inner.open_search_dialog()
    }

    pub fn open_search_replace_dialog(&mut self) -> Task<iced_code_editor::Message> {
        self.inner.open_search_replace_dialog()
    }

    pub fn close_search_dialog(&mut self) -> Task<iced_code_editor::Message> {
        self.inner.close_search_dialog()
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn attach_lsp(
        &mut self,
        client: Box<dyn iced_code_editor::LspClient>,
        document: iced_code_editor::LspDocument,
    ) {
        self.inner.attach_lsp(client, document);
        self.lsp_attached = true;
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn lsp_open_document(&mut self, document: iced_code_editor::LspDocument) {
        self.inner.lsp_open_document(document);
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn detach_lsp(&mut self) {
        self.inner.detach_lsp();
        self.lsp_attached = false;
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn has_lsp_attached(&self) -> bool {
        self.lsp_attached
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn lsp_did_save(&mut self) {
        self.inner.lsp_did_save();
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn lsp_flush_pending_changes(&mut self) {
        self.inner.lsp_flush_pending_changes();
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn lsp_request_completion(&mut self) {
        self.inner.lsp_request_completion();
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn lsp_request_hover_at_position(
        &mut self,
        position: iced_code_editor::LspPosition,
    ) -> bool {
        self.inner.lsp_request_hover_at_position(position)
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn lsp_hover_anchor_at_point(
        &self,
        point: iced::Point,
    ) -> Option<(iced_code_editor::LspPosition, iced::Point)> {
        self.inner.lsp_hover_anchor_at_point(point)
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn lsp_request_definition_at(&mut self, point: iced::Point) -> bool {
        self.inner.lsp_request_definition_at(point)
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn set_lsp_auto_flush(&mut self, enabled: bool) {
        self.inner.set_lsp_auto_flush(enabled);
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn cursor_screen_position(&self) -> Option<iced::Point> {
        self.inner.cursor_screen_position()
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn cursor_position(&self) -> (usize, usize) {
        self.inner.cursor_position()
    }

    pub fn content_view<'a, Message>(
        &'a self,
        on_event: impl Fn(iced_code_editor::Message) -> Message + 'a,
    ) -> Element<'a, Message, iced::Theme, iced::Renderer>
    where
        Message: Clone + 'static,
    {
        focus_view::view(self).map(on_event)
    }
}

fn preview_context_menu_entries(
    locale: config_ui::DesktopLocale,
) -> Vec<ContextMenuEntry> {
    let i18n = desktop_i18n::I18n::new(locale);
    let insert_selection = i18n.__("插入选择到聊天");
    let insert_positions = i18n.__("插入选区位置信息");

    let mut entries = vec![
        ContextMenuEntry::item(APP_CONTEXT_MENU_INSERT_SELECTION, insert_selection),
        ContextMenuEntry::item(APP_CONTEXT_MENU_INSERT_SELECTION_POSITIONS, insert_positions),
    ];
    entries.extend(note_context_menu_entries(i18n));
    entries
}

pub fn note_context_menu_entries(i18n: desktop_i18n::I18n) -> Vec<ContextMenuEntry> {
    NoteTarget::ALL
        .into_iter()
        .map(|target| ContextMenuEntry::item(target.editor_action(), target.label(i18n)))
        .collect()
}
