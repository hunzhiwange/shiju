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
    /// The host selects the matching window state before borrowing the view.
    pub fn view_window(&self, window: iced::window::Id) -> Element<'_, Message> {
        debug_assert!(!self.main_windows.contains(window) || self.main_window_id == Some(window));
        if crate::app::resource_tabs::memos::owns_window(self, window) {
            let base = crate::app::resource_tabs::memos::floating_view(self, window);
            #[cfg(not(target_arch = "wasm32"))]
            let base = crate::app::chat_image_preview::with_preview(self, Some(window), base);
            return base;
        }
        if crate::app::resource_tabs::stickies::owns_window(self, window) {
            let base = crate::app::resource_tabs::stickies::floating_view(self, window);
            #[cfg(not(target_arch = "wasm32"))]
            let base = crate::app::chat_image_preview::with_preview(self, Some(window), base);
            return base;
        }
        if self.task_pet_window_id == Some(window) {
            components::task_pet::window(self)
        } else {
            let content = self.view_main_window();
            content.map(move |msg| super::app_update::wrap_for_window(window, msg))
        }
    }

    fn view_main_window(&self) -> Element<'_, Message> {
        #[cfg(not(target_arch = "wasm32"))]
        if self.main_window_view_kind() == MainWindowViewKind::StartupTransition {
            return components::startup_transition::view(
                crate::app::i18n::I18n::new(self.general_settings.desktop_locale),
                &self.startup_state,
                self.status_animation_frame,
                &self.appearance.app_theme,
            );
        }

        self.view()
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

    pub(in crate::app) fn view_tab_page(
        &self,
        screen: Screen,
        tab_id: Option<&str>,
    ) -> Element<'_, Message> {
        #[cfg(not(target_arch = "wasm32"))]
        let fullscreen_preview = desktop_ui_controls::shiju_cloud_enabled()
            && crate::app::shiju_apps::preview::is_fullscreen(self);

        match screen {
            screen if !screen.visible() => views::home::view(self),
            Screen::Home => views::home::view(self),
            Screen::Project => {
                match tab_id.and_then(desktop_navigation::panel::tabs::parse_work_resource_tab_id) {
                    Some(id) => crate::app::resource_tabs::view(self, id),
                    None => views::project::view(self),
                }
            }
            Screen::Preview => components::preview_panel::standalone_view(self),
            #[cfg(not(target_arch = "wasm32"))]
            Screen::CliWorkbench => match self.main_window_id {
                Some(id) => crate::app::cli_workbench::view(self, id),
                None => iced::widget::Space::new().into(),
            },
            #[cfg(not(target_arch = "wasm32"))]
            Screen::GitWorkbench => {
                use crate::app::git_workbench::{Tab, view};
                view(self, tab_id.and_then(Tab::from_id).unwrap_or_default())
            }
            Screen::Usage => views::usage::view(self),
            Screen::Knowledge => views::knowledge::view(self),
            Screen::WorkflowTool => crate::apps::workflow::view(self),
            Screen::WorkflowManager => views::workflow_manager::view(self),
            Screen::ThirdPartyAgents => components::third_party_settings::view(self),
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
            Screen::TaskBoard if self.resource_tabs.boards.mounted().is_some() => {
                crate::app::resource_tabs::board::preview(self, None)
            }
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
            Screen::WebviewBookmarks => crate::app::webview_runtime::download_tab::library::view(self, false),
            #[cfg(not(target_arch = "wasm32"))]
            Screen::WebviewPasswords => crate::app::webview_runtime::download_tab::library::view(self, true),
            #[cfg(not(target_arch = "wasm32"))]
            Screen::WebviewDownloads => crate::app::webview_runtime::download_tab::view(self),
            #[cfg(not(target_arch = "wasm32"))]
            Screen::ShijuSkills => views::expert_hub::shiju_skills_view(self),
            #[cfg(not(target_arch = "wasm32"))]
            Screen::ExpertHub => views::expert_hub::view(self),
        }
    }

    pub fn view(&self) -> Element<'_, Message> {
        let wallpaper = self
            .appearance
            .active_theme_skin
            .as_ref()
            .and_then(|skin| skin.background_path.as_ref());
        let frosted_wallpaper = self.appearance.frosted_wallpaper_handle().cloned();
        let glass_tokens = &self.appearance.glass_tokens;
        let canvas_scrim = (glass_tokens.quality_mode
            != config_ui::VisualQualityMode::ReducedTransparency
            && !components::top_bar::is_panoramic_theme(self))
        .then_some(glass_tokens.canvas_bg);
        #[cfg(not(target_arch = "wasm32"))]
        if desktop_ui_controls::shiju_cloud_enabled()
            && crate::app::digital_employees::is_fullscreen(self)
        {
            return desktop_navigation::view_layout::with_frosted_wallpaper(
                crate::app::digital_employees::page_content(self),
                wallpaper,
                frosted_wallpaper,
                canvas_scrim,
            );
        }

        let mut top = components::top_bar::view(self);
        let mut tab_bar = components::tab_bar::view(self);
        let theme = &self.appearance.app_theme;
        let classic_chrome = components::top_bar::classic_theme_chrome(self);
        if self.appearance.active_custom_theme_id.as_deref() == Some(desktop_theme::SHIJU_THEME_ID)
            && !theme.extended_palette().is_dark
        {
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
            tab_bar = iced::widget::themer(Some(navigation_theme), tab_bar)
                .background(|theme| theme.palette().background.into())
                .into();
        } else if let Some(chrome) = classic_chrome {
            top = iced::widget::themer(Some(chrome.titlebar_theme()), top).into();
        }

        let resource_tab = crate::app::message::view::panel::tabs::active_work_resource_tab(self);
        let content = crate::app::resource_tabs::main_tab_view(self);

        let content: Element<'_, Message> = iced::widget::container(content)
            .width(iced::Length::Fill)
            .height(iced::Length::Fill)
            .into();

        #[cfg(not(target_arch = "wasm32"))]
        let content = if self.navigation_tabs.screen == Screen::Project
            && !(resource_tab.is_some() && self.terminal.is_resource_tab_visible())
        {
            content
        } else {
            views::project::with_terminal_dock(self, content)
        };

        // Session change headers also open this menu when the conversation pane is hidden.
        let content = if matches!(self.navigation_tabs.screen, Screen::Project | Screen::Preview) {
            components::chat_panel::chat_panel_context_menu_overlay(self, content)
        } else {
            content
        };

        let status_bar: Element<'_, Message> = app_view_status::status_bar(self);

        #[cfg(not(target_arch = "wasm32"))]
        let workbench_active = matches!(
            self.navigation_tabs.screen,
            Screen::CliWorkbench | Screen::GitWorkbench | Screen::WebviewBookmarks | Screen::WebviewPasswords | Screen::WebviewDownloads
        );
        #[cfg(target_arch = "wasm32")]
        let workbench_active = false;
        #[cfg(not(target_arch = "wasm32"))]
        let workbench_active = workbench_active
            || (self.navigation_tabs.screen == Screen::ShijuApps
                && self.shiju_app_preview.is_some());
        let desktop_tab_active = workbench_active
            || self.navigation_tabs.screen == Screen::TaskBoard
            || resource_tab.is_some();
        let mobile_shell = !desktop_tab_active
            && self.mobile_layout.mode() == crate::app::state::LayoutMode::Mobile;

        #[cfg(not(target_arch = "wasm32"))]
        let terminal_fullscreen = self.terminal.is_fullscreen;
        #[cfg(target_arch = "wasm32")]
        let terminal_fullscreen = false;
        let high_frequency_surface = desktop_tab_active
            || terminal_fullscreen
            || self.navigation_panels.show_system_settings
            || matches!(self.navigation_tabs.screen, Screen::Preview | Screen::Usage);
        let glass_chrome =
            !mobile_shell && classic_chrome.is_some_and(|chrome| chrome.is_windows_7_glass());
        let show_native_glass = glass_chrome && self.appearance.native_backdrop_active;
        // The bundled wallpaper covers the native material when it is drawn behind the bars.
        let (wallpaper, frosted_wallpaper) =
            if show_native_glass { (None, None) } else { (wallpaper, frosted_wallpaper) };
        let show_ava_wallpaper = wallpaper.is_some()
            && components::top_bar::is_panoramic_theme(self)
            && matches!(
                classic_chrome,
                Some(components::top_bar::ClassicThemeChrome::AvaWarfareLight
                    | components::top_bar::ClassicThemeChrome::AvaWarfareDark)
            );
        let use_opaque_surface = !mobile_shell && high_frequency_surface && !show_ava_wallpaper;
        let opaque_for_backdrop = self.appearance.native_backdrop_active && use_opaque_surface;
        let solid_background = wallpaper.is_some() && use_opaque_surface;
        let surface_style = move |theme: &iced::Theme| {
            if show_native_glass
                || opaque_for_backdrop
                || (solid_background && theme.extended_palette().is_dark)
            {
                iced::widget::container::background(theme.palette().background)
            } else {
                iced::widget::container::Style::default()
            }
        };
        let content: Element<'_, Message> = if glass_chrome {
            iced::widget::container(content)
                .width(iced::Length::Fill)
                .height(iced::Length::Fill)
                .style(surface_style)
                .into()
        } else {
            content
        };
        let main_view: Element<'_, Message> = if mobile_shell {
            views::mobile::narrow_view(self)
        } else if self.navigation_panels.show_system_settings {
            let settings_content = components::system_settings::view(self);
            #[cfg(not(target_arch = "wasm32"))]
            let settings_content = views::project::with_terminal_dock(
                self,
                iced::widget::container(settings_content).height(iced::Length::Fill).into(),
            );
            let settings = iced::widget::column![top];
            #[cfg(not(target_arch = "wasm32"))]
            let settings = if components::system_settings::task_settings::on_board(self) {
                settings.push(tab_bar)
            } else {
                settings
            };
            let settings_content: Element<'_, Message> = if glass_chrome {
                iced::widget::container(settings_content)
                    .width(iced::Length::Fill)
                    .height(iced::Length::Fill)
                    .style(surface_style)
                    .into()
            } else {
                settings_content
            };
            let settings = settings.push(settings_content);
            #[cfg(not(target_arch = "wasm32"))]
            let settings = settings.push(status_bar);
            settings.width(iced::Length::Fill).height(iced::Length::Fill).into()
        } else if show_tab_bar(self.navigation_tabs.screen, self.navigation_mode.workspace_mode) {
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

        let main_view = iced::widget::container(main_view)
            .width(iced::Length::Fill)
            .height(iced::Length::Fill)
            .style(move |theme: &iced::Theme| {
                if glass_chrome {
                    iced::widget::container::Style::default()
                } else {
                    surface_style(theme)
                }
            })
            .into();

        #[cfg(not(target_arch = "wasm32"))]
        let main_view = if mobile_shell {
            main_view
        } else {
            crate::app::project_switcher::with_switcher(self, main_view)
        };

        // Process-wide dialogs and notifications belong to the foreground window.
        if self.main_windows.is_background_update() {
            let base = desktop_navigation::view_layout::with_toast(
                main_view,
                iced::widget::Space::new().into(),
                0,
                iced::alignment::Horizontal::Right,
            );
            return desktop_navigation::view_layout::with_frosted_wallpaper(
                base,
                wallpaper,
                frosted_wallpaper,
                canvas_scrim,
            );
        }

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

        let root_content = if let Some(error) = &self.input_feedback.error_message {
            desktop_navigation::view_layout::with_error_with_glass(
                main_view,
                crate::app::i18n::I18n::new(self.general_settings.desktop_locale),
                self.render_input_error(crate::app::i18n::input::ErrorField::General, error),
                Message::CloseError,
                Some(glass_tokens),
            )
        } else {
            main_view
        };

        #[cfg(not(target_arch = "wasm32"))]
        let root_content = crate::app::cli_workbench::terminal_overlay(self, root_content);
        let root_content = views::task_board::with_create_modal(self, root_content);
        let root_content = if self.task_board_active()
            && !self.navigation_panels.show_system_settings
            && self.task_board.task_board_create_modal_open
            && self.task_board.create.editor
                == Some(desktop_task_board::creation::Field::PropertyDefinition)
        {
            components::system_settings::task_settings::properties::overlay(self, root_content)
        } else {
            root_content
        };
        let root_content = views::task_board::with_search_modal(self, root_content);
        let root_content = views::task_board::with_work_log_modal(self, root_content);
        let root_content = views::workflow_manager::with_project_drawer(self, root_content);
        let root_content = views::task_board::with_project_access_dialog(self, root_content);

        let root_content: Element<'_, Message> = if self.navigation_panels.show_about_modal {
            iced::widget::stack![root_content, components::about_modal::view(self)].into()
        } else {
            root_content
        };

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

        let root_content = app_view_modals::with_file_tree_delete_confirm(self, root_content);
        let root_content = app_view_modals::with_session_rename(self, root_content);
        let root_content = app_view_modals::with_custom_section_modal(self, root_content);
        let root_content = app_view_modals::with_create_project_modal(self, root_content);
        let root_content = crate::app::session_actions::snooze::overlay(self, root_content);
        let root_content = components::tab_bar::with_rename(self, root_content);
        let root_content = views::apps::with_launcher_modal(self, root_content);
        #[cfg(not(target_arch = "wasm32"))]
        let root_content = views::task_board::modals::with_quick_actions(self, root_content);
        let root_content = app_view_modals::with_project_edit(self, root_content);
        let root_content = app_view_modals::with_git_diff_overlays(self, root_content);
        let root_content = if desktop_ui_controls::shiju_cloud_enabled() {
            app_view_modals::with_account_details(self, root_content)
        } else {
            root_content
        };
        let root_content = app_view_modals::with_chat_reset_dialog(self, root_content);
        let root_content = app_view_modals::with_knowledge_source(self, root_content);
        let root_content = app_view_modals::with_chat_fork_dialog(self, root_content);
        #[cfg(not(target_arch = "wasm32"))]
        let root_content = if desktop_ui_controls::shiju_cloud_enabled() {
            crate::app::digital_employees::chat_picker::with_modal(self, root_content)
        } else {
            root_content
        };
        let root_content = app_view_modals::with_recent_project_remove_confirm(self, root_content);
        #[cfg(not(target_arch = "wasm32"))]
        let root_content =
            crate::app::workbench_projects::with_remove_confirmation(self, root_content);
        #[cfg(not(target_arch = "wasm32"))]
        let root_content = views::task_board::with_new_project_dialog(self, root_content);
        let root_content =
            components::system_settings_skills::with_plugin_install(self, root_content);
        let root_content =
            components::system_settings_gateway_client::with_manager(self, root_content);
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
        let root_content = crate::app::chat_image_preview::with_preview(self, None, root_content);

        let root_content: Element<'_, Message> = {
            #[cfg(not(target_arch = "wasm32"))]
            let toast_in_preview = crate::app::shiju_apps::preview::shows_download_toast(self);
            #[cfg(target_arch = "wasm32")]
            let toast_in_preview = false;
            let toast = if toast_in_preview
                || self.session_state.question_modal_request.is_some()
                || self.session_state.permission_modal_request.is_some()
            {
                iced::widget::Space::new().into()
            } else {
                components::toast::view(self)
            };
            let toast_bottom = if self.task_board_active()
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
            desktop_navigation::view_layout::with_toast(
                root_content,
                toast,
                toast_bottom,
                alignment,
            )
        };

        desktop_navigation::view_layout::with_frosted_wallpaper(
            root_content,
            wallpaper,
            frosted_wallpaper,
            canvas_scrim,
        )
    }
}

fn show_tab_bar(_screen: Screen, _workspace_mode: WorkspaceMode) -> bool {
    true
}

#[cfg(test)]
#[path = "app_view_tests.rs"]
mod app_view_tests;
