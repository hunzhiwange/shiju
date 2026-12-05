//! 桌面应用顶部栏的按钮、菜单与窗口交互控件。

use super::Message;
use super::types::WorkspaceMode;
use super::widgets::{icon_button, icon_toggle_button};
use crate::ui_types::Screen;
use desktop_assets::assets::Icon;
use iced::Element;
use iced::widget::tooltip::Position as TooltipPosition;
use iced::widget::{Space, row};

pub fn settings_button(i18n: desktop_i18n::I18n) -> Element<'static, Message> {
    icon_button(
        Icon::Gear,
        i18n.__("系统配置"),
        TooltipPosition::Bottom,
        Message::ToggleSystemSettings,
    )
}

pub fn project_view_tools(app: &State) -> Element<'static, Message> {
    if matches!(app.screen, Screen::Project) {
        let i18n = desktop_i18n::I18n::new(app.desktop_locale);
        let (sidebar_label, sidebar_visible, sidebar_action) = match app.workspace_mode {
            WorkspaceMode::Code => {
                (i18n.__("切换左侧面板"), app.show_settings, Message::ToggleSettingsPanel)
            }
            WorkspaceMode::Work => {
                (i18n.__("切换工作侧栏"), !app.work_sidebar_collapsed, Message::WorkSidebarToggled)
            }
        };
        let tools = row![
            icon_toggle_button(
                Icon::LayoutSidebar,
                sidebar_label,
                TooltipPosition::Bottom,
                sidebar_visible,
                sidebar_action,
            ),
            icon_toggle_button(
                Icon::Columns,
                i18n.__("切换 GIT 审核"),
                TooltipPosition::Bottom,
                app.show_diff,
                Message::ToggleDiffPanel,
            ),
            icon_toggle_button(
                Icon::LayoutSidebarReverse,
                i18n.__("切换工作树"),
                TooltipPosition::Bottom,
                app.show_file_manager,
                Message::FileManagerPanelVisible(!app.show_file_manager),
            ),
        ]
        .spacing(2);

        #[cfg(not(target_arch = "wasm32"))]
        let tools = tools.push(icon_toggle_button(
            Icon::Terminal,
            desktop_i18n::I18n::new(app.desktop_locale).__("切换终端"),
            TooltipPosition::Bottom,
            app.terminal_visible,
            Message::ToggleTerminalPanel,
        ));

        let tools = tools.push(icon_button(
            Icon::Search,
            desktop_i18n::I18n::new(app.desktop_locale).__("搜索"),
            TooltipPosition::Bottom,
            Message::Search,
        ));

        #[cfg(not(target_arch = "wasm32"))]
        let tools = tools.push(icon_toggle_button(
            Icon::Robot,
            desktop_i18n::I18n::new(app.desktop_locale).__("智能伙伴"),
            TooltipPosition::Bottom,
            app.pet_visible,
            Message::TaskPetToggleWindow,
        ));

        tools.into()
    } else {
        Space::new().into()
    }
}

#[derive(Clone, Copy)]
pub struct State {
    pub screen: Screen,
    pub workspace_mode: WorkspaceMode,
    pub desktop_locale: config_ui::DesktopLocale,
    pub show_settings: bool,
    pub show_diff: bool,
    pub show_file_manager: bool,
    pub work_sidebar_collapsed: bool,
    pub terminal_visible: bool,
    pub pet_visible: bool,
}
