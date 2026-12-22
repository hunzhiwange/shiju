use crate::app::{App, Message, state::ExternalOpenApp};
use desktop_assets::assets::Icon;
use desktop_navigation::components::top_bar::external::{
    OPEN_EXTERNAL_TARGETS, external_app_label, external_app_logo_element,
};
use desktop_session::message::chat::input::context_menus::FileMenuAction as Action;
use desktop_ui_controls::{
    overlays::SideOverlay,
    selectable_text::selection_menu::{chat_context_menu_button_style, chat_context_menu_style},
    system_settings_common::{icon_svg, icons::icon_btn_svg_style, settings_divider},
};
use iced::{
    Alignment, Element, Fill,
    widget::{Space, button, column, container, row, scrollable, text},
};

fn item(
    label: &'static str,
    icon: Option<Element<'static, Message>>,
    message: Message,
) -> Element<'static, Message> {
    let content =
        row![].extend(icon).push(text(label).size(12)).spacing(7).align_y(Alignment::Center);
    button(content)
        .width(Fill)
        .padding([5, 9])
        .style(chat_context_menu_button_style)
        .on_press(message)
        .into()
}

pub(crate) fn view(
    app: &App,
    send: impl Fn(Action) -> Message,
    rollback: Option<Message>,
) -> Element<'static, Message> {
    let i18n = desktop_i18n::I18n::new(app.general_settings.desktop_locale);
    let action = |label: &'static str, event| item(i18n.__(label), None, send(event));
    let default = |label: &'static str| {
        item(
            i18n.__(label),
            Some(container(icon_svg(Icon::File, 12.0).style(icon_btn_svg_style)).center(16).into()),
            send(Action::Open("default")),
        )
    };
    let mut apps = column![default("默认应用")].width(176);
    for target in OPEN_EXTERNAL_TARGETS {
        if !app.external_navigation.available(target) {
            continue;
        }
        let platform = app.open_external_platform;
        let action = if target == ExternalOpenApp::Finder {
            Action::Reveal
        } else {
            Action::Open(target.as_str())
        };
        apps = apps.push(item(
            i18n.__(external_app_label(target, platform)),
            Some(external_app_logo_element(target, platform)),
            send(action),
        ));
    }
    let apps = container(
        scrollable(container(apps).padding([0, 7]))
            .direction(desktop_chat_tools::card_style::chat_scroll_direction()),
    )
    .max_height(320)
    .padding(3)
    .style(chat_context_menu_style);
    let trigger = button(
        row![
            text(i18n.__("选择打开方式")).size(12),
            Space::new().width(Fill),
            icon_svg(Icon::ChevronRight, 12.0).style(icon_btn_svg_style),
        ]
        .align_y(Alignment::Center),
    )
    .width(Fill)
    .padding([5, 9])
    .style(chat_context_menu_button_style)
    .on_press(Message::None);
    let reveal = match app.open_external_platform {
        Some(crate::app::state::RuntimePlatform::MacOs) => "在 Finder 中显示",
        Some(crate::app::state::RuntimePlatform::Windows) => "在资源管理器中显示",
        Some(crate::app::state::RuntimePlatform::Linux) => "在文件夹中显示",
        None => desktop_i18n::file_manager::reveal_label(),
    };
    let mut menu = column![
        action("查看", Action::Preview),
        action("打开", Action::OpenEditor),
        default("用默认应用打开"),
        SideOverlay::new(trigger, apps).hover_and_click(),
        action("在 GitHub 中打开", Action::GitHub),
        settings_divider(),
        action("添加到对话", Action::AddToChat),
        action("另存为…", Action::SaveAs),
        action("复制路径", Action::CopyPath),
        action("复制文件内容", Action::CopyContents),
        action(reveal, Action::Reveal),
    ]
    .width(196);
    if let Some(rollback) = rollback {
        menu = menu.push(settings_divider()).push(item(i18n.__("回滚"), None, rollback));
    }
    container(menu).padding(3).style(chat_context_menu_style).into()
}

#[cfg(test)]
#[path = "file_menu_tests.rs"]
mod tests;
