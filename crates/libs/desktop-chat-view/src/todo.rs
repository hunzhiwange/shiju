use desktop_ui_controls::todo_panel::TodoPanelPlacement;
pub struct State {
    pub chat_todo_expanded: bool,
    pub chat_todo_anim: f32,
    pub chat_todo_placement: TodoPanelPlacement,
    pub chat_todo_session_id: Option<String>,
    pub chat_todo_items: Vec<todo_types::Todo>,
}
impl State {
    pub fn new() -> Self {
        Self {
            chat_todo_expanded: true,
            chat_todo_anim: 1.0,
            chat_todo_placement: TodoPanelPlacement::ChatTopRight,
            chat_todo_session_id: None,
            chat_todo_items: vec![],
        }
    }
}

impl Default for State {
    fn default() -> Self {
        Self::new()
    }
}
