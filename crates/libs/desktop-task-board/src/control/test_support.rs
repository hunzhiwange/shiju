//! 领域视图测试的内存数据，不初始化桌面或外部服务。
use super::ControlView;
use desktop_task_model::{Task, TaskBoardSettings, agent_activity::AgentEntry};

#[derive(Default)]
pub struct TestApp {
    pub desktop_locale: config_ui::DesktopLocale,
    pub viewport_width: f32,
    pub task_board_tasks: Vec<Task>,
    pub task_board_settings: TaskBoardSettings,
    pub task_board_worktree_slot_recycle_in_flight: bool,
    pub agent_entries: Vec<AgentEntry<'static>>,
}

impl TestApp {
    pub fn new() -> (Self, ()) {
        (Self::default(), ())
    }

    pub fn view(&self) -> ControlView<'_> {
        ControlView {
            desktop_locale: self.desktop_locale,
            viewport_width: self.viewport_width,
            task_board_tasks: &self.task_board_tasks,
            task_board_settings: &self.task_board_settings,
            task_board_worktree_slot_recycle_in_flight: self
                .task_board_worktree_slot_recycle_in_flight,
            agent_entries: self
                .agent_entries
                .iter()
                .map(|e| AgentEntry { key: e.key, label: e.label, enabled: e.enabled })
                .collect(),
        }
    }
}

pub async fn assert_element_draws(
    mut element: iced::Element<'_, crate::message::TaskBoardMessage>,
    theme: &iced::Theme,
    width: f32,
) {
    use iced::Color;
    use iced::advanced::renderer::Headless;

    let mut renderer = <iced::Renderer as Headless>::new(
        iced::Font::DEFAULT,
        iced::Pixels(16.0),
        Some("tiny-skia"),
    )
    .await
    .expect("tiny-skia headless renderer should be available");
    let mut tree = iced::advanced::widget::Tree::new(element.as_widget());
    let viewport = iced::Rectangle::with_size(iced::Size::new(width, 800.0));
    let node = element.as_widget_mut().layout(
        &mut tree,
        &renderer,
        &iced::advanced::layout::Limits::new(iced::Size::ZERO, viewport.size()),
    );

    element.as_widget().draw(
        &tree,
        &mut renderer,
        theme,
        &iced::advanced::renderer::Style::default(),
        iced::advanced::Layout::new(&node),
        iced::mouse::Cursor::Unavailable,
        &viewport,
    );

    let pixels = renderer.screenshot(iced::Size::new(width as u32, 800), 1.0, Color::TRANSPARENT);
    assert!(pixels.as_chunks::<4>().0.iter().any(|pixel| pixel[3] > 0));
}
