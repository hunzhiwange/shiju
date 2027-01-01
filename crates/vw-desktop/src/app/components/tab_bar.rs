use std::borrow::Cow;

use desktop_assets::assets::Icon;
use desktop_editor::components::preview_panel::styles::file_icon_for;
pub use desktop_navigation::components::tab_bar::TAB_BAR_HEIGHT;
use desktop_navigation::components::tab_bar::TabIcon;
use desktop_navigation::panel::tabs::{EDITOR_TAB_ID, parse_work_resource_tab_id};

use crate::app::main_tabs::{RENAME_INPUT, Rename};
use crate::app::message::view::{MenuType, ViewMessage};
use crate::app::{App, Message, resource_tabs};

pub fn view<'a>(app: &'a App) -> iced::Element<'a, Message> {
    let navigation = &app.navigation_tabs;
    let active_header = navigation.active_group().map(|group| group.header().to_owned());
    let mut open_tabs = Cow::Borrowed(app.navigation_tabs.open_tabs.as_slice());
    let mut tab_icons = Vec::new();
    for (index, tab) in app.navigation_tabs.open_tabs.iter().enumerate() {
        if let Some(id) = parse_work_resource_tab_id(&tab.id) {
            let display = &mut open_tabs.to_mut()[index];
            display.title = resource_tabs::title(app, id);
            // Only panel-compatible resources offer “移回工作区面板”.
            if !resource_tabs::can_demote(app, id) {
                display.project_path = None;
            }
        }
        if let Some(group) = navigation.tab_group(&tab.id) {
            if group.header() == tab.id {
                tab_icons.push((tab.id.as_str(), TabIcon::Themed(Icon::Columns)));
            }
            continue;
        }
        if let Some(id) = parse_work_resource_tab_id(&tab.id) {
            tab_icons.push((tab.id.as_str(), resource_tabs::tab_icon(app, id)));
        } else if tab.id == EDITOR_TAB_ID {
            let icon = app
                .navigation_tabs
                .standalone_preview_document()
                .map_or(Icon::Document, |document| file_icon_for(&document.title));
            tab_icons.push((tab.id.as_str(), TabIcon::File(icon)));
        }
    }
    if !navigation.tab_groups.is_empty() {
        open_tabs.to_mut().retain(|tab| navigation.is_group_header(&tab.id));
    }
    #[cfg(not(target_arch = "wasm32"))]
    if !desktop_ui_controls::shiju_cloud_enabled() {
        open_tabs.to_mut().retain(|tab| tab.screen.visible());
        for tab in
            open_tabs.to_mut().iter_mut().filter(|tab| tab.screen == crate::app::Screen::ExpertHub)
        {
            tab.title = desktop_i18n::I18n::new(app.general_settings.desktop_locale)
                .__("专家 · 技能")
                .into();
        }
    }
    let state = desktop_navigation::components::tab_bar::State {
        open_tabs: &open_tabs,
        tab_groups: &navigation.tab_groups,
        aliases: &app.main_tabs.aliases,
        tab_icons: &tab_icons,
        active_tab_id: if active_header.is_some() {
            &active_header
        } else {
            &navigation.active_tab_id
        },
        hovered_tab_id: &app.navigation_tabs.hovered_tab_id,
        screen: app.navigation_tabs.screen,
        desktop_locale: app.general_settings.desktop_locale,
        projects_open: app.navigation_panels.active_menu == Some(MenuType::ProjectTabs),
        overflow_open: app.navigation_panels.active_menu == Some(MenuType::TabOverflow),
        context_menu: app.navigation_panels.tab_context_menu.as_ref(),
        can_duplicate: app
            .navigation_panels
            .tab_context_menu
            .as_ref()
            .is_some_and(|(id, _)| resource_tabs::can_duplicate(app, id)),
    };
    let bar: iced::Element<'a, _> = desktop_navigation::components::tab_bar::view_with_glass(
        &state,
        super::top_bar::navigation_glass_tokens(app),
    );
    bar.map(move |mut message| {
        use desktop_navigation::components::top_bar::Message as Local;
        // The overflow list wraps the same actions in MenuAction.
        let action = match &mut message {
            Local::MenuAction(inner) => inner.as_mut(),
            other => other,
        };
        if let Local::TabSelected(id) | Local::SplitTab(id, _) | Local::NewSubtab(id) = action
            && let Some(group) = navigation.tab_group(id)
        {
            *id = group.focused().to_owned();
        }
        super::top_bar::mapping::map_message(message)
    })
}

pub(crate) fn with_rename<'a>(
    app: &'a App,
    root: iced::Element<'a, Message>,
) -> iced::Element<'a, Message> {
    use desktop_ui_controls::system_settings_common::{
        primary_action_btn_style, rounded_action_btn_style, settings_close_button,
        settings_modal_card, settings_modal_header,
        settings_modal_overlay_with_escape_and_backdrop_dismiss, settings_muted_text_style,
        settings_text_input,
    };
    use iced::Length;
    use iced::widget::{button, column, container, row, text};

    let Some(draft) = &app.main_tabs.rename else { return root };
    let i18n = desktop_i18n::I18n::new(app.general_settings.desktop_locale);
    let message = |event| Message::View(Box::new(ViewMessage::RenameTab(event)));
    let cancel = message(Rename::Cancel);
    let save = message(Rename::Save);
    let header = settings_modal_header(
        text(i18n.__("重命名标签页")).size(18),
        settings_close_button(cancel.clone()),
    );
    let input = settings_text_input(i18n.__("输入新名称"), &draft.value)
        .id(RENAME_INPUT)
        .on_input(move |value| message(Rename::Changed(value)))
        .on_submit(save.clone());
    let actions = row![
        button(text(i18n.__("取消")).size(14))
            .padding([8, 18])
            .style(rounded_action_btn_style)
            .on_press(cancel.clone()),
        button(text(i18n.__("确定")).size(14))
            .padding([8, 18])
            .style(primary_action_btn_style)
            .on_press(save),
    ]
    .spacing(10);
    let card = settings_modal_card(
        column![
            header,
            input,
            text(i18n.__("留空恢复默认名称")).size(13).style(settings_muted_text_style),
            container(actions).align_right(Length::Fill),
        ]
        .spacing(12),
    )
    .width(Length::Fill)
    .max_width(420);
    settings_modal_overlay_with_escape_and_backdrop_dismiss(root, cancel, card)
}
