use super::*;
use tui_bottom_pane::BottomPaneParams;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ChatWidgetConfig {
    pub footer_data: V3FooterData,
    pub placeholder: String,
}

impl Default for ChatWidgetConfig {
    fn default() -> Self {
        Self {
            footer_data: V3FooterData::default(),
            placeholder: "Compose a ShiJu task".to_string(),
        }
    }
}

impl ChatWidget {
    #[must_use]
    pub fn new(config: ChatWidgetConfig) -> Self {
        let status_state = StatusState::from_task_running(config.footer_data.is_task_running);
        Self {
            bottom_pane: BottomPane::new(BottomPaneParams {
                footer_data: config.footer_data,
                placeholder: config.placeholder,
            }),
            transcript: TranscriptState::default(),
            input_queue: InputQueueState::default(),
            status_state,
            streaming: streaming::StreamingState::default(),
            turn_lifecycle: turn_lifecycle::TurnLifecycleState::default(),
            exec_state: exec_state::ExecState::default(),
            pending_file_diffs: Vec::new(),
            interrupt_state: interrupts::InterruptState::default(),
            overlay: None,
            clipboard_lease: None,
            last_rendered_width: Cell::new(None),
        }
    }
}
