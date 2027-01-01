use super::types;
#[derive(Debug, Clone)]
pub enum Message {
 TabSelected(String), TabClosed(String), TabHovered(Option<String>), NewTab,
 CloseTabs(String, crate::panel::tabs::TabCloseScope),
 MoveTab(String, String),
 SplitTab(String, iced::widget::pane_grid::Direction),
 NewSubtab(String),
 CloseSubtab(String),
 RenameTab(String),
 DuplicateTab(String),
 MoveResourceTabToPanel(u64),
 TabContextMenu(Option<(String, iced::Point)>),
 ToggleSystemSettings, ToggleSettingsPanel, ToggleWorkspacePanel, WorkSidebarToggled, ToggleTerminalPanel, Search, TaskPetToggleWindow, WindowDragPressed,
 OpenProjectInExternalPreferred, OpenProjectInExternalWith(types::ExternalOpenApp), CopyProjectPath,
 ToggleMenu(Option<Menu>), MenuHovered(Menu), MenuAction(Box<Message>),
 GatewayServicesTabSelected(types::TopBarGatewayTab), RefreshMcp, ManageMcp, PluginsRefresh, PluginsSetEnabledRequested { plugin_id: String, enabled: bool }, ManagePlugins, SelectServer(String), ManageGateway, AddGateway,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Menu { OpenExternal, GatewayServices, TabOverflow, ProjectTabs }
