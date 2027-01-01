use super::widgets::{
    icon_tooltip_glass_style, icon_tooltip_style, menu_container, menu_container_with_glass,
    menu_separator,
};
use desktop_platform::menu_actions::NativeMenuAction;
use desktop_ui_controls::glass::ResolvedGlassTokens;
use desktop_ui_controls::overlays::BelowOverlay;

use super::types::WorkspaceMode;
use crate::presentation::WorkResourceMode;
use crate::ui_types::Screen;

use iced::Element;
use iced::widget::Column;

pub enum MenuEntry {
    Item {
        action: Option<NativeMenuAction>,
        label: &'static str,
        shortcut: Option<&'static str>,
        message: Box<Message>,
    },
    Separator,
}

impl MenuEntry {
    fn item(
        _action: NativeMenuAction,
        label: &'static str,
        shortcut: Option<&'static str>,
        message: Message,
    ) -> Self {
        Self::Item { action: Some(_action), label, shortcut, message: Box::new(message) }
    }

    pub fn into_element(self, i18n: desktop_i18n::I18n) -> Element<'static, Message> {
        match self {
            Self::Item { label, shortcut, message, .. } => {
                menu_item_btn(i18n.__(label), shortcut, Some(*message))
            }
            Self::Separator => menu_separator(),
        }
    }
}

fn menu_entries(i18n: desktop_i18n::I18n, entries: Vec<MenuEntry>) -> Element<'static, Message> {
    Column::with_children(entries.into_iter().map(|entry| entry.into_element(i18n))).into()
}

pub fn file_menu_entries(screen: Screen) -> Vec<MenuEntry> {
    let mut entries = vec![
        #[cfg(not(target_arch = "wasm32"))]
        MenuEntry::item(
            NativeMenuAction::FileNewWindow,
            "新建窗口",
            Some("⇧⌘N"),
            Message::FileNewWindow,
        ),
        MenuEntry::item(
            NativeMenuAction::FileNewSession,
            "新建会话",
            Some("⌘N"),
            Message::ProjectFileNewSession,
        ),
        MenuEntry::item(
            NativeMenuAction::FileNewProject,
            "新建项目…",
            None,
            Message::ProjectFileNewProject,
        ),
        MenuEntry::Separator,
        MenuEntry::item(
            NativeMenuAction::FileOpenFolder,
            "打开文件夹",
            Some("⌘O"),
            Message::FileOpenFolder,
        ),
        MenuEntry::Separator,
    ];
    if screen == Screen::Project {
        entries.extend([
            MenuEntry::item(
                NativeMenuAction::FileShowSessions,
                "查看会话",
                None,
                Message::ProjectFileShowSessions,
            ),
            MenuEntry::item(
                NativeMenuAction::FileShowProjects,
                "查看项目",
                None,
                Message::ProjectFileShowProjects,
            ),
            MenuEntry::Separator,
            MenuEntry::item(NativeMenuAction::FileSave, "保存文件", Some("⌘S"), Message::SaveFile),
            MenuEntry::item(
                NativeMenuAction::FileSaveAll,
                "保存所有文件",
                Some("⌥⌘S"),
                Message::ProjectFileSaveAll,
            ),
        ]);
    } else {
        let is_preview = screen == Screen::Preview;
        entries.push(MenuEntry::item(
            NativeMenuAction::FileSave,
            if is_preview { "保存文件" } else { "保存代码" },
            Some("⌘S"),
            Message::SaveFile,
        ));
        if is_preview {
            entries.extend(undo_redo_entries());
            entries.push(MenuEntry::Separator);
        }
        entries.push(MenuEntry::item(
            NativeMenuAction::FileGoHome,
            "返回首页",
            None,
            Message::GoHome,
        ));
    }
    entries
}

fn undo_redo_entries() -> [MenuEntry; 2] {
    [
        MenuEntry::item(NativeMenuAction::EditUndo, "撤销", Some("⌘Z"), Message::Undo),
        MenuEntry::item(NativeMenuAction::EditRedo, "重做", Some("⇧⌘Z"), Message::Redo),
    ]
}

pub fn edit_menu_entries(is_project: bool) -> Vec<MenuEntry> {
    if !is_project {
        return Vec::new();
    }

    let [undo, redo] = undo_redo_entries();
    vec![
        undo,
        redo,
        MenuEntry::Separator,
        MenuEntry::item(NativeMenuAction::EditCut, "剪切", Some("⌘X"), Message::CutShortcut),
        MenuEntry::item(NativeMenuAction::EditCopy, "复制", Some("⌘C"), Message::CopyShortcut),
        MenuEntry::item(NativeMenuAction::EditPaste, "粘贴", Some("⌘V"), Message::PasteShortcut),
        MenuEntry::Separator,
        MenuEntry::item(NativeMenuAction::EditOpenSearch, "搜索", Some("⌘F"), Message::OpenSearch),
        MenuEntry::item(
            NativeMenuAction::EditOpenReplace,
            "替换",
            Some("⌥⌘F"),
            Message::OpenReplace,
        ),
        MenuEntry::Separator,
        MenuEntry::item(
            NativeMenuAction::EditFindInProject,
            "在文件中搜索",
            None,
            Message::FileTreeFindInProject,
        ),
        MenuEntry::item(
            NativeMenuAction::EditReplaceInProject,
            "在文件中替换",
            None,
            Message::FileTreeReplaceInProject,
        ),
    ]
}

pub fn view_menu_entries(
    workspace_mode: WorkspaceMode,
    file_manager_show_changes: bool,
) -> Vec<MenuEntry> {
    let workspace_toggle = MenuEntry::item(
        NativeMenuAction::ViewToggleWorkspacePanel,
        "切换工作空间",
        None,
        Message::ToggleWorkspacePanel,
    );
    if workspace_mode == WorkspaceMode::Work {
        return vec![
            MenuEntry::item(
                NativeMenuAction::ViewToggleWorkSidebar,
                "切换工作侧栏",
                None,
                Message::WorkSidebarToggled,
            ),
            workspace_toggle,
            MenuEntry::item(
                NativeMenuAction::ViewWorkOverview,
                "概览",
                None,
                Message::WorkResourceModeSelected(WorkResourceMode::Overview),
            ),
            MenuEntry::item(
                NativeMenuAction::ViewWorkWorkspaceFiles,
                "工作空间文件",
                None,
                Message::WorkResourceModeSelected(WorkResourceMode::WorkspaceFiles),
            ),
            #[cfg(not(target_arch = "wasm32"))]
            MenuEntry::item(
                NativeMenuAction::ViewWorkBrowser,
                "浏览器",
                None,
                Message::WorkResourceModeSelected(WorkResourceMode::Browser),
            ),
        ];
    }

    let file_manager_mode_toggle_label =
        if file_manager_show_changes { "切换到全部文件" } else { "切换到更改" };

    vec![
        MenuEntry::item(
            NativeMenuAction::ViewToggleSettingsPanel,
            "切换左侧面板",
            None,
            Message::ToggleSettingsPanel,
        ),
        workspace_toggle,
        MenuEntry::item(
            NativeMenuAction::ViewToggleFileManagerChanges,
            file_manager_mode_toggle_label,
            None,
            Message::FileManagerShowChanges(!file_manager_show_changes),
        ),
        #[cfg(not(target_arch = "wasm32"))]
        MenuEntry::item(
            NativeMenuAction::ViewToggleTerminalPanel,
            "切换终端面板",
            None,
            Message::ToggleTerminalPanel,
        ),
    ]
}

pub fn help_menu_entries() -> Vec<MenuEntry> {
    vec![
        MenuEntry::item(NativeMenuAction::HelpAbout, "关于", None, Message::ToggleAboutModal),
        MenuEntry::Separator,
        MenuEntry::item(NativeMenuAction::HelpRestart, "重启", None, Message::RestartApp),
        MenuEntry::item(
            NativeMenuAction::HelpInstallCli,
            "安装 CLI 命令工具",
            None,
            Message::InstallCliTool,
        ),
        #[cfg(not(target_arch = "wasm32"))]
        MenuEntry::item(
            NativeMenuAction::HelpInstallWeb,
            "安装 Web 版本",
            None,
            Message::InstallWeb,
        ),
        MenuEntry::item(
            NativeMenuAction::HelpCheckUpdate,
            "检测更新",
            None,
            Message::OpenAppUpdateModal,
        ),
    ]
}

fn wrap_menu_content(
    content: Element<'static, Message>,
    tokens: Option<&ResolvedGlassTokens>,
) -> Element<'static, Message> {
    match tokens {
        Some(tokens) => menu_container_with_glass(content, tokens),
        None => menu_container(content),
    }
}

pub fn file_menu(app: &Inputs<'_>) -> Element<'static, Message> {
    file_menu_with_glass(app, None)
}

pub fn file_menu_with_glass(
    app: &Inputs<'_>,
    tokens: Option<&ResolvedGlassTokens>,
) -> Element<'static, Message> {
    let file_btn = menu_btn(app.i18n.__("文件"), MenuType::File, app.active_menu);

    let file_content =
        wrap_menu_content(menu_entries(app.i18n, file_menu_entries(app.screen)), tokens);

    BelowOverlay::new(file_btn, file_content)
        .show(app.active_menu == Some(MenuType::File))
        .pass_through_hover()
        .on_close(Message::ToggleMenu(None))
        .into()
}

pub fn edit_menu(app: &Inputs<'_>) -> Element<'static, Message> {
    edit_menu_with_glass(app, None)
}

pub fn edit_menu_with_glass(
    app: &Inputs<'_>,
    tokens: Option<&ResolvedGlassTokens>,
) -> Element<'static, Message> {
    let edit_btn = menu_btn(app.i18n.__("编辑"), MenuType::Edit, app.active_menu);

    let edit_content = wrap_menu_content(
        menu_entries(app.i18n, edit_menu_entries(app.screen == Screen::Project)),
        tokens,
    );

    BelowOverlay::new(edit_btn, edit_content)
        .show(app.active_menu == Some(MenuType::Edit))
        .pass_through_hover()
        .on_close(Message::ToggleMenu(None))
        .into()
}

pub fn view_menu(app: &Inputs<'_>) -> Element<'static, Message> {
    view_menu_with_glass(app, None)
}

pub fn view_menu_with_glass(
    app: &Inputs<'_>,
    tokens: Option<&ResolvedGlassTokens>,
) -> Element<'static, Message> {
    let view_btn = menu_btn(app.i18n.__("视图"), MenuType::View, app.active_menu);
    let view_content = wrap_menu_content(
        menu_entries(
            app.i18n,
            view_menu_entries(app.workspace_mode, app.file_manager_show_changes),
        ),
        tokens,
    );

    BelowOverlay::new(view_btn, view_content)
        .show(app.active_menu == Some(MenuType::View))
        .pass_through_hover()
        .on_close(Message::ToggleMenu(None))
        .into()
}

pub fn help_menu(app: &Inputs<'_>) -> Element<'static, Message> {
    help_menu_with_glass(app, None)
}

pub fn help_menu_with_glass(
    app: &Inputs<'_>,
    tokens: Option<&ResolvedGlassTokens>,
) -> Element<'static, Message> {
    let help_btn = menu_btn(app.i18n.__("帮助"), MenuType::Help, app.active_menu);
    let help_btn = if let Some(release) = app.update_version {
        use iced::widget::{Space, container, row, text, tooltip};
        let dot = container(Space::new().width(6).height(6)).style(|theme: &iced::Theme| {
            container::Style {
                background: Some(theme.extended_palette().danger.strong.color.into()),
                border: iced::Border { radius: 3.0.into(), ..Default::default() },
                ..Default::default()
            }
        });
        let hint = desktop_i18n::__!(
            app.i18n,
            "当前版本 %s，可升级至 %s",
            product_version::VERSION,
            release
        )
        .expect("valid update hint");
        let tip_card = container(text(hint).size(12)).padding([6, 10]);
        let tip_card = if let Some(tokens) = tokens {
            let style = icon_tooltip_glass_style(tokens);
            tip_card.style(move |_| style)
        } else {
            tip_card.style(icon_tooltip_style)
        };
        tooltip(
            row![help_btn, dot].spacing(2).align_y(iced::Alignment::Center),
            tip_card,
            tooltip::Position::Bottom,
        )
        .into()
    } else {
        help_btn
    };
    let help_content = wrap_menu_content(menu_entries(app.i18n, help_menu_entries()), tokens);

    BelowOverlay::new(help_btn, help_content)
        .show(app.active_menu == Some(MenuType::Help))
        .pass_through_hover()
        .on_close(Message::ToggleMenu(None))
        .into()
}

fn menu_btn<'a>(
    label: &'a str,
    menu_type: MenuType,
    active_menu: Option<MenuType>,
) -> Element<'a, Message> {
    let on_enter = active_menu
        .is_some_and(|active| active != menu_type)
        .then_some(Message::MenuHovered(menu_type));
    super::widgets::menu_btn_with_actions(
        label,
        active_menu == Some(menu_type),
        Message::ToggleMenu(Some(menu_type)),
        on_enter,
    )
}
fn menu_item_btn<'a>(
    label: &'a str,
    shortcut: Option<&'a str>,
    msg: Option<Message>,
) -> Element<'a, Message> {
    super::widgets::menu_item_btn_with_action(label, shortcut, msg, |m| {
        Message::MenuAction(Box::new(m))
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuType {
    File,
    Edit,
    View,
    Help,
    OpenExternal,
    GatewayServices,
    TabOverflow,
    ProjectTabs,
}
pub struct Inputs<'a> {
    pub i18n: desktop_i18n::I18n,
    pub screen: Screen,
    pub active_menu: Option<MenuType>,
    pub workspace_mode: WorkspaceMode,
    pub file_manager_show_changes: bool,
    pub update_version: Option<&'a str>,
}
#[derive(Debug, Clone)]
pub enum Message {
    FileNewWindow,
    ProjectFileNewSession,
    ProjectFileNewProject,
    FileOpenFolder,
    ProjectFileShowSessions,
    ProjectFileShowProjects,
    ProjectFileSaveAll,
    GoHome,
    WorkSidebarToggled,
    WorkResourceModeSelected(WorkResourceMode),
    ToggleSettingsPanel,
    ToggleWorkspacePanel,
    ToggleTerminalPanel,
    ToggleAboutModal,
    RestartApp,
    InstallCliTool,
    #[cfg(not(target_arch = "wasm32"))]
    InstallWeb,
    OpenAppUpdateModal,
    ToggleMenu(Option<MenuType>),
    Undo,
    Redo,
    OpenSearch,
    OpenReplace,
    FileTreeFindInProject,
    FileTreeReplaceInProject,
    FileManagerShowChanges(bool),
    SaveFile,
    CutShortcut,
    CopyShortcut,
    PasteShortcut,
    MenuHovered(MenuType),
    MenuAction(Box<Message>),
}
