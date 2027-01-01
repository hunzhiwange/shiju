use crate::app::Message;

pub(in crate::app::components) fn map_message(
    message: desktop_navigation::components::top_bar::Message,
) -> Message {
    use crate::app::message::ViewMessage as View;
    use crate::app::message::settings::{GatewayClientMessage, McpMessage, SettingsMessage};
    use crate::app::state::AgentConfigTab;
    use desktop_navigation::components::top_bar::Message as Local;
    use desktop_settings_shell::search::SystemSettingsSearchTarget;
    match message {
        Local::ToggleSystemSettings => Message::View(Box::new(View::ToggleSystemSettings)),
        Local::ToggleSettingsPanel => Message::View(Box::new(View::ToggleSettingsPanel)),
        Local::ToggleWorkspacePanel => Message::View(Box::new(View::ToggleWorkspacePanel)),
        Local::WorkSidebarToggled => Message::View(Box::new(View::WorkSidebarToggled)),
        Local::ToggleTerminalPanel => Message::View(Box::new(View::ToggleTerminalPanel)),
        Local::TaskPetToggleWindow => Message::View(Box::new(View::TaskPetToggleWindow)),
        Local::WindowDragPressed => Message::View(Box::new(View::WindowDragPressed)),
        Local::OpenProjectInExternalPreferred => {
            Message::View(Box::new(View::OpenProjectInExternalPreferred))
        }
        Local::CopyProjectPath => Message::View(Box::new(View::CopyProjectPath)),
        Local::NewTab => {
            crate::app::resource_tabs::message(crate::app::resource_tabs::Event::NewMain)
        }
        Local::TabSelected(value) => Message::View(Box::new(View::TabSelected(value))),
        Local::TabClosed(value) => Message::View(Box::new(View::TabClosed(value))),
        Local::CloseTabs(id, scope) => Message::View(Box::new(View::CloseTabs(id, scope))),
        Local::MoveTab(id, target) => Message::View(Box::new(View::MoveTab(id, target))),
        Local::SplitTab(id, direction) => crate::app::resource_tabs::message(
            crate::app::resource_tabs::Event::SplitMain(id, direction),
        ),
        Local::NewSubtab(id) => {
            crate::app::resource_tabs::message(crate::app::resource_tabs::Event::NewSubtab(id))
        }
        Local::CloseSubtab(id) => {
            crate::app::resource_tabs::message(crate::app::resource_tabs::Event::CloseSubtab(id))
        }
        Local::DuplicateTab(id) => {
            crate::app::resource_tabs::message(crate::app::resource_tabs::Event::Duplicate(id))
        }
        Local::RenameTab(id) => {
            Message::View(Box::new(View::RenameTab(crate::app::main_tabs::Rename::Start(id))))
        }
        Local::MoveResourceTabToPanel(id) => {
            Message::View(Box::new(View::MoveResourceTabToPanel(id)))
        }
        Local::TabContextMenu(menu) => Message::View(Box::new(View::TabContextMenu(menu))),
        Local::TabHovered(value) => Message::View(Box::new(View::TabHovered(value))),
        Local::OpenProjectInExternalWith(value) => {
            Message::View(Box::new(View::OpenProjectInExternalWith(value)))
        }
        Local::GatewayServicesTabSelected(value) => {
            Message::View(Box::new(View::GatewayServicesTabSelected(value)))
        }
        Local::Search => Message::Search(crate::app::message::SearchMessage::Open),
        Local::ToggleMenu(menu) => Message::View(Box::new(View::ToggleMenu(menu.map(map_menu)))),
        Local::MenuHovered(menu) => Message::View(Box::new(View::MenuHovered(map_menu(menu)))),
        Local::MenuAction(action) => {
            Message::View(Box::new(View::MenuAction(Box::new(map_message(*action)))))
        }
        Local::RefreshMcp => Message::Settings(Box::new(SettingsMessage::Mcp(McpMessage::Refresh))),
        Local::ManageMcp => Message::View(Box::new(View::OpenSystemSettingsTarget(
            SystemSettingsSearchTarget::Agents(AgentConfigTab::Mcp),
        ))),
        Local::PluginsRefresh => Message::Settings(Box::new(SettingsMessage::PluginsRefresh)),
        Local::PluginsSetEnabledRequested { plugin_id, enabled } => {
            Message::Settings(Box::new(SettingsMessage::PluginsSetEnabledRequested {
                plugin_id,
                enabled,
            }))
        }
        Local::ManagePlugins => Message::View(Box::new(View::OpenSystemSettingsTarget(
            SystemSettingsSearchTarget::Agents(AgentConfigTab::Plugins),
        ))),
        Local::SelectServer(id) => Message::Settings(Box::new(SettingsMessage::GatewayClient(
            GatewayClientMessage::SelectServer(id),
        ))),
        Local::ManageGateway => Message::Settings(Box::new(SettingsMessage::GatewayClient(
            GatewayClientMessage::OpenManager,
        ))),
        Local::AddGateway => Message::Settings(Box::new(SettingsMessage::GatewayClient(
            GatewayClientMessage::AddServer,
        ))),
    }
}
pub(super) fn map_menu(
    menu: desktop_navigation::components::top_bar::Menu,
) -> crate::app::message::view::MenuType {
    use crate::app::message::view::MenuType;
    use desktop_navigation::components::top_bar::Menu;
    match menu {
        Menu::OpenExternal => MenuType::OpenExternal,
        Menu::GatewayServices => MenuType::GatewayServices,
        Menu::TabOverflow => MenuType::TabOverflow,
        Menu::ProjectTabs => MenuType::ProjectTabs,
    }
}
pub(super) fn local_menu(
    menu: Option<crate::app::message::view::MenuType>,
) -> Option<desktop_navigation::components::top_bar::Menu> {
    use crate::app::message::view::MenuType;
    use desktop_navigation::components::top_bar::Menu;
    match menu {
        Some(MenuType::OpenExternal) => Some(Menu::OpenExternal),
        Some(MenuType::GatewayServices) => Some(Menu::GatewayServices),
        Some(MenuType::TabOverflow) => Some(Menu::TabOverflow),
        Some(MenuType::ProjectTabs) => Some(Menu::ProjectTabs),
        _ => None,
    }
}
