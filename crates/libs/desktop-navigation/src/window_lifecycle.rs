#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowClosedOutcome {
    Continue,
    Exit,
}

pub fn mark_window_closed(
    main_window_id: &mut Option<iced::window::Id>,
    task_pet_window_id: &mut Option<iced::window::Id>,
    closed_window_id: iced::window::Id,
) -> WindowClosedOutcome {
    if *main_window_id == Some(closed_window_id) {
        *main_window_id = None;
        *task_pet_window_id = None;
        return WindowClosedOutcome::Exit;
    }

    if *task_pet_window_id == Some(closed_window_id) {
        *task_pet_window_id = None;
    }

    if main_window_id.is_none() && task_pet_window_id.is_none() {
        WindowClosedOutcome::Exit
    } else {
        WindowClosedOutcome::Continue
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CloseRequestedWindows {
    pub main_window_id: Option<iced::window::Id>,
    pub task_pet_window_id: Option<iced::window::Id>,
}

pub fn close_requested_windows(
    main_window_id: Option<iced::window::Id>,
    task_pet_window_id: Option<iced::window::Id>,
    requested_window_id: iced::window::Id,
) -> CloseRequestedWindows {
    if main_window_id == Some(requested_window_id) {
        return CloseRequestedWindows {
            main_window_id,
            task_pet_window_id: task_pet_window_id.filter(|id| *id != requested_window_id),
        };
    }

    if task_pet_window_id == Some(requested_window_id) {
        return CloseRequestedWindows { main_window_id: None, task_pet_window_id };
    }

    CloseRequestedWindows { main_window_id: None, task_pet_window_id: None }
}

pub fn begin_shutdown(shutdown_requested: &mut bool) -> bool {
    if *shutdown_requested {
        return false;
    }
    *shutdown_requested = true;
    true
}

pub fn resize_main_window(
    main: Option<iced::window::Id>,
    window: iced::window::Id,
    size: &mut (f32, f32),
    startup_checked: &mut bool,
    blocked: bool,
    width: f32,
    height: f32,
) -> Option<iced::Size> {
    if main != Some(window) {
        return None;
    }
    let width = width.max(1.0);
    let height = height.max(1.0);
    *size = (width, height);
    if blocked || *startup_checked {
        return None;
    }
    *startup_checked = true;
    #[cfg(not(target_arch = "wasm32"))]
    if width > height * 2.0 {
        return Some(iced::Size::new(width * 0.5, height));
    }
    None
}

pub fn settle_fullscreen_layout(settling: &mut bool) {
    *settling = false;
}

pub fn title(screen: crate::ui_types::Screen, locale: config_ui::DesktopLocale) -> String {
    use crate::ui_types::Screen;
    let screen = if screen.visible() { screen } else { Screen::Home };
    match screen {
        Screen::Home => desktop_i18n::I18n::new(locale).__("识矩 - 项目").to_string(),
        Screen::Project => desktop_i18n::I18n::new(locale).__("识矩 - 项目").to_string(),
        Screen::Preview => desktop_i18n::I18n::new(locale).__("识矩 - 预览").to_string(),
        #[cfg(not(target_arch = "wasm32"))]
        Screen::CliWorkbench => format!("{} - {}", desktop_i18n::I18n::new(locale).__("识矩"), desktop_i18n::I18n::new(locale).__("我的工作台")),
        #[cfg(not(target_arch = "wasm32"))]
        Screen::GitWorkbench => format!("{} - {}", desktop_i18n::I18n::new(locale).__("识矩"), desktop_i18n::I18n::new(locale).__("Git 工作台")),
        Screen::Usage => desktop_i18n::I18n::new(locale).__("识矩 - 用量").to_string(),
        Screen::Knowledge => desktop_i18n::I18n::new(locale).__("识矩 - 知识库").to_string(),
        Screen::WorkflowTool => desktop_i18n::I18n::new(locale).__("识矩 - 工作流").to_string(),
        Screen::WorkflowManager => {
            desktop_i18n::I18n::new(locale).__("识矩 - 任务编排").to_string()
        }
        Screen::ThirdPartyAgents => format!(
            "{} - {}",
            desktop_i18n::I18n::new(locale).__("识矩"),
            desktop_i18n::I18n::new(locale).__("第三方智能体")
        ),
        Screen::Projects => desktop_i18n::I18n::new(locale).__("识矩 - 项目管理").to_owned(),
        Screen::AgentManagement(_) => {
            let i18n = desktop_i18n::I18n::new(locale);
            format!("{} - {}", i18n.__("识矩"), i18n.__("智能体"))
        }
        Screen::Cron => desktop_i18n::I18n::new(locale).__("识矩 - 定时任务").to_owned(),
        Screen::TaskBoard => desktop_i18n::I18n::new(locale).__("识矩 - 任务看板").to_string(),
        #[cfg(not(target_arch = "wasm32"))]
        Screen::DigitalEmployees => {
            desktop_i18n::I18n::new(locale).__("识矩 - 数字员工").to_string()
        }
        #[cfg(not(target_arch = "wasm32"))]
        Screen::ShijuApps => desktop_i18n::I18n::new(locale).__("识矩 - 识矩应用").to_string(),
        #[cfg(not(target_arch = "wasm32"))]
        Screen::WebviewDownloads => {
            let i18n = desktop_i18n::I18n::new(locale);
            format!("{} - {}", i18n.__("识矩"), i18n.__("下载记录"))
        }
        #[cfg(not(target_arch = "wasm32"))]
        Screen::ShijuSkills => desktop_i18n::I18n::new(locale).__("识矩 - 识矩技能").to_string(),
        #[cfg(not(target_arch = "wasm32"))]
        Screen::ExpertHub => {
            let i18n = desktop_i18n::I18n::new(locale);
            if desktop_ui_controls::shiju_cloud_enabled() {
                i18n.__("识矩 - 专家·技能·连接器").to_string()
            } else {
                format!("{} - {}", i18n.__("识矩"), i18n.__("专家 · 技能"))
            }
        }
    }
}

pub fn theme_for_surface(theme: &iced::Theme, companion: bool) -> iced::Theme {
    if companion {
        let mut palette = theme.palette();
        palette.background = iced::Color::TRANSPARENT;
        iced::Theme::custom_with_fn("VibeWindow Pet", palette, |_| *theme.extended_palette())
    } else { theme.clone() }
}
pub fn window_style(theme: &iced::Theme) -> iced::theme::Style {
    use iced::theme::Base;
    let mut style = theme.base();
    if theme.palette().background == iced::Color::TRANSPARENT { style.background_color = iced::Color::TRANSPARENT; }
    style
}
