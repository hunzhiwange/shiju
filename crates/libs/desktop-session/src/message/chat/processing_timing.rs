use session_ui_types::{ChatMessage, ChatRole};
use session_ui_types::ProcessingTiming;

pub fn start_tail_assistant_processing(
    messages: &mut [ChatMessage],
    started_ms: u64,
) -> bool {
    let Some(message) = messages.last_mut() else {
        return false;
    };
    if message.role != ChatRole::Assistant || message.processing_timing.is_some() {
        return false;
    }

    message.processing_timing = Some(ProcessingTiming {
        started_ms,
        completed_ms: None,
        processing_elapsed_ms: Some(0),
        llm_elapsed_ms: Some(0),
    });
    true
}

pub fn complete_tail_assistant_processing(
    messages: &mut [ChatMessage],
    completed_ms: u64,
    processing_elapsed_ms: u64,
    llm_elapsed_ms: u64,
) -> bool {
    let Some(message) = messages.last_mut() else {
        return false;
    };
    if message.role != ChatRole::Assistant {
        return false;
    }
    let Some(timing) = message.processing_timing.as_mut() else {
        return false;
    };
    if timing.completed_ms.is_some() {
        return false;
    }

    timing.completed_ms = Some(completed_ms);
    timing.processing_elapsed_ms = Some(processing_elapsed_ms);
    timing.llm_elapsed_ms = Some(llm_elapsed_ms);
    true
}

pub struct ProcessingElapsed {
    pub processing_ms: u64,
    pub llm_ms: u64,
}

pub fn pause_runtime_processing_timers(
    processing_timer: &mut runtime_time::ActiveTimer,
    llm_timer: &mut runtime_time::ActiveTimer,
) -> ProcessingElapsed {
    let now = web_time::Instant::now();
    llm_timer.pause_at(now);
    processing_timer.pause_at(now);
    ProcessingElapsed {
        processing_ms: processing_timer.elapsed_ms_at(now),
        llm_ms: llm_timer.elapsed_ms_at(now),
    }
}
