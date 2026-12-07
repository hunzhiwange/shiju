use desktop_task_model::*;
use crate::message::TaskBoardSettingsModalTab;

pub struct Fixture {
 pub task_board_draft: TaskDraft,
 pub desktop_locale: config_ui::DesktopLocale,
 pub task_board_dragging: Option<(String, TaskStatus)>,
 pub task_board_tasks: Vec<Task>,
 pub cursor_position: iced::Point,
 pub window_size: (f32, f32),
 pub task_board_settings: TaskBoardSettings,
 pub task_board_settings_modal_tab: TaskBoardSettingsModalTab,
 pub app_theme: iced::Theme,
}
impl Fixture {
 pub fn new() -> (Self, ()) { (Self::default(), ()) }
 pub fn drag(&self) -> crate::drag::DragView<'_> { crate::drag::DragView { task_board_dragging: &self.task_board_dragging, task_board_tasks: &self.task_board_tasks, desktop_locale: self.desktop_locale, cursor_position: self.cursor_position, window_size: self.window_size } }
 pub fn settings(&self) -> crate::modals::SettingsView<'_> { crate::modals::SettingsView { task_board_settings: &self.task_board_settings, task_board_settings_modal_tab: self.task_board_settings_modal_tab, desktop_locale: self.desktop_locale, app_theme: &self.app_theme } }
}

impl Default for Fixture {
 fn default() -> Self { Self { task_board_draft: Default::default(), desktop_locale: config_ui::DesktopLocale::SimplifiedChinese, task_board_dragging: None, task_board_tasks: vec![], cursor_position: iced::Point::ORIGIN, window_size: (1200.,800.), task_board_settings: Default::default(), task_board_settings_modal_tab: Default::default(), app_theme: iced::Theme::Dark } }
}
