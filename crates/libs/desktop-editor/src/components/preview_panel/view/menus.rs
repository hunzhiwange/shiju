use desktop_assets::assets::Icon;
use super::MenuMessage as Message;
use iced::widget::{Space, button, column, container, row, scrollable, stack, text};
use iced::{Background, Border, Color, Element, Length, Vector};

use super::super::styles::{file_icon_for, file_tab_icon_svg, menu_button_style, small_icon_svg};

pub fn build_menu_ui<'a>(context_visible: bool, context_tab_exists: bool, i18n: desktop_i18n::I18n, nav: Option<&'a (String, f32, f32, Vec<(String, bool)>)>) -> Element<'a, Message> {
    let context_menu = build_context_menu(context_visible, context_tab_exists, i18n);
    let nav_popup = build_nav_popup(nav);
    stack![context_menu, nav_popup].into()
}

pub fn build_context_menu<'a>(visible: bool, tab_exists: bool, i18n: desktop_i18n::I18n) -> Element<'a, Message> {
    if !visible { return container(Space::new()).into(); }
    let items: Element<'_, Message> = if tab_exists {
        column![
            button(text(i18n.__("复制")))
                .style(menu_button_style)
                .on_press(Message::ContextMenuCopy)
                .width(Length::Fill),
            button(text(i18n.__("剪切")))
                .style(menu_button_style)
                .on_press(Message::ContextMenuCut)
                .width(Length::Fill),
            button(text(i18n.__("粘贴")))
                .style(menu_button_style)
                .on_press(Message::ContextMenuPaste)
                .width(Length::Fill),
            button(text(i18n.__("删除")))
                .style(menu_button_style)
                .on_press(Message::ContextMenuDelete)
                .width(Length::Fill),
            button(text(i18n.__("插入选择到chat")))
                .style(menu_button_style)
                .on_press(Message::InsertSelected)
                .width(Length::Fill),
            button(text(i18n.__("插入选区位置信息")))
                .style(menu_button_style)
                .on_press(Message::InsertSelectionPositions)
                .width(Length::Fill),
        ]
        .extend(desktop_ui_controls::text_editor_context_menu::NoteTarget::ALL.map(|target| {
            button(text(target.label(i18n)))
                .style(menu_button_style)
                .on_press(Message::AddNote(target))
                .width(Length::Fill)
                .into()
        }))
        .spacing(6)
        .into()
    } else {
        Space::new().into()
    };

    container(items)
        .width(Length::Fixed(188.0))
        .padding([6, 8])
        .style(context_menu_container_style)
        .into()
}

pub fn context_menu_container_style(theme: &iced::Theme) -> iced::widget::container::Style {
    iced::widget::container::Style {
        background: Some(Background::Color(Color::from_rgba(
            theme.palette().background.r,
            theme.palette().background.g,
            theme.palette().background.b,
            0.98,
        ))),
        border: Border {
            width: 1.0,
            color: Color::from_rgb8(0xCC, 0xCC, 0xCC),
            radius: iced::border::Radius::from(8.0),
        },
        ..Default::default()
    }
}

pub fn build_nav_popup(nav: Option<&(String, f32, f32, Vec<(String, bool)>)>) -> Element<'_, Message> {
    let Some((parent_path, _x, _y, items)) = nav else {
        return container(Space::new()).into();
    };

    let list = column(items.iter().map(|(name, is_dir)| {
        let kind = nav_popup_item_icon(name, *is_dir);
        let icon = if *is_dir { small_icon_svg(kind) } else { file_tab_icon_svg(kind) };

        button(
            row![container(icon).width(Length::Fixed(16.0)), text(name).size(13)]
                .spacing(6)
                .align_y(iced::Alignment::Center),
        )
        .on_press(nav_popup_item_message(parent_path, name, *is_dir))
        .style(nav_popup_item_button_style)
        .width(Length::Fill)
        .padding([4, 8])
        .into()
    }))
    .spacing(0);

    let popup = container(scrollable(list).height(Length::Fixed(300.0)))
        .width(Length::Fixed(240.0))
        .padding(4)
        .style(nav_popup_container_style);

    popup.into()
}

pub fn nav_popup_item_icon(name: &str, is_dir: bool) -> Icon {
    if is_dir { Icon::FolderOpen } else { file_icon_for(name) }
}

pub fn nav_popup_item_message(parent_path: &str, name: &str, is_dir: bool) -> Message {
    let full_path = std::path::Path::new(parent_path).join(name).to_string_lossy().to_string();

    Message::Navigate { full_path, is_dir }
}

pub fn nav_popup_item_button_style(
    theme: &iced::Theme,
    status: iced::widget::button::Status,
) -> iced::widget::button::Style {
    let p = theme.palette().primary;
    let hover_bg = Color::from_rgba(p.r, p.g, p.b, 0.10);
    let pressed_bg = Color::from_rgba(p.r, p.g, p.b, 0.18);
    let bg = match status {
        iced::widget::button::Status::Hovered => Some(Background::Color(hover_bg)),
        iced::widget::button::Status::Pressed => Some(Background::Color(pressed_bg)),
        _ => None,
    };
    iced::widget::button::Style {
        background: bg,
        text_color: theme.palette().text,
        border: iced::Border { width: 0.0, color: Color::TRANSPARENT, radius: 4.0.into() },
        ..Default::default()
    }
}

pub fn nav_popup_container_style(theme: &iced::Theme) -> iced::widget::container::Style {
    let palette = theme.extended_palette();
    iced::widget::container::Style {
        background: Some(Background::Color(palette.background.weak.color)),
        border: Border { width: 1.0, color: palette.primary.weak.color, radius: 8.0.into() },
        shadow: iced::Shadow {
            color: Color::BLACK,
            offset: Vector::new(0.0, 4.0),
            blur_radius: 12.0,
        },
        ..Default::default()
    }
}
