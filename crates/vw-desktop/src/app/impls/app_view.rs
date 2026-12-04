//! 应用视图模块
//!
//! 本模块为 `App` 结构体实现了主视图渲染逻辑，负责构建整个应用的 UI 界面。
//! 该视图采用分层架构，从上到下依次为：
//!
//! - **顶部栏**（top bar）：包含应用标题和全局操作按钮
//! - **标签栏**（tab bar）：用于在不同功能模块间切换
//! - **内容区域**（content）：根据当前屏幕状态显示相应的功能视图
//! - **状态栏**（status bar）：显示应用状态信息
//!
//! 此外，该模块还负责处理各种模态框和叠加层的显示逻辑：
//!
//! - 系统设置面板
//! - 通知面板
//! - 错误提示横幅
//! - 关于弹窗
//! - CLI 安装提示
//! - 文件树重命名对话框
//! - 会话重命名对话框
//! - 项目编辑对话框
//! - 确认对话框

use iced::Element;

use super::components;
use super::state::WorkspaceMode;
use super::views;
use super::{App, Message, Screen};
use super::{app_view_modals, app_view_status};

#[cfg(not(target_arch = "wasm32"))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MainWindowViewKind {
    StartupTransition,
    MainInterface,
}

impl App {
    pub fn view_window(&self, window: iced::window::Id) -> Element<'_, Message> {
        if self.task_pet_window_id == Some(window) {
            components::task_pet::window(self)
        } else {
            #[cfg(not(target_arch = "wasm32"))]
            {
                return match self.main_window_view_kind() {
                    MainWindowViewKind::StartupTransition => components::startup_transition::view(
                        crate::app::i18n::I18n::new(self.general_settings.desktop_locale),
                        &self.startup_state,
                        self.status_animation_frame,
                        &self.appearance.app_theme,
                    ),
                    MainWindowViewKind::MainInterface => self.view(),
                };
            }

            #[cfg(target_arch = "wasm32")]
            self.view()
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn main_window_view_kind(&self) -> MainWindowViewKind {
        match self.startup_state {
            crate::app::state::NativeStartupState::Ready => MainWindowViewKind::MainInterface,
            crate::app::state::NativeStartupState::Starting => {
                MainWindowViewKind::StartupTransition
            }
        }
    }

    /// 渲染应用的主视图
    ///
    /// 该方法是整个应用的视图入口，负责构建完整的 UI 元素树。
    /// 它根据应用当前的状态（如当前屏幕、是否显示模态框等）来决定渲染哪些组件。
    ///
    /// # 返回值
    ///
    /// 返回一个 `Element<Message>` 类型的 UI 元素，这是 iced 框架的根视图元素。
    /// 该元素包含了整个应用的所有可见内容。
    ///
    /// # 视图结构
    ///
    /// 视图按照以下层次结构进行组织：
    ///
    /// 1. **基础布局**：垂直排列的顶部栏、标签栏、内容区域和状态栏
    /// 2. **系统设置层**：如果启用了系统设置，则在基础布局之上叠加设置面板
    /// 3. **通知层**：如果通知面板展开，则在主视图之上叠加通知组件
    /// 4. **错误提示层**：如果存在错误消息，则在最顶部显示红色错误横幅
    /// 5. **模态框层**：依次叠加各种模态框（关于、CLI 安装、重命名等）
    ///
    /// # 示例
    ///
    /// ```rust,ignore
    /// // 在应用的主循环中调用此方法
    /// fn view(&self) -> Element<Message> {
    ///     self.app.view()
    /// }
    /// ```
    pub fn view(&self) -> Element<'_, Message> {
        let wallpaper = self.appearance
            .active_theme_skin
            .as_ref()
            .and_then(|skin| skin.background_path.as_ref());
        #[cfg(not(target_arch = "wasm32"))]
        if crate::app::digital_employees::is_fullscreen(self) {
            return desktop_navigation::view_layout::with_wallpaper(
                crate::app::digital_employees::page_content(self),
                wallpaper,
            );
        }

        #[cfg(not(target_arch = "wasm32"))]
        let fullscreen_preview = crate::app::shiju_apps::preview::is_fullscreen(self);

        let mut top = components::top_bar::view(self);
        let mut tab_bar = components::tab_bar::view(self);
        let theme = &self.appearance.app_theme;
        if self.appearance.active_custom_theme_id.as_deref() == Some(desktop_theme::SHIJU_THEME_ID)
            && !theme.extended_palette().is_dark
        {
            // 识矩导航用深色底与浅色字，沿用桌面顶栏与标签的交互样式。
            let palette = theme.palette();
            let navigation_theme = iced::Theme::custom(
                "ShiJu Navigation",
                iced::theme::Palette {
                    background: palette.text,
                    text: palette.background,
                    ..palette
                },
            );
            top = iced::widget::themer(Some(navigation_theme.clone()), top)
                .background(|theme| theme.palette().background.into())
                .into();
            tab_bar = iced::widget::themer(Some(navigation_theme), tab_bar).into();
        }

        // 根据当前屏幕状态选择对应的内容视图
        let content: Element<'_, Message> = match self.navigation_tabs.screen {
            Screen::Home => views::home::view(self),
            Screen::Project => views::project::view(self),
            Screen::Preview => components::preview_panel::view(self),
            Screen::Apps => views::apps::view(self),
            #[cfg(not(target_arch = "wasm32"))]
            screen @ (Screen::CliWorkbench | Screen::AppTerminal) => {
                use crate::app::cli_workbench::{Surface, view};
                match (self.main_window_id, Surface::from_screen(screen)) {
                    (Some(id), Some(surface)) => view(self, id, surface),
                    _ => iced::widget::Space::new().into(),
                }
            }
            #[cfg(not(target_arch = "wasm32"))]
            Screen::GitWorkbench => crate::app::git_workbench::view(self),
            Screen::Usage => views::usage::view(self),
            Screen::Knowledge => views::knowledge::view(self),
            Screen::WorkflowTool => crate::apps::workflow::view(self),
            Screen::WorkflowManager => views::workflow_manager::view(self),
            Screen::ThirdPartyAgents => components::third_party_settings::standalone(self),
            Screen::Projects => views::project::with_session_sidebar(
                self,
                components::system_settings_projects::page(self),
            ),
            Screen::AgentManagement(page) => views::project::with_session_sidebar(
                self,
                components::system_settings_agents::management_view(self, page),
            ),
            Screen::Cron => views::project::with_session_sidebar(
                self,
                components::system_settings_cron::page(self),
            ),
            Screen::TaskBoard => views::task_board::view(self),
            #[cfg(not(target_arch = "wasm32"))]
            Screen::DigitalEmployees => crate::app::digital_employees::view(self),
            #[cfg(not(target_arch = "wasm32"))]
            Screen::ShijuApps => self.shiju_app_preview.as_ref().map_or_else(
                || views::expert_hub::shiju_apps::view(self),
                |preview| {
                    let content = crate::app::shiju_apps::preview::view(self, preview);
                    if fullscreen_preview {
                        content
                    } else {
                        views::project::with_session_sidebar(self, content)
                    }
                },
            ),
            #[cfg(not(target_arch = "wasm32"))]
            Screen::ShijuSkills => views::expert_hub::shiju_skills_view(self),
            #[cfg(not(target_arch = "wasm32"))]
            Screen::ExpertHub => views::expert_hub::view(self),
        };

        // 将内容视图包装在容器中，使其填充整个可用空间
        let content: Element<'_, Message> = iced::widget::container(content)
            .width(iced::Length::Fill)
            .height(iced::Length::Fill)
            .into();

        #[cfg(not(target_arch = "wasm32"))]
        let content = if self.navigation_tabs.screen == Screen::Project {
            content
        } else {
            views::project::with_terminal_dock(self, content)
        };

        // 构建状态栏组件
        let status_bar: Element<'_, Message> = app_view_status::status_bar(self);

        #[cfg(not(target_arch = "wasm32"))]
        let workbench_active = matches!(
            self.navigation_tabs.screen,
            Screen::CliWorkbench | Screen::AppTerminal | Screen::GitWorkbench
        );
        #[cfg(target_arch = "wasm32")]
        let workbench_active = false;
        #[cfg(not(target_arch = "wasm32"))]
        let workbench_active = workbench_active
            || (self.navigation_tabs.screen == Screen::ShijuApps && self.shiju_app_preview.is_some());
        let desktop_tab_active = workbench_active || self.navigation_tabs.screen == Screen::TaskBoard;
        let mobile_shell = !desktop_tab_active
            && self.mobile_layout.mode() == crate::app::state::LayoutMode::Mobile;
        let main_view: Element<'_, Message> = if mobile_shell {
            views::mobile::narrow_view(self)
        } else if self.navigation_panels.show_system_settings {
            let settings_content = components::system_settings::view(self);
            #[cfg(not(target_arch = "wasm32"))]
            let settings_content = views::project::with_terminal_dock(
                self,
                iced::widget::container(settings_content).height(iced::Length::Fill).into(),
            );
            let settings = iced::widget::column![top, settings_content];
            #[cfg(not(target_arch = "wasm32"))]
            let settings = settings.push(status_bar);
            settings
                .width(iced::Length::Fill)
                .height(iced::Length::Fill)
                .into()
        } else if show_tab_bar(self.navigation_tabs.screen, self.navigation_mode.workspace_mode) {
            // 组装主视图：垂直排列顶部栏、标签栏、内容区域和状态栏
            iced::widget::column![top, tab_bar, content, status_bar]
                .width(iced::Length::Fill)
                .height(iced::Length::Fill)
                .into()
        } else {
            iced::widget::column![top, content, status_bar]
                .width(iced::Length::Fill)
                .height(iced::Length::Fill)
                .into()
        };

        // Keep bright wallpapers out of the dark desktop tools' gutters and chrome.
        let solid_background = wallpaper.is_some()
            && !mobile_shell
            && (desktop_tab_active
                || self.navigation_panels.show_system_settings
                || matches!(
                    self.navigation_tabs.screen,
                    Screen::Preview | Screen::Apps | Screen::Usage
                ));
        let main_view = iced::widget::container(main_view)
            .width(iced::Length::Fill)
            .height(iced::Length::Fill)
            .style(move |theme: &iced::Theme| {
                if solid_background && theme.extended_palette().is_dark {
                    iced::widget::container::background(theme.palette().background)
                } else {
                    iced::widget::container::Style::default()
                }
            })
            .into();

        #[cfg(not(target_arch = "wasm32"))]
        let main_view = if mobile_shell {
            main_view
        } else {
            crate::app::project_switcher::with_switcher(self, main_view)
        };

        let main_view = if components::system_settings_skills::is_visible(self) {
            components::system_settings_skills::view_overlays(self, main_view)
        } else {
            main_view
        };

        let main_view = if components::system_settings_cron::visible(self) {
            let base = components::system_settings_cron::view_overlays(self, main_view);
            components::system_settings_channels::view_overlays(self, base)
        } else {
            main_view
        };

        let main_view = components::system_settings_agents::management_overlays(self, main_view);
        #[cfg(target_os = "macos")]
        let main_view = if components::system_settings_mcp::is_visible(self) {
            crate::app::mcp_link_preview::overlay(self, main_view)
        } else {
            main_view
        };

        let editor_settings_screen =
            matches!(self.navigation_tabs.screen, Screen::Project | Screen::Preview);
        #[cfg(not(target_arch = "wasm32"))]
        let editor_settings_screen =
            editor_settings_screen || self.navigation_tabs.screen == Screen::GitWorkbench;
        let main_view = if self.preview_state.show_preview_settings
            && !self.navigation_panels.show_system_settings
            && editor_settings_screen
        {
            components::preview_panel::build_settings_overlay(self, main_view)
        } else {
            main_view
        };

        let main_view = if self.notification_state.notifications_expanded {
            desktop_navigation::view_layout::with_notifications(
                main_view,
                components::notification::view(self),
            )
        } else {
            main_view
        };

        // 如果存在错误消息，则在最顶部显示红色错误横幅
        // 错误横幅包含错误文本和关闭按钮
        let root_content = if let Some(error) = &self.input_feedback.error_message {
            desktop_navigation::view_layout::with_error(
                main_view,
                crate::app::i18n::I18n::new(self.general_settings.desktop_locale),
                self.render_input_error(crate::app::i18n::input::ErrorField::General, error),
                Message::CloseError,
            )
        } else {
            main_view
        };

        #[cfg(not(target_arch = "wasm32"))]
        let root_content = crate::app::cli_workbench::terminal_overlay(self, root_content);
        let root_content = views::task_board::with_create_modal(self, root_content);
        let root_content = if self.navigation_tabs.screen == Screen::TaskBoard
            && !self.navigation_panels.show_system_settings
            && self.task_board.task_board_create_modal_open
            && self.task_board.create.editor == Some(desktop_task_board::creation::Field::PropertyDefinition)
        {
            components::system_settings::task_settings::properties::overlay(self, root_content)
        } else {
            root_content
        };
        let root_content = views::task_board::with_search_modal(self, root_content);
        let root_content = views::task_board::with_work_log_modal(self, root_content);
        let root_content = views::workflow_manager::with_project_drawer(self, root_content);
        let root_content = views::task_board::with_project_access_dialog(self, root_content);

        // 如果显示了"关于"模态框，则在根内容之上叠加
        let root_content: Element<'_, Message> = if self.navigation_panels.show_about_modal {
            iced::widget::stack![root_content, components::about_modal::view(self)].into()
        } else {
            root_content
        };

        // 如果显示了 CLI 安装提示模态框，则在根内容之上叠加
        let root_content: Element<'_, Message> = if self.update_panel.show_cli_install_modal {
            let modal = if self.update_panel.cli_install_modal_use_app_update_action
                || self.update_panel.cli_install_modal_show_update_action
            {
                components::install_cli_modal::view_app_update(self)
            } else {
                components::install_cli_modal::view_localized(
                    crate::app::i18n::I18n::new(self.general_settings.desktop_locale),
                    &self.update_panel.cli_install_modal_title,
                    &self.update_panel.cli_install_modal_message,
                )
            };
            iced::widget::stack![root_content, modal].into()
        } else {
            root_content
        };

        #[cfg(not(target_arch = "wasm32"))]
        let root_content = components::install_web_modal::with_modal(self, root_content);

        // 依次叠加各种功能性模态框
        // 文件树删除确认模态框
        let root_content = app_view_modals::with_file_tree_delete_confirm(self, root_content);
        // 会话重命名模态框
        let root_content = app_view_modals::with_session_rename(self, root_content);
        #[cfg(not(target_arch = "wasm32"))]
        let root_content = views::task_board::modals::with_quick_actions(self, root_content);
        // 项目编辑模态框
        let root_content = app_view_modals::with_project_edit(self, root_content);
        let root_content = app_view_modals::with_git_diff_overlays(self, root_content);
        let root_content = app_view_modals::with_account_details(self, root_content);
        let root_content = app_view_modals::with_chat_reset_dialog(self, root_content);
        let root_content = app_view_modals::with_chat_fork_dialog(self, root_content);
        #[cfg(not(target_arch = "wasm32"))]
        let root_content = crate::app::digital_employees::chat_picker::with_modal(self, root_content);
        let root_content = app_view_modals::with_recent_project_remove_confirm(self, root_content);
        #[cfg(not(target_arch = "wasm32"))]
        let root_content = crate::app::workbench_projects::with_remove_confirmation(self, root_content);
        #[cfg(not(target_arch = "wasm32"))]
        let root_content = views::task_board::with_new_project_dialog(self, root_content);
        let root_content =
            components::system_settings_skills::with_plugin_install(self, root_content);
        // 确认对话框（问题模态框）
        let root_content = app_view_modals::with_question_modal(self, root_content);
        let root_content = app_view_modals::with_permission_modal(self, root_content);
        let root_content = components::search_panel::with_overlay(self, root_content);

        let root_content = app_view_modals::with_size_modal(self, root_content);
        #[cfg(not(target_arch = "wasm32"))]
        let root_content = app_view_modals::with_voice_chat(self, root_content);

        #[cfg(not(target_arch = "wasm32"))]
        let root_content = components::voice_onboarding::with_onboarding(self, root_content);

        #[cfg(not(target_arch = "wasm32"))]
        let root_content = app_view_status::with_install_confirmation(self, root_content);

        #[cfg(not(target_arch = "wasm32"))]
        let root_content = crate::app::chat_image_preview::with_preview(self, root_content);

        // 保留固定的 toast 宿主，避免提示显隐改变根树结构并重置页面滚动、焦点等状态。
        let root_content: Element<'_, Message> = {
            // 询问弹窗已预留自己的反馈区，避免浮层遮住固定操作按钮。
            let toast = if self.session_state.question_modal_request.is_some()
                || self.session_state.permission_modal_request.is_some()
            {
                iced::widget::Space::new().into()
            } else {
                components::toast::view(self)
            };
            // Leave the creation panel's fixed actions below the toast.
            let toast_bottom = if self.navigation_tabs.screen == Screen::TaskBoard
                && !self.navigation_panels.show_system_settings
                && self.task_board.task_board_create_modal_open
                && !self.task_board.task_board_settings_modal_open
            {
                98
            } else {
                44
            };
            let alignment = if self.toast_state.active_toast.as_ref().is_some_and(|toast| {
                matches!(toast.kind, crate::app::state::ToastKind::Summary { .. })
            }) {
                iced::alignment::Horizontal::Center
            } else {
                iced::alignment::Horizontal::Right
            };
            desktop_navigation::view_layout::with_toast(root_content, toast, toast_bottom, alignment)
        };

        desktop_navigation::view_layout::with_wallpaper(root_content, wallpaper)
    }
}

fn show_tab_bar(_screen: Screen, _workspace_mode: WorkspaceMode) -> bool {
    true
}

#[cfg(test)]
#[path = "app_view_tests.rs"]
mod app_view_tests;
