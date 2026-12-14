use iced::widget::Id;
use std::collections::{HashMap, HashSet};

pub struct State {
    pub chat_markdown_selection: Option<crate::chat_ui::ChatMarkdownSelection>,
    pub chat_think_hovered_idx: Option<u64>,
    pub chat_tool_file_hovered: Option<String>,
    pub chat_tool_hovered_idx: Option<u64>,
    pub chat_explore_summary_animations:
        HashMap<u128, desktop_chat_tools::tools::explore_input::ExploreSummaryAnimationState>,
    pub tool_detail_dialog:
        Option<desktop_session::message::chat::input::tool_detail::ToolDetailDialog>,
    pub chat_think_scroll_ids: HashMap<u64, Id>,
    pub chat_stream_think_msg_idx: Option<usize>,
    pub chat_stream_think_count: usize,
    pub chat_stream_think_open_idx: Option<usize>,
    pub trajectory_search_text: String,
    pub trajectory_details: crate::trajectory::model::TrajectoryDetailsState,
    pub trajectory_controls: crate::trajectory::model::TrajectoryControlsState,
    pub trajectory_raw_loading:
        HashSet<desktop_session::message::chat::trajectory::SessionStepRawKey>,
    pub trajectory_raw_attempts:
        HashMap<desktop_session::message::chat::trajectory::SessionStepRawKey, u8>,
    pub trajectory_raw_errors:
        HashMap<desktop_session::message::chat::trajectory::SessionStepRawKey, String>,
    pub chat_stream_autoscroll_last_ms: u64,
    pub chat_autoscroll_hold_until_ms: u64,
    pub chat_autoscroll_generation: u64,
    pub chat_panel_fullscreen: bool,
    pub chat_panel_half_fullscreen: bool,
    pub show_chat_fullscreen_overlay: bool,
}
impl State {
    pub fn new() -> Self {
        Self {
            chat_markdown_selection: None,
            chat_think_hovered_idx: None,
            chat_tool_file_hovered: None,
            chat_tool_hovered_idx: None,
            chat_explore_summary_animations: HashMap::new(),
            tool_detail_dialog: None,
            chat_think_scroll_ids: HashMap::new(),
            chat_stream_think_msg_idx: None,
            chat_stream_think_count: 0,
            chat_stream_think_open_idx: None,
            trajectory_search_text: String::new(),
            trajectory_details: crate::trajectory::model::TrajectoryDetailsState::default(),
            trajectory_controls: crate::trajectory::model::TrajectoryControlsState::default(),
            trajectory_raw_loading: std::collections::HashSet::new(),
            trajectory_raw_attempts: std::collections::HashMap::new(),
            trajectory_raw_errors: std::collections::HashMap::new(),
            chat_stream_autoscroll_last_ms: 0,
            chat_autoscroll_hold_until_ms: 0,
            chat_autoscroll_generation: 0,
            chat_panel_fullscreen: false,
            chat_panel_half_fullscreen: false,
            show_chat_fullscreen_overlay: false,
        }
    }
}

impl Default for State {
    fn default() -> Self {
        Self::new()
    }
}
