use iced::{Task, Theme};
use iced_code_editor::i18n::Language;
use crate::components::editor::Editor;
pub use crate::components::preview_panel::view::options::{EditorOption, EditorPopover};
#[derive(Debug, Clone)]
pub enum EditorMessage {
    #[cfg(not(target_arch = "wasm32"))]
    InstallLsp(desktop_lsp::install::Server),
    #[cfg(not(target_arch = "wasm32"))]
    CopyLspCommand(desktop_lsp::install::Server),
    #[cfg(not(target_arch = "wasm32"))]
    ClearCopiedLspCommand(u64),
    #[cfg(not(target_arch = "wasm32"))]
    LspInstalled(Result<(), desktop_i18n::format::Message>),
    #[cfg(not(target_arch = "wasm32"))]
    LspInstallationStatus(Vec<desktop_lsp::install::Server>),
    TogglePopover(EditorPopover),
    ClosePopover,
    SetOption(EditorOption, bool),
    SetIndentStyle(iced_code_editor::IndentStyle),
    ToggleSettings,

    OpenSearch,

    OpenReplace,

    CloseSearch,

    FontChanged(String),

    FontSizePreview(f32),
    LineHeightPreview(f32),
    CommitMetrics,
    CommitMetricsDue(u64),

    LanguageChanged(Language),

    ThemeChanged(Theme),

    ToggleFollowSystemTheme(bool),
    FileTreeLeftChanged(bool),

    ToggleAutoLineHeight(bool),

    ConfigSaved(Result<(), String>),

    Undo,

    Redo,

    Copy,

    Cut,

    Paste,

    ClipboardContentReceived(Option<String>),

    ClipboardContentForTab(iced::widget::Id, String),

    Delete,
}


#[derive(Debug, Clone)]
pub enum Event {
    Preview(iced_code_editor::Message),
    Message(EditorMessage),
}

pub fn update(
    editor: Option<&mut Editor>,
    popover: &mut Option<EditorPopover>,
    show_settings: &mut bool,
    message: EditorMessage,
) -> Task<Event> {
    match message {
        EditorMessage::SetOption(option, enabled) => {
            if let Some(editor) = editor
            {
                option.set(&mut editor.inner, enabled);
            }
            Task::none()
        }
        EditorMessage::SetIndentStyle(style) => {
            if let Some(editor) = editor
            {
                editor.inner.set_indent_style(style);
            }
            Task::none()
        }

        EditorMessage::ClosePopover => {
            *popover = None;
            Task::none()
        }
        EditorMessage::OpenSearch => {
            *show_settings = false;
            if let Some(editor) = editor
            {
                return editor.open_search_dialog().map(|e| {
                    Event::Preview(e)
                });
            }
            Task::none()
        }

        EditorMessage::OpenReplace => {
            *show_settings = false;
            if let Some(editor) = editor
            {
                return editor.open_search_replace_dialog().map(|e| {
                    Event::Preview(e)
                });
            }
            Task::none()
        }

        EditorMessage::CloseSearch => {
            if let Some(editor) = editor
            {
                return editor.close_search_dialog().map(|e| {
                    Event::Preview(e)
                });
            }
            Task::none()
        }

        EditorMessage::FontChanged(_) => Task::none(),

        EditorMessage::Undo => {
            if let Some(editor) = editor
            {
                return editor.inner.update(&iced_code_editor::Message::Undo).map(|e| {
                    Event::Preview(e)
                });
            }
            Task::none()
        }

        EditorMessage::Redo => {
            if let Some(editor) = editor
            {
                return editor.inner.update(&iced_code_editor::Message::Redo).map(|e| {
                    Event::Preview(e)
                });
            }
            Task::none()
        }

        EditorMessage::Copy => {
            if let Some(editor) = editor
            {
                return editor.inner.update(&iced_code_editor::Message::Copy).map(|e| {
                    Event::Preview(e)
                });
            }
            Task::none()
        }

        EditorMessage::Cut => {
            if let Some(editor) = editor
            {
                let _ = editor.inner.update(&iced_code_editor::Message::Copy);
                return editor.inner.update(&iced_code_editor::Message::DeleteSelection).map(
                    |e| {
                        Event::Preview(e)
                    },
                );
            }
            Task::none()
        }

        EditorMessage::Paste => iced::clipboard::read()
            .map(|content| Event::Message(EditorMessage::ClipboardContentReceived(content))),

        EditorMessage::ClipboardContentReceived(Some(content)) => {
            if let Some(editor) = editor
            {
                return editor.inner.update(&iced_code_editor::Message::Paste(content)).map(
                    |e| {
                        Event::Preview(e)
                    },
                );
            }
            Task::none()
        }

        EditorMessage::ClipboardContentReceived(None) => Task::none(),

        EditorMessage::Delete => {
            if let Some(editor) = editor
            {
                return editor.inner.update(&iced_code_editor::Message::DeleteSelection).map(
                    |e| {
                        Event::Preview(e)
                    },
                );
            }
            Task::none()
        }
        message => panic!("cross-domain editor message must be dispatched by the host: {message:?}"),
    }
}

pub fn prepare_message(shutdown: bool, read_only: bool, popover: &mut Option<EditorPopover>, message: &EditorMessage) -> bool {
    if shutdown && !matches!(message, EditorMessage::ConfigSaved(_)) { return false; }
    #[cfg(not(target_arch = "wasm32"))]
    if matches!(
        message,
        EditorMessage::ClearCopiedLspCommand(_)
            | EditorMessage::LspInstalled(_)
            | EditorMessage::LspInstallationStatus(_)
    ) {
        return true;
    }
    if read_only && matches!(message, EditorMessage::OpenReplace | EditorMessage::Undo | EditorMessage::Redo | EditorMessage::Cut | EditorMessage::Paste | EditorMessage::ClipboardContentReceived(_) | EditorMessage::ClipboardContentForTab(..) | EditorMessage::Delete) { return false; }
    if !matches!(message, EditorMessage::TogglePopover(_) | EditorMessage::ClosePopover | EditorMessage::SetOption(_, _) | EditorMessage::SetIndentStyle(_)) { *popover = None; }
    true
}

pub fn toggle_popover(popover: &mut Option<EditorPopover>, has_file: bool, kind: EditorPopover) {
    *popover = if has_file && *popover != Some(kind) { Some(kind) } else { None };
}

#[cfg(test)]
#[path = "editor_tests.rs"]
mod tests;

pub fn open_popover(
    editor: Option<&mut Editor>, popover: &mut Option<EditorPopover>,
    show_context_menu: &mut bool,
    nav_popup: &mut Option<(String, f32, f32, Vec<(String, bool)>)>,
    show_settings: &mut bool,
    #[cfg(not(target_arch = "wasm32"))] overlay: &mut iced_code_editor::LspOverlayState,
    #[cfg(not(target_arch = "wasm32"))] overlay_path: &mut Option<String>,
    kind: EditorPopover,
) -> Task<Event> {
    toggle_popover(popover, editor.is_some(), kind);
    *show_context_menu = false;
    *nav_popup = None;
    *show_settings = false;
    #[cfg(not(target_arch = "wasm32"))] {
        overlay.hover_visible = false;
        overlay.completion_visible = false;
        *overlay_path = None;
    }
    match editor {
        Some(editor) => editor.inner.update(&iced_code_editor::Message::CloseCommandPalette).map(Event::Preview),
        None => Task::none(),
    }
}

pub fn apply_language<'a>(editors: impl Iterator<Item = &'a mut Editor>, modal: &mut iced_code_editor::CodeEditor, language: Language) {
    for editor in editors { editor.set_ui_language(language); }
    modal.set_language(language);
}

pub fn apply_theme<'a>(editors: impl Iterator<Item = &'a mut Editor>, modal: &mut iced_code_editor::CodeEditor, theme: Theme) {
    for editor in editors { editor.set_theme(theme.clone()); }
    modal.set_theme(iced_code_editor::theme::from_iced_theme(&theme));
}
