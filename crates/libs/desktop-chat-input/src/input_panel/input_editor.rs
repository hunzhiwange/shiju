//! 输入编辑器组件模块
//!
//! 本模块负责构建和管理聊天输入界面的文本编辑器组件。它基于 Iced 框架的 `text_editor` 组件，
//! 提供了智能的键盘绑定、自适应高度调整、文件搜索导航以及 @ 提及高亮等功能。
//!
//! # 主要功能
//!
//! - **自适应高度**：根据换行后的实际内容调整聊天编辑器高度
//! - **智能键盘绑定**：支持普通输入模式和文件搜索模式的不同键盘行为
//! - **文件搜索导航**：在文件搜索激活时，支持上下箭头、Enter、Tab 和 Escape 键导航
//! - **快捷发送**：在普通模式下按 Enter 键发送消息（不按任何修饰键）
//! - **提及高亮**：使用自定义高亮器识别和格式化 @ 提及
//!
//! # 使用示例
//!
//! ```rust,ignore
//! use desktop_chat_input::input_panel::input_editor::build_input_editor;
//!
//! // 宿主传入 EditorState、内容与主题样式。
//! ```

use std::cell::Cell;
use std::rc::Rc;

use iced::advanced::text::highlighter::{Highlighter, PlainText};
use iced::widget::{TextEditor, button, column, container, text, text_editor};
use iced::{Background, Border, Color, Element, Length, Padding, Pixels, Theme};

use desktop_editor::components::input_mention_highlighter::{
    MentionHighlighter, Settings as MentionHighlightSettings, mention_format,
};

use super::slice_message::Message;
use desktop_ui_controls::overlays::PointBelowOverlay;
use desktop_ui_controls::right_click_area::RightClickArea;
use desktop_ui_controls::text_editor_key_repeat::{
    repeatable_text_editor, repeatable_text_editor_binding,
};

mod viewport;

const CHAT_TEXT_SIZE: Pixels = Pixels(16.0);
const CHAT_LINE_PIXELS: f32 = 26.0;
const CHAT_LINE_HEIGHT: iced::widget::text::LineHeight =
    iced::widget::text::LineHeight::Absolute(Pixels(CHAT_LINE_PIXELS));
const CHAT_MAX_VISIBLE_LINES: usize = 11;
const CHAT_PADDING: Padding = Padding { top: 11.0, right: 25.0, bottom: 6.0, left: 16.0 };
const CHAT_MIN_HEIGHT: f32 =
    INPUT_MIN_LINES as f32 * CHAT_LINE_PIXELS + CHAT_PADDING.top + CHAT_PADDING.bottom;
const CHAT_MAX_HEIGHT: f32 =
    CHAT_MAX_VISIBLE_LINES as f32 * CHAT_LINE_PIXELS + CHAT_PADDING.top + CHAT_PADDING.bottom;

/// 输入框最小显示行数
///
/// 即使输入内容为空或只有一行，编辑器也会至少显示 3 行高度，
/// 以提供舒适的输入空间。
pub const INPUT_MIN_LINES: usize = 3;

/// 输入框最大显示行数
///
/// 当输入内容超过此行数时，编辑器高度不再增加，内容将在内部滚动显示。
/// 限制最大高度可以避免输入框占用过多界面空间。
pub const INPUT_MAX_LINES: usize = 8;

/// 单行文本的高度（像素）
///
/// 用于计算编辑器的总高度。该值应与字体大小和行间距相匹配。
pub const INPUT_LINE_HEIGHT: f32 = 20.0;

/// 输入框垂直方向的内边距（像素）
///
/// 应用于编辑器内容区域的顶部和底部内边距，确保文本不会紧贴边缘。
pub const INPUT_VERTICAL_PADDING: f32 = 4.0;
pub const INPUT_HORIZONTAL_PADDING: f32 = 16.0;

fn composer_editor_layout<'a, H: Highlighter, M: Clone + 'a>(
    editor: TextEditor<'a, H, M>,
) -> TextEditor<'a, H, M> {
    editor
        .size(CHAT_TEXT_SIZE)
        .line_height(CHAT_LINE_HEIGHT)
        .height(Length::Shrink)
        .min_height(INPUT_MIN_LINES as f32 * CHAT_LINE_PIXELS)
        .padding(CHAT_PADDING)
        .wrapping(text::Wrapping::WordOrGlyph)
}

/// The same editable area and scrolling used by the LLM composer, with caller-owned actions.
pub struct ComposerEditor<'a> {
    content: &'a text_editor::Content,
    page_lines: Rc<Cell<usize>>,
    fill_height: bool,
}

impl<'a> ComposerEditor<'a> {
    pub fn new(content: &'a text_editor::Content) -> Self {
        Self { content, page_lines: Rc::new(Cell::new(CHAT_MAX_VISIBLE_LINES - 1)), fill_height: false }
    }

    pub fn fill_height(mut self) -> Self {
        self.fill_height = true;
        self
    }

    pub fn plain_field<M: Clone + 'a>(
        &self,
        appearance: &super::composer::ComposerAppearance<'_>,
        requesting: bool,
    ) -> TextEditor<'a, PlainText, M> {
        self.field(text_editor(self.content), appearance, requesting)
    }

    pub fn field<H: Highlighter, M: Clone + 'a>(
        &self,
        editor: TextEditor<'a, H, M>,
        appearance: &super::composer::ComposerAppearance<'_>,
        requesting: bool,
    ) -> TextEditor<'a, H, M> {
        let chrome = appearance.chrome.clone();
        composer_editor_layout(editor).style(move |theme, _| {
            super::surface_styles::chat_editor_style(theme, requesting, Some(&chrome))
        })
    }

    pub fn key_binding<
        M: 'a,
        F: Fn(text_editor::KeyPress) -> Option<text_editor::Binding<M>> + 'a,
    >(
        &self,
        binding: F,
    ) -> impl Fn(text_editor::KeyPress) -> Option<text_editor::Binding<M>> + 'a + use<'a, M, F>
    {
        let page_lines = Rc::clone(&self.page_lines);
        repeatable_text_editor_binding(self.content, move |press| {
            binding(press).map(|binding| viewport::fit_page_motion(binding, page_lines.get()))
        })
    }

    pub fn view<M: 'a>(self, editor: Element<'a, M>) -> Element<'a, M> {
        viewport::composer_viewport(self.content, editor, self.page_lines, self.fill_height)
    }
}

pub fn composer_editor<'a, Message: Clone + 'a>(
    content: &'a text_editor::Content,
) -> (TextEditor<'a, PlainText, Message>, f32) {
    let lines = content.text().split('\n').count().clamp(INPUT_MIN_LINES, INPUT_MAX_LINES);
    let height = lines as f32 * INPUT_LINE_HEIGHT + INPUT_VERTICAL_PADDING * 2.0;
    let editor = repeatable_text_editor(content)
        .size(14.0)
        .padding([INPUT_VERTICAL_PADDING, INPUT_HORIZONTAL_PADDING])
        .height(Length::Fixed(height))
        .style(|theme, status| super::surface_styles::editor_style(theme, status, false, None));
    (editor, height)
}

#[cfg(target_arch = "wasm32")]
pub fn binding_from_key_press(
    app: &EditorState,
    kp: iced::widget::text_editor::KeyPress,
) -> Option<iced::widget::text_editor::Binding<Message>> {
    if !matches!(kp.status, iced::widget::text_editor::Status::Focused { .. }) {
        return None;
    }
    if app.show_slash_palette {
        match kp.key {
            iced::keyboard::Key::Named(iced::keyboard::key::Named::ArrowUp) => {
                Some(iced::widget::text_editor::Binding::Custom(Message::SlashPaletteNavigateUp))
            }
            iced::keyboard::Key::Named(iced::keyboard::key::Named::ArrowDown) => {
                Some(iced::widget::text_editor::Binding::Custom(Message::SlashPaletteNavigateDown))
            }
            iced::keyboard::Key::Named(iced::keyboard::key::Named::Tab) => {
                Some(iced::widget::text_editor::Binding::Custom(Message::SlashPaletteSelectCurrent))
            }
            iced::keyboard::Key::Named(iced::keyboard::key::Named::Escape) => {
                Some(iced::widget::text_editor::Binding::Custom(Message::SlashPaletteClosed))
            }
            _ => iced::widget::text_editor::Binding::from_key_press(kp),
        }
    } else if app.show_file_search {
        match kp.key {
            iced::keyboard::Key::Named(iced::keyboard::key::Named::ArrowUp) => {
                Some(iced::widget::text_editor::Binding::Custom(Message::FileSearchNavigateUp))
            }
            iced::keyboard::Key::Named(iced::keyboard::key::Named::ArrowDown) => {
                Some(iced::widget::text_editor::Binding::Custom(Message::FileSearchNavigateDown))
            }
            iced::keyboard::Key::Named(iced::keyboard::key::Named::Tab) => {
                Some(iced::widget::text_editor::Binding::Custom(Message::FileSearchSelectCurrent))
            }
            iced::keyboard::Key::Named(iced::keyboard::key::Named::Escape) => {
                Some(iced::widget::text_editor::Binding::Custom(Message::FileSearchInputChanged(
                    String::new(),
                )))
            }
            _ => iced::widget::text_editor::Binding::from_key_press(kp),
        }
    } else if matches!(&kp.key, iced::keyboard::Key::Character(c) if c.eq_ignore_ascii_case("v"))
        && (kp.modifiers.control() || kp.modifiers.command())
        && !kp.modifiers.alt()
    {
        Some(iced::widget::text_editor::Binding::Custom(Message::PasteIntoInput))
    } else if matches!(kp.key, iced::keyboard::Key::Named(iced::keyboard::key::Named::Enter))
        && (kp.modifiers.is_empty() || kp.modifiers.control() || kp.modifiers.command())
    {
        // The web IME bridge filters Enter used to confirm composition.
        Some(iced::widget::text_editor::Binding::Custom(Message::SendPressed))
    } else {
        iced::widget::text_editor::Binding::from_key_press(kp)
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub fn binding_from_key_press(
    app: &EditorState,
    kp: iced::widget::text_editor::KeyPress,
) -> Option<iced::widget::text_editor::Binding<Message>> {
    if !matches!(kp.status, iced::widget::text_editor::Status::Focused { .. }) {
        return None;
    }
    if app.show_slash_palette {
        match kp.key {
            iced::keyboard::Key::Named(iced::keyboard::key::Named::ArrowUp) => {
                Some(iced::widget::text_editor::Binding::Custom(Message::SlashPaletteNavigateUp))
            }
            iced::keyboard::Key::Named(iced::keyboard::key::Named::ArrowDown) => {
                Some(iced::widget::text_editor::Binding::Custom(Message::SlashPaletteNavigateDown))
            }
            iced::keyboard::Key::Named(iced::keyboard::key::Named::Enter) => {
                if !kp.modifiers.shift()
                    && !kp.modifiers.control()
                    && !kp.modifiers.alt()
                    && !kp.modifiers.command()
                {
                    Some(iced::widget::text_editor::Binding::Custom(
                        Message::SlashPaletteSelectCurrent,
                    ))
                } else {
                    iced::widget::text_editor::Binding::from_key_press(kp)
                }
            }
            iced::keyboard::Key::Named(iced::keyboard::key::Named::Tab) => {
                Some(iced::widget::text_editor::Binding::Custom(Message::SlashPaletteSelectCurrent))
            }
            iced::keyboard::Key::Named(iced::keyboard::key::Named::Escape) => {
                Some(iced::widget::text_editor::Binding::Custom(Message::SlashPaletteClosed))
            }
            _ => iced::widget::text_editor::Binding::from_key_press(kp),
        }
    } else if app.show_file_search {
        match kp.key {
            iced::keyboard::Key::Named(iced::keyboard::key::Named::ArrowUp) => {
                Some(iced::widget::text_editor::Binding::Custom(Message::FileSearchNavigateUp))
            }
            iced::keyboard::Key::Named(iced::keyboard::key::Named::ArrowDown) => {
                Some(iced::widget::text_editor::Binding::Custom(Message::FileSearchNavigateDown))
            }
            iced::keyboard::Key::Named(iced::keyboard::key::Named::Enter) => {
                if !kp.modifiers.shift()
                    && !kp.modifiers.control()
                    && !kp.modifiers.alt()
                    && !kp.modifiers.command()
                {
                    Some(iced::widget::text_editor::Binding::Custom(
                        Message::FileSearchSelectCurrent,
                    ))
                } else {
                    iced::widget::text_editor::Binding::from_key_press(kp)
                }
            }
            iced::keyboard::Key::Named(iced::keyboard::key::Named::Tab) => {
                Some(iced::widget::text_editor::Binding::Custom(Message::FileSearchSelectCurrent))
            }
            iced::keyboard::Key::Named(iced::keyboard::key::Named::Escape) => {
                Some(iced::widget::text_editor::Binding::Custom(Message::FileSearchInputChanged(
                    String::new(),
                )))
            }
            _ => iced::widget::text_editor::Binding::from_key_press(kp),
        }
    } else if matches!(&kp.key, iced::keyboard::Key::Character(c) if c.eq_ignore_ascii_case("v"))
        && (kp.modifiers.control() || kp.modifiers.command())
        && !kp.modifiers.alt()
    {
        Some(iced::widget::text_editor::Binding::Custom(Message::PasteIntoInput))
    } else if matches!(kp.key, iced::keyboard::Key::Named(iced::keyboard::key::Named::Enter))
        && !kp.modifiers.shift()
        && !kp.modifiers.control()
        && !kp.modifiers.alt()
        && !kp.modifiers.command()
    {
        Some(iced::widget::text_editor::Binding::Custom(Message::SendPressed))
    } else {
        iced::widget::text_editor::Binding::from_key_press(kp)
    }
}

/// 构建输入编辑器组件
///
/// 创建一个配置完整的文本编辑器组件，包含自适应高度、智能键盘绑定、
/// 样式设置和提及高亮功能。
///
/// 输入只包含编辑器需要的状态；宿主注入当前主题样式。
pub fn build_input_editor<'a>(
    app: EditorState,
    input_editor: &'a text_editor::Content,
    style: impl Fn(&Theme, text_editor::Status) -> text_editor::Style + 'a,
    _task_mode_enabled: bool,
) -> Element<'a, Message> {
    let key_state = app.clone();
    let field = ComposerEditor::new(input_editor);
    let editor = composer_editor_layout(text_editor(input_editor))
        .id(app.input_editor_id.clone())
        .placeholder(app.i18n.__(app.placeholder))
        .on_action(Message::InputEditorAction)
        .key_binding(field.key_binding(move |kp| binding_from_key_press(&key_state, kp)))
        // 应用编辑器样式：根据请求状态调整外观
        .style(style)
        // 启用 @ 提及高亮功能
        .highlight_with::<MentionHighlighter>(MentionHighlightSettings, mention_format);

    let input: Element<'a, Message> = RightClickArea::new(
        field.view(editor.into()),
        Box::new(|point| Message::OpenInputContextMenu { x: point.x, y: point.y }),
    )
    .into();

    let input = if let Some((x, y)) = app.context_menu_position {
        if app.context_menu_open {
            PointBelowOverlay::new(input, input_context_menu(app.i18n))
                .show(true)
                .anchor(iced::Point::new(x, y))
                .gap(0.0)
                .on_close(Message::CloseInputContextMenu)
                .into()
        } else {
            input
        }
    } else {
        input
    };

    container(input).width(Length::Fill).into()
}

pub fn input_context_menu<'a>(i18n: desktop_i18n::I18n) -> Element<'a, Message> {
    let menu_item = |label: &'static str, message: Message| {
        button(
            container(text(label).size(12))
                .width(Length::Fill)
                .padding([5, 9])
                .align_x(iced::alignment::Horizontal::Left),
        )
        .width(Length::Fill)
        .padding(0)
        .style(input_context_menu_button_style)
        .on_press(message)
    };

    container(
        column![
            menu_item(i18n.__("复制"), Message::CopyInputSelection),
            menu_item(i18n.__("剪切"), Message::CutInputSelection),
            menu_item(i18n.__("粘贴"), Message::PasteIntoInput),
            menu_item(i18n.__("全选"), Message::SelectAllInput),
        ]
        .spacing(0)
        .width(Length::Fixed(134.0)),
    )
    .padding([3, 3])
    .style(input_context_menu_style)
    .into()
}

pub fn input_context_menu_button_style(
    theme: &Theme,
    status: iced::widget::button::Status,
) -> iced::widget::button::Style {
    let is_dark =
        theme.palette().background.r + theme.palette().background.g + theme.palette().background.b
            < 1.5;
    let hovered_bg = if is_dark {
        Color::from_rgba8(0xFF, 0xFF, 0xFF, 0.05)
    } else {
        Color::from_rgba8(0xEA, 0xED, 0xF1, 0.85)
    };
    let pressed_bg = if is_dark {
        Color::from_rgba8(0xFF, 0xFF, 0xFF, 0.09)
    } else {
        Color::from_rgba8(0xE2, 0xE6, 0xEB, 0.95)
    };

    iced::widget::button::Style {
        background: match status {
            iced::widget::button::Status::Pressed => Some(Background::Color(pressed_bg)),
            iced::widget::button::Status::Hovered => Some(Background::Color(hovered_bg)),
            _ => None,
        },
        border: Border { width: 0.0, color: Color::TRANSPARENT, radius: 5.0.into() },
        text_color: theme.palette().text,
        ..Default::default()
    }
}

pub fn input_context_menu_style(theme: &Theme) -> iced::widget::container::Style {
    let is_dark =
        theme.palette().background.r + theme.palette().background.g + theme.palette().background.b
            < 1.5;
    let background = if is_dark {
        Color::from_rgba8(0x22, 0x22, 0x24, 0.98)
    } else {
        Color::from_rgba8(0xF3, 0xF4, 0xF6, 0.98)
    };
    let border = if is_dark {
        Color::from_rgba8(0x3A, 0x3A, 0x3F, 0.95)
    } else {
        Color::from_rgba8(0xDD, 0xE1, 0xE6, 1.0)
    };

    iced::widget::container::Style {
        background: Some(Background::Color(background)),
        border: Border { width: 1.0, color: border, radius: 8.0.into() },
        shadow: iced::Shadow {
            color: Color::BLACK.scale_alpha(if is_dark { 0.20 } else { 0.08 }),
            offset: iced::Vector::new(0.0, 4.0),
            blur_radius: 10.0,
        },
        ..Default::default()
    }
}

#[derive(Clone)]
pub struct EditorState {
    pub show_slash_palette: bool,
    pub show_file_search: bool,
    pub input_editor_id: iced::widget::Id,
    pub i18n: desktop_i18n::I18n,
    pub placeholder: &'static str,
    pub context_menu_position: Option<(f32, f32)>,
    pub context_menu_open: bool,
}
