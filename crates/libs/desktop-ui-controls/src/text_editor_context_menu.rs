use crate::overlays::PointBelowOverlay;
use crate::right_click_area::RightClickArea;
use iced::widget::{Space, button, column, container, operation, row, text, text_editor};
use iced::{Alignment, Background, Border, Color, Element, Length, Point, Task, Theme};
use std::sync::Arc;

mod history;
mod notes;
pub use history::{EditHistory, EditSnapshot, history_shortcut};
pub use notes::{NoteRequest, NoteTarget, editor_note_text, note_items, note_requests};

#[derive(Debug, Clone, Copy, Default)]
pub struct TextEditorContextMenuState {
    pub open: bool,
    pub position: Option<(f32, f32)>,
}

#[derive(Clone)]
pub struct TextEditorContextMenuMessages<'a, Message> {
    pub editor: &'a text_editor::Content,
    pub close: Message,
    pub undo: Option<Message>,
    pub redo: Option<Message>,
    pub copy: Message,
    pub cut: Message,
    pub paste: Message,
    pub delete: Message,
}

#[derive(Clone)]
pub struct CopyTextContextMenuMessages<Message> {
    pub note_text: Option<String>,
    pub close: Message,
    pub copy: Message,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextContextAction {
    Copy,
    Append,
    AddNote(NoteTarget),
    Baidu,
    Google,
    Bing,
}

#[derive(Debug, Clone)]
pub enum TextContextEffect {
    Copy(String),
    Append(String),
    OpenUrl(String),
}

impl TextContextAction {
    pub fn dispatch(self, text: String) -> Option<TextContextEffect> {
        if text.is_empty() {
            return None;
        }
        let base_url = match self {
            Self::Copy => return Some(TextContextEffect::Copy(text)),
            Self::Append => return Some(TextContextEffect::Append(text)),
            Self::AddNote(target) => {
                target.submit(text);
                return None;
            }
            Self::Baidu => "https://www.baidu.com/s?wd=",
            Self::Google => "https://www.google.com/search?q=",
            Self::Bing => "https://www.bing.com/search?q=",
        };
        let query = text.trim();
        (!query.is_empty()).then(|| {
            TextContextEffect::OpenUrl(format!("{base_url}{}", urlencoding::encode(query)))
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SelectionActionOutcome {
    None,
    Copied,
    Cut,
    Deleted,
}

pub fn wrap_with_context_menu<'a, Message: Clone + 'a>(
    i18n: desktop_i18n::I18n,
    content: impl Into<Element<'a, Message>>,
    menu_state: TextEditorContextMenuState,
    on_open: impl Fn(Point) -> Message + 'a,
    messages: TextEditorContextMenuMessages<'a, Message>,
) -> Element<'a, Message> {
    let content: Element<'a, Message> =
        RightClickArea::new(content.into(), Box::new(on_open)).preserve_on_right_click().into();
    let anchor = menu_state.position.unwrap_or_default();
    let show = menu_state.open && menu_state.position.is_some();
    let close_message = messages.close.clone();

    PointBelowOverlay::new(content, context_menu(i18n, messages))
        .show(show)
        .anchor(Point::new(anchor.0, anchor.1))
        .gap(0.0)
        .within_window()
        .context_menu()
        .on_close(close_message)
        .into()
}

pub fn wrap_with_copy_context_menu<'a, Message: Clone + 'a>(
    i18n: desktop_i18n::I18n,
    content: impl Into<Element<'a, Message>>,
    menu_state: TextEditorContextMenuState,
    on_open: impl Fn(Point) -> Message + 'a,
    messages: CopyTextContextMenuMessages<Message>,
) -> Element<'a, Message> {
    let content: Element<'a, Message> =
        RightClickArea::new(content.into(), Box::new(on_open)).preserve_on_right_click().into();
    let anchor = menu_state.position.unwrap_or_default();
    let show = menu_state.open && menu_state.position.is_some();
    let close_message = messages.close.clone();

    PointBelowOverlay::new(content, copy_context_menu(i18n, messages))
        .show(show)
        .anchor(Point::new(anchor.0, anchor.1))
        .gap(0.0)
        .within_window()
        .context_menu()
        .on_close(close_message)
        .into()
}

pub fn open_menu(state: &mut TextEditorContextMenuState, point: Point) {
    state.open = true;
    state.position = Some((point.x, point.y));
}

pub fn close_menu(state: &mut TextEditorContextMenuState) {
    state.open = false;
    state.position = None;
}

pub fn selection_copy_task<Message: Send + 'static>(
    editor: &text_editor::Content,
    editor_id: &iced::widget::Id,
) -> (SelectionActionOutcome, Task<Message>) {
    let selected = editor.selection().unwrap_or_default();

    if selected.is_empty() {
        (SelectionActionOutcome::None, focus_editor_task(editor_id))
    } else {
        (
            SelectionActionOutcome::Copied,
            Task::batch(vec![iced::clipboard::write(selected), focus_editor_task(editor_id)]),
        )
    }
}

pub fn selection_cut_task<Message: Send + 'static>(
    editor: &mut text_editor::Content,
    editor_id: &iced::widget::Id,
) -> (SelectionActionOutcome, Task<Message>) {
    let selected = editor.selection().unwrap_or_default();

    if selected.is_empty() {
        (SelectionActionOutcome::None, focus_editor_task(editor_id))
    } else {
        editor.perform(text_editor::Action::Edit(text_editor::Edit::Backspace));
        (
            SelectionActionOutcome::Cut,
            Task::batch(vec![iced::clipboard::write(selected), focus_editor_task(editor_id)]),
        )
    }
}

pub fn selection_delete_task<Message: Send + 'static>(
    editor: &mut text_editor::Content,
    editor_id: &iced::widget::Id,
) -> (SelectionActionOutcome, Task<Message>) {
    let selected = editor.selection().unwrap_or_default();

    if selected.is_empty() {
        (SelectionActionOutcome::None, focus_editor_task(editor_id))
    } else {
        editor.perform(text_editor::Action::Edit(text_editor::Edit::Backspace));
        (SelectionActionOutcome::Deleted, focus_editor_task(editor_id))
    }
}

pub fn paste_task<Message: Send + 'static>(
    editor_id: &iced::widget::Id,
    on_paste: impl Fn(String) -> Message + Send + 'static,
) -> Task<Message> {
    Task::batch(vec![
        iced::clipboard::read().map(move |content| on_paste(content.unwrap_or_default())),
        focus_editor_task(editor_id),
    ])
}

pub fn focus_editor_task<Message: Send + 'static>(editor_id: &iced::widget::Id) -> Task<Message> {
    operation::focus(editor_id.clone())
}

pub fn paste_action(content: String) -> text_editor::Action {
    text_editor::Action::Edit(text_editor::Edit::Paste(Arc::new(content)))
}

pub(super) fn context_menu<'a, Message: Clone + 'a>(
    i18n: desktop_i18n::I18n,
    messages: TextEditorContextMenuMessages<'a, Message>,
) -> Element<'a, Message> {
    let menu_button = |label: &'static str, shortcut: &'static str, message: Message| {
        button(
            row![
                text(label).size(12),
                Space::new().width(Length::Fill),
                text(shortcut).size(11).style(shortcut_text_style),
            ]
            .align_y(Alignment::Center),
        )
        .width(Length::Fill)
        .style(menu_button_style)
        .on_press(message)
    };
    let mut actions = column![
        menu_button(i18n.__("复制"), copy_shortcut(), messages.copy),
        menu_button(i18n.__("剪切"), cut_shortcut(), messages.cut),
        menu_button(i18n.__("粘贴"), paste_shortcut(), messages.paste),
        menu_button(i18n.__("删除"), "Del", messages.delete),
    ]
    .extend(note_items(i18n, messages.close, move || editor_note_text(messages.editor)))
    .spacing(4)
    .width(Length::Fixed(176.0));
    if let Some(message) = messages.undo {
        actions = actions.push(menu_button(i18n.__("撤销"), undo_shortcut(), message));
    }
    if let Some(message) = messages.redo {
        actions = actions.push(menu_button(i18n.__("重做"), redo_shortcut(), message));
    }

    container(actions).padding(6).style(popover_style).into()
}

#[derive(Clone, Copy)]
pub(crate) enum InputAction {
    Copy,
    Cut,
    Paste,
    SelectAll,
    AddNote(NoteTarget),
}

pub(crate) fn input_menu(
    i18n: desktop_i18n::I18n,
    selected: bool,
    single_line: bool,
    allow_notes: bool,
) -> Element<'static, InputAction> {
    let item = |label: &'static str, shortcut: &'static str, action| {
        button(
            row![
                text(label).size(12),
                Space::new().width(Length::Fill),
                text(shortcut).size(11).style(shortcut_text_style),
            ]
            .align_y(Alignment::Center),
        )
        .width(Length::Fill)
        .height(26)
        .padding([4, 8])
        .style(|theme, status| {
            let mut style = menu_button_style(theme, status);
            if matches!(status, button::Status::Disabled) {
                style.text_color = style.text_color.scale_alpha(0.4);
            }
            style
        })
        .on_press_maybe(action)
    };
    let select_all = if cfg!(target_os = "macos") { "⌘A" } else { "Ctrl+A" };
    let mut items =
        column![item(i18n.__("复制"), copy_shortcut(), selected.then_some(InputAction::Copy)),];
    if single_line {
        items = items
            .push(item(i18n.__("剪切"), cut_shortcut(), selected.then_some(InputAction::Cut)))
            .push(item(i18n.__("粘贴"), paste_shortcut(), Some(InputAction::Paste)))
            .push(item(i18n.__("全选"), select_all, Some(InputAction::SelectAll)));
    }
    for target in NoteTarget::ALL {
        items = items.push(item(
            target.label(i18n),
            "",
            allow_notes.then_some(InputAction::AddNote(target)),
        ));
    }
    container(items.width(Length::Fixed(176.0))).padding(6).style(popover_style).into()
}

fn copy_context_menu<'a, Message: Clone + 'a>(
    i18n: desktop_i18n::I18n,
    messages: CopyTextContextMenuMessages<Message>,
) -> Element<'a, Message> {
    let mut items = column![
        button(row![
            text(i18n.__("复制")).size(12),
            Space::new().width(Length::Fill),
            text(copy_shortcut()).size(11).style(shortcut_text_style),
        ])
        .width(Length::Fill)
        .style(menu_button_style)
        .on_press(messages.copy)
    ];
    if let Some(value) = messages.note_text {
        items = items.extend(note_items(i18n, messages.close, move || value.clone()));
    }
    container(items.width(Length::Fixed(156.0))).padding(6).style(popover_style).into()
}

#[cfg(target_os = "macos")]
fn copy_shortcut() -> &'static str {
    "⌘C"
}

#[cfg(not(target_os = "macos"))]
fn copy_shortcut() -> &'static str {
    "Ctrl+C"
}

#[cfg(target_os = "macos")]
fn cut_shortcut() -> &'static str {
    "⌘X"
}

#[cfg(not(target_os = "macos"))]
fn cut_shortcut() -> &'static str {
    "Ctrl+X"
}

#[cfg(target_os = "macos")]
fn paste_shortcut() -> &'static str {
    "⌘V"
}

#[cfg(not(target_os = "macos"))]
fn paste_shortcut() -> &'static str {
    "Ctrl+V"
}

#[cfg(target_os = "macos")]
pub fn undo_shortcut() -> &'static str {
    "⌘Z"
}

#[cfg(not(target_os = "macos"))]
pub fn undo_shortcut() -> &'static str {
    "Ctrl+Z"
}

#[cfg(target_os = "macos")]
pub fn redo_shortcut() -> &'static str {
    "⇧⌘Z"
}

#[cfg(not(target_os = "macos"))]
pub fn redo_shortcut() -> &'static str {
    "Ctrl+Y"
}

fn shortcut_text_style(theme: &Theme) -> iced::widget::text::Style {
    iced::widget::text::Style { color: Some(theme.palette().text.scale_alpha(0.55)) }
}

pub(super) fn popover_style(theme: &Theme) -> iced::widget::container::Style {
    let palette = theme.extended_palette();
    let is_dark = is_dark_theme(theme);
    let background =
        if is_dark { palette.background.weak.color } else { Color::from_rgb8(0xF3, 0xF4, 0xF6) };
    let border_color = if is_dark {
        palette.background.strong.color
    } else {
        Color::from_rgba8(0x00, 0x00, 0x00, 0.10)
    };

    iced::widget::container::Style {
        background: Some(Background::Color(background)),
        border: Border { radius: 8.0.into(), width: 1.0, color: border_color },
        ..Default::default()
    }
}

pub(super) fn menu_button_style(theme: &Theme, status: button::Status) -> button::Style {
    let palette = theme.extended_palette();
    let is_dark = is_dark_theme(theme);
    let hover = if is_dark {
        palette.background.strong.color.scale_alpha(0.65)
    } else {
        Color::from_rgba8(0x00, 0x00, 0x00, 0.06)
    };
    let pressed = if is_dark {
        theme.palette().primary.scale_alpha(0.28)
    } else {
        theme.palette().primary.scale_alpha(0.14)
    };

    let background = match status {
        button::Status::Hovered => Some(Background::Color(hover)),
        button::Status::Pressed => Some(Background::Color(pressed)),
        _ => None,
    };

    button::Style {
        background,
        text_color: theme.palette().text,
        border: Border { radius: 6.0.into(), width: 0.0, color: Color::TRANSPARENT },
        ..Default::default()
    }
}

pub(super) fn is_dark_theme(theme: &Theme) -> bool {
    let background = theme.palette().background;
    background.r + background.g + background.b < 1.5
}
