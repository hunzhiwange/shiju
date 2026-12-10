use crate::preview::message::TabFileAction;

#[derive(Debug, Clone)]
pub enum Message {
    Close(String),
    TabMenuCloseLeft(String),
    TabMenuCloseRight(String),
    TabMenuCloseAll,
    FileAction { path: String, action: TabFileAction },
}
use iced::widget::{Space, button, column, container, text};
use iced::{Background, Color, Element, Length, Theme, Vector};
use iced_code_editor::i18n::Language;

pub(crate) fn preview_tab_menu_messages(path: &str) -> [Message; 4] {
    [
        Message::Close(path.to_string()),
        Message::TabMenuCloseLeft(path.to_string()),
        Message::TabMenuCloseRight(path.to_string()),
        Message::TabMenuCloseAll,
    ]
}

pub(crate) fn preview_tab_menu_button_style(
    theme: &Theme,
    status: button::Status,
) -> button::Style {
    let p = theme.extended_palette();
    let bg = match status {
        button::Status::Hovered => p.background.weak.color,
        button::Status::Pressed => p.background.strong.color,
        _ => Color::TRANSPARENT,
    };

    button::Style {
        background: Some(Background::Color(bg)),
        text_color: theme.palette().text,
        border: iced::Border { radius: 4.0.into(), ..iced::Border::default() },
        ..Default::default()
    }
}

pub(crate) fn preview_tab_menu_is_dark(theme: &Theme) -> bool {
    let bg = theme.palette().background;
    bg.r + bg.g + bg.b < 1.5
}

pub(crate) fn preview_tab_menu_separator_style(theme: &Theme) -> container::Style {
    let p = theme.extended_palette();
    let separator_color = if preview_tab_menu_is_dark(theme) {
        let text = theme.palette().text;
        Color::from_rgba(text.r, text.g, text.b, 0.15)
    } else {
        p.background.strong.color
    };

    container::Style { background: Some(separator_color.into()), ..Default::default() }
}

pub(crate) fn preview_tab_menu_container_style(theme: &Theme) -> container::Style {
    let p = theme.extended_palette();
    let is_dark = preview_tab_menu_is_dark(theme);

    container::Style {
        background: Some(
            if is_dark { p.background.weak.color } else { p.background.base.color }.into(),
        ),
        border: iced::Border {
            color: if is_dark {
                p.background.weak.color.scale_alpha(0.65)
            } else {
                p.background.strong.color
            },
            width: 1.0,
            radius: 8.0.into(),
        },
        shadow: iced::Shadow {
            color: Color::BLACK.scale_alpha(if is_dark { 0.30 } else { 0.10 }),
            offset: Vector::new(0.0, 4.0),
            blur_radius: 12.0,
        },
        ..Default::default()
    }
}

/// 构建预览标签页右键菜单。
pub fn build_preview_tab_menu<'a>(
    i18n: desktop_i18n::I18n,
    path: &str,
    has_file: bool,
    can_reveal_in_tree: bool,
) -> Element<'a, Message> {
    let file_action = |action| Message::FileAction { path: path.to_owned(), action };
    preview_tab_menu(
        i18n,
        preview_tab_menu_messages(path),
        has_file.then_some(&file_action),
        can_reveal_in_tree,
    )
}

pub fn preview_tab_menu<'a, M: Clone + 'a>(
    i18n: desktop_i18n::I18n,
    [close, close_left, close_right, close_all]: [M; 4],
    file_action: Option<&dyn Fn(TabFileAction) -> M>,
    can_reveal_in_tree: bool,
) -> Element<'a, M> {
    let menu_btn = |label: String, msg: M| -> Element<'a, M> {
        button(container(text(label).size(13)).width(Length::Fill).padding([2, 8]))
            .on_press(msg)
            .style(preview_tab_menu_button_style)
            .width(Length::Fill)
            .into()
    };

    let separator = || -> Element<'a, M> {
        container(Space::new())
            .width(Length::Fill)
            .height(Length::Fixed(1.0))
            .style(preview_tab_menu_separator_style)
            .into()
    };

    let mut content = column![
        menu_btn(i18n.__("关闭").to_string(), close),
        separator(),
        menu_btn(i18n.__("关闭左侧").to_string(), close_left),
        menu_btn(i18n.__("关闭右侧").to_string(), close_right),
        separator(),
        menu_btn(i18n.__("关闭所有").to_string(), close_all),
    ]
    .width(Length::Fixed(if file_action.is_some() { 216.0 } else { 140.0 }))
    .padding(2)
    .spacing(1);
    if let Some(file_action) = file_action {
        content = content
            .push(separator())
            .push(menu_btn(i18n.__("复制路径").to_string(), file_action(TabFileAction::CopyPath)))
            .push(menu_btn(
                i18n.__("复制相对路径").to_string(),
                file_action(TabFileAction::CopyRelativePath),
            ))
            .push(separator());
        if can_reveal_in_tree {
            content = content.push(menu_btn(
                i18n.__("在文件树中定位").to_string(),
                file_action(TabFileAction::RevealInFileTree),
            ));
        }
        content = content.push(menu_btn(
            i18n.__(desktop_i18n::file_manager::reveal_label()).to_string(),
            file_action(TabFileAction::RevealInFinder),
        ));
        #[cfg(not(target_arch = "wasm32"))]
        {
            content = content.push(menu_btn(
                i18n.__("在集成终端中打开").to_string(),
                file_action(TabFileAction::OpenInTerminal),
            ));
        }
    }

    container(content).style(preview_tab_menu_container_style).into()
}

/// 编辑器界面语言包装类型。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct DisplayLanguage(pub(crate) Language);

/// 返回可选界面语言列表。
pub(crate) fn all_languages() -> &'static [DisplayLanguage] {
    const LANGUAGES: [DisplayLanguage; 8] = [
        DisplayLanguage(Language::English),
        DisplayLanguage(Language::ChineseSimplified),
        DisplayLanguage(Language::French),
        DisplayLanguage(Language::Spanish),
        DisplayLanguage(Language::German),
        DisplayLanguage(Language::Italian),
        DisplayLanguage(Language::PortugueseBR),
        DisplayLanguage(Language::PortuguesePT),
    ];
    &LANGUAGES
}

impl std::fmt::Display for DisplayLanguage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.0 {
            Language::English => write!(f, "English"),
            Language::ChineseSimplified => write!(f, "简体中文"),
            Language::French => write!(f, "Français"),
            Language::Spanish => write!(f, "Español"),
            Language::German => write!(f, "Deutsch"),
            Language::Italian => write!(f, "Italiano"),
            Language::PortugueseBR => write!(f, "Português (BR)"),
            Language::PortuguesePT => write!(f, "Português (PT)"),
        }
    }
}
