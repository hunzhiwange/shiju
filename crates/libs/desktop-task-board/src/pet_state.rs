pub const TASK_PET_CARD_HEIGHT: f32 = 62.0;
pub const TASK_PET_CARD_REPLY_HEIGHT: f32 = 110.0;
pub const TASK_PET_CARD_SPACING: f32 = 8.0;
pub const TASK_PET_LIST_HEIGHT: f32 =
    TASK_PET_CARD_HEIGHT * 3.0 + TASK_PET_CARD_SPACING * 2.0;
pub const TASK_PET_STACK_DEPTH: usize = 3;
pub const TASK_PET_STACK_OFFSET: f32 = 8.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskPetAvatarKind {
    None,
    Robot,
    Beauty,
    Handsome,
}

impl TaskPetAvatarKind {
    pub fn next(self) -> Self {
        match self {
            Self::None => Self::Robot,
            Self::Robot => Self::Beauty,
            Self::Beauty => Self::Handsome,
            Self::Handsome => Self::Robot,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskPetStatus {
    Running,
    Completed,
}

#[derive(Debug, Clone)]
pub struct TaskPetItem {
    pub request_id: u64,
    pub session_id: String,
    pub title: String,
    pub detail: String,
    pub detail_feedback: Option<desktop_i18n::input::Feedback>,
    pub project: Option<String>,
    pub status: TaskPetStatus,
    pub last_click_at: Option<web_time::Instant>,
}

pub fn set_task_pet_scale(current: &mut f32, scale: f32) -> Result<(), &'static str> {
    if !scale.is_finite() {
        return Err("伙伴大小必须是有限数值");
    }
    *current = scale.clamp(0.5, 2.0);
    Ok(())
}

pub fn apply_task_pet_preferences(
    cfg: &serde_json::Value,
    avatar: &mut TaskPetAvatarKind,
    scale: &mut f32,
    visible: &mut bool,
) {
    let Some(preferences) = cfg.get("mini_companion").and_then(serde_json::Value::as_object) else {
        return;
    };
    if let Some(value) = preferences.get("avatar")
        && let Ok(value) = serde_json::from_value(value.clone())
    {
        *avatar = value;
    }
    if let Some(value) = preferences.get("scale").and_then(serde_json::Value::as_f64) {
        let _ = set_task_pet_scale(scale, value.clamp(0.5, 2.0) as f32);
    }
    if let Some(value) = preferences.get("visible").and_then(serde_json::Value::as_bool) {
        *visible = value;
    }
}

pub struct State {
    pub controls: crate::pet_view::PetControls,
    pub task_pet_scroll_id: iced::widget::Id,
    pub task_pet_position: iced::Point,
    pub task_pet_collapsed: bool,
    pub task_pet_dragging: bool,
    pub task_pet_drag_anchor: Option<iced::Point>,
    pub task_pet_drag_start: iced::Point,
    pub task_pet_drag_direction: i8,
    pub task_pet_walk_until_ms: u64,
    pub task_pet_avatar_kind: TaskPetAvatarKind,
    pub task_pet_scale: f32,
    pub task_pet_size_draft: Option<f32>,
    pub task_pet_items: Vec<TaskPetItem>,
    pub last_dismissed_reminder: Option<TaskPetItem>,
    pub task_pet_hovered_request_id: Option<u64>,
    pub task_pet_reply_request_id: Option<u64>,
    pub task_pet_reply_input: String,
    pub task_pet_dismissed_request_ids: std::collections::HashSet<u64>,
}
impl State {
    pub fn new() -> Self {
        Self {
            controls: crate::pet_view::PetControls::default(),
            task_pet_scroll_id: iced::widget::Id::new("task_pet"),
            task_pet_position: iced::Point::new(620.0, 96.0),
            task_pet_collapsed: true,
            task_pet_dragging: false,
            task_pet_drag_anchor: None,
            task_pet_drag_start: iced::Point::ORIGIN,
            task_pet_drag_direction: 1,
            task_pet_walk_until_ms: 0,
            task_pet_avatar_kind: TaskPetAvatarKind::Robot,
            task_pet_scale: 1.0,
            task_pet_size_draft: None,
            task_pet_items: Vec::new(),
            last_dismissed_reminder: None,
            task_pet_hovered_request_id: None,
            task_pet_reply_request_id: None,
            task_pet_reply_input: String::new(),
            task_pet_dismissed_request_ids: std::collections::HashSet::new(),
        }
    }
}

impl Default for State {
    fn default() -> Self {
        Self::new()
    }
}

impl State {
    pub fn window_size(&self, feedback: bool, now: iced::time::Instant) -> iced::Size {
        let avatar = if self.task_pet_avatar_kind == TaskPetAvatarKind::None {
            0.0
        } else {
            crate::pet_interaction::task_pet_avatar_bounds(
                &self.task_pet_avatar_kind, &self.task_pet_scale, &self.task_pet_size_draft,
            )
        };
        self.controls.window_size(avatar, self.reminder_height(), feedback, now)
    }

    pub fn reminder_height(&self) -> f32 {
        if self.controls.reminders_open {
            crate::task_pet::reminder_height(
                &self.task_pet_items,
                self.task_pet_reply_request_id,
                !self.task_pet_collapsed,
            )
        } else {
            0.0
        }
    }

    pub fn interaction<'a>(
        &'a mut self,
        robot_hovered: &'a mut bool,
        window_size: (f32, f32),
        now_ms: u64,
    ) -> crate::pet_interaction::TaskPetState<'a> {
        crate::pet_interaction::TaskPetState {
            task_pet_avatar_kind: &mut self.task_pet_avatar_kind,
            task_pet_collapsed: &mut self.task_pet_collapsed,
            task_pet_dismissed_request_ids: &mut self.task_pet_dismissed_request_ids,
            task_pet_drag_anchor: &mut self.task_pet_drag_anchor,
            task_pet_drag_direction: &mut self.task_pet_drag_direction,
            task_pet_drag_start: &mut self.task_pet_drag_start,
            task_pet_dragging: &mut self.task_pet_dragging,
            task_pet_hovered_request_id: &mut self.task_pet_hovered_request_id,
            task_pet_items: &mut self.task_pet_items,
            task_pet_position: &mut self.task_pet_position,
            task_pet_reply_input: &mut self.task_pet_reply_input,
            task_pet_reply_request_id: &mut self.task_pet_reply_request_id,
            task_pet_robot_hovered: robot_hovered,
            task_pet_scale: &mut self.task_pet_scale,
            task_pet_size_draft: &mut self.task_pet_size_draft,
            task_pet_walk_until_ms: &mut self.task_pet_walk_until_ms,
            window_size,
            now_ms,
        }
    }
}
