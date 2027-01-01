use crate::app::components::chat_panel::message_measure::{
    ChatMessageMeasurement, collect_visible_chat_message_measurements,
};
use crate::app::{App, Message, TodoPanelPlacement, message};
use iced::Task;
use iced::widget::scrollable;
use std::time::Duration;

mod acp_options;
pub mod context;
pub mod input;
#[cfg(not(target_arch = "wasm32"))]
pub(crate) mod media_jobs;
mod processing_timing;
pub(crate) mod knowledge;
pub mod session;
pub mod stream;
mod trajectory;

#[cfg(test)]
#[path = "trajectory_tests.rs"]
mod trajectory_tests;

use desktop_session::message::chat::orchestration;
#[cfg(test)]
use orchestration::AUTOSCROLL_HOLD_MS;
use orchestration::think_block_key;

pub(crate) fn refresh_active_trajectory_raw_task(app: &mut App, session_id: &str) -> Task<Message> {
    if app.chat_view.chat_panel_mode != crate::app::state::ChatPanelMode::Trajectory {
        return Task::none();
    }
    trajectory::refresh_missing_raw_task(app, session_id, None)
}

fn now_ms() -> u64 {
    crate::app::time::now_ms()
}

pub(super) fn arm_autoscroll_hold(app: &mut App) {
    orchestration::arm_autoscroll_hold(
        &mut app.chat_interaction.chat_autoscroll_generation,
        &mut app.chat_view.chat_auto_scroll,
        &mut app.chat_interaction.chat_autoscroll_hold_until_ms,
        now_ms(),
    );
}

pub(super) fn focus_chat_on_turn(app: &mut App, user_index: usize) -> bool {
    if user_index >= app.chat_view.chat_virtualizer.len() {
        return false;
    }

    app.chat_view.chat_auto_scroll = false;
    app.chat_view.chat_virtualizer.focus_turn_on_user(user_index);
    app.sync_chat_virtualizer_compat_fields();
    true
}

pub(super) fn scroll_chat_to_bottom_task(app: &mut App) -> Task<Message> {
    arm_autoscroll_hold(app);
    app.chat_view.chat_virtualizer.snap_to_tail();
    app.sync_chat_scroll_compat_fields();
    iced::widget::operation::snap_to(
        app.chat_view.chat_scroll_id.clone(),
        scrollable::RelativeOffset { x: Some(0.0), y: Some(1.0) },
    )
    .map(|_: ()| Message::CopyDone)
}

pub(super) fn scroll_chat_to_turn_top_task(app: &mut App, user_index: usize) -> Task<Message> {
    if !focus_chat_on_turn(app, user_index) {
        return Task::none();
    }

    // Until the first scrollable layout, the estimated fraction uses a zero-height viewport.
    // Pin to the end so the first overflow doesn't look like a manual scroll into history.
    let view = &app.chat_view.chat_virtualizer;
    let relative_y = if view.viewport_height_px() > 0.0 { view.relative_y() } else { 1.0 };

    Task::batch([
        iced::widget::operation::snap_to(
            app.chat_view.chat_scroll_id.clone(),
            scrollable::RelativeOffset { x: Some(0.0), y: Some(relative_y) },
        )
        .map(|_: ()| Message::CopyDone),
        measure_visible_chat_messages_task(app),
    ])
}

pub(super) fn throttled_stream_autoscroll_task(app: &mut App) -> Option<Task<Message>> {
    if !orchestration::stream_autoscroll_due(
        app.chat_view.chat_auto_scroll, &mut app.chat_interaction.chat_stream_autoscroll_last_ms, now_ms(),
    ) {
        return None;
    }
    Some(scroll_chat_to_bottom_task(app))
}

pub(super) fn scroll_chat_to_bottom_with_followups(app: &mut App) -> Task<Message> {
    arm_autoscroll_hold(app);
    app.chat_view.chat_virtualizer.snap_to_tail();
    app.sync_chat_virtualizer_compat_fields();
    Task::batch([
        iced::widget::operation::snap_to(
            app.chat_view.chat_scroll_id.clone(),
            scrollable::RelativeOffset { x: Some(0.0), y: Some(1.0) },
        )
        .map(|_: ()| Message::CopyDone),
        message::after(
            Duration::from_millis(16),
            Message::Chat(Box::new(ChatMessage::FollowupScrollToBottom {
                session_id: app.session_state.active_session_id.clone(),
                generation: app.chat_interaction.chat_autoscroll_generation,
            })),
        ),
        message::after(
            Duration::from_millis(48),
            Message::Chat(Box::new(ChatMessage::FollowupScrollToBottom {
                session_id: app.session_state.active_session_id.clone(),
                generation: app.chat_interaction.chat_autoscroll_generation,
            })),
        ),
        message::after(
            Duration::from_millis(96),
            Message::Chat(Box::new(ChatMessage::FollowupScrollToBottom {
                session_id: app.session_state.active_session_id.clone(),
                generation: app.chat_interaction.chat_autoscroll_generation,
            })),
        ),
        message::after(
            Duration::from_millis(160),
            Message::Chat(Box::new(ChatMessage::FollowupScrollToBottom {
                session_id: app.session_state.active_session_id.clone(),
                generation: app.chat_interaction.chat_autoscroll_generation,
            })),
        ),
    ])
}

pub(crate) fn measure_visible_chat_messages_task(app: &App) -> Task<Message> {
    // Widget operations visit every window. Mixing heights for the same row index
    // from different chats can keep the measurement feedback loop alive forever.
    let operation = iced::advanced::widget::operation::scope(
        app.chat_view.chat_scroll_id.clone(),
        collect_visible_chat_message_measurements(),
    );
    let owner = app.main_window_id;
    iced::advanced::widget::operate(operation).map(move |measurements| {
        let message = Message::Chat(Box::new(ChatMessage::VisibleMessageMeasurements(measurements)));
        match owner {
            Some(id) => crate::app::impls::wrap_for_window(id, message),
            None => message,
        }
    })
}

pub use desktop_session::message::chat::input::clipboard::ClipboardPastePayload;

pub use desktop_session::message::chat::events::ForkSessionTarget;

pub use desktop_session::message::chat::fork::{ForkSessionAnchor, ForkSessionDialog};

pub(crate) fn fork_session_anchor_from_user_row(app: &App, index: usize) -> Option<ForkSessionAnchor> {
    orchestration::fork_session_anchor(
        &app.chat_view.chat,
        &app.chat_view.chat_message_ids,
        index,
        app.session_state.active_session_id.as_deref(),
        app.session_state.active_session_id.as_deref().and_then(|id| app.known_session_directory(id)),
        app.session_state.session_view_cache.open_generation(),
    )
}

pub(crate) fn fork_session_anchor_is_current(anchor: &ForkSessionAnchor, app: &App) -> bool {
    orchestration::fork_session_anchor_is_current(
        anchor,
        app.session_state.active_session_id.as_deref(),
        app.session_state.session_view_cache.open_generation(),
        app.known_session_directory(&anchor.session_id).as_deref(),
    )
}

pub type ForkSessionLoaded = desktop_session::message::chat::events::ForkSessionLoaded<
    crate::app::session::PreparedSessionOpen,
>;

#[cfg(not(target_arch = "wasm32"))]
type MediaEvent = media_jobs::Event;
#[cfg(target_arch = "wasm32")]
type MediaEvent = ();

pub type ChatMessage = desktop_session::message::chat::events::ChatMessage<
    ChatMessageMeasurement,
    crate::app::session::PreparedSessionOpen,
    crate::app::state::ChatPanelMode,
    crate::app::state::TrajectoryDetailsTab,
    TodoPanelPlacement,
    crate::app::state::QuickMessageGitCommitAction,
    MediaEvent,
>;

pub fn update(app: &mut App, message: ChatMessage) -> Task<Message> {
    let local_ui_event = input::is_composer_event(&message)
        || matches!(
            &message,
            ChatMessage::SubmitTick | ChatMessage::TodoAnimTick | ChatMessage::SessionSaveAck
        );
    let is_stream_delta = message.tracks_stream_thinking();

    let mut task = match message.route() {
        desktop_session::message::chat::routing::Route::AcpOptions => acp_options::update(app, message),
        desktop_session::message::chat::routing::Route::Input => input::update(app, message),
        desktop_session::message::chat::routing::Route::Trajectory => trajectory::update(app, message),
        desktop_session::message::chat::routing::Route::Stream => stream::update(app, message),
        desktop_session::message::chat::routing::Route::Context => context::update(app, message),
        desktop_session::message::chat::routing::Route::Session => session::update(app, message),
    };

    if local_ui_event {
        return task;
    }

    if is_stream_delta {
        let stream_tail = app.session_state.active_session_id.as_deref().and_then(|session_id| {
            let state = &app.session_state.session_runtime_states.get(session_id)?.stream_tail_state;
            state
                .message_idx()
                .map(|message_idx| (message_idx, state.think_count(), state.thinking_open()))
        });
        if let Some((i, think_count, thinking_open)) = stream_tail {
            let outcome = orchestration::sync_stream_think_tracking(
                &mut app.chat_interaction.chat_stream_think_msg_idx,
                &mut app.chat_interaction.chat_stream_think_count,
                &mut app.chat_interaction.chat_stream_think_open_idx,
                i, think_count, thinking_open,
            );
            for think_idx in outcome.removed_indexes {
                let key = think_block_key(i, think_idx);
                app.chat_view.chat_think_editors.remove(&key);
                app.chat_view.chat_think_expanded.remove(&key);
                app.chat_view.chat_think_collapsed.remove(&key);
            }

            if outcome.scroll_to_open_block
                && let Some(scroll_task) = throttled_stream_autoscroll_task(app)
            {
                task = task.chain(scroll_task);
            }
        }
    } else {
        let (visible_start_idx, visible_end_idx) = app.visible_chat_message_window();
        let pending_chunk_starts =
            app.pending_chat_message_editors_window_chunks(visible_start_idx, visible_end_idx);
        if !pending_chunk_starts.is_empty()
            && let Some(session_id) = app.session_state.active_session_id.clone()
        {
            app.mark_chat_ui_chunks_preparing(&pending_chunk_starts);
            task = task.chain(message::project::prepare_session_ui_chunks_task(
                session_id,
                app.active_shared_chat_messages(),
                pending_chunk_starts,
                None,
                app.general_settings.dialogue_flow_show_reasoning_summary,
            ));
        }
    }

    task
}
#[cfg(test)]
#[path = "input_tests.rs"]
mod input_tests;
#[cfg(test)]
mod tests;
