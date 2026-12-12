use crate::state::ReliabilitySettingsState;
use crate::messages::SettingsMessage;
use config_reliability::ReliabilityConfig;

fn persist_reliability_settings(s: &ReliabilitySettingsState) -> ReliabilityConfig {
    let provider_retries = s.provider_retries.clamp(0, 20);
    let provider_backoff_ms = s.provider_backoff_ms.clamp(0, 60_000);
    let channel_initial_backoff_secs = s.channel_initial_backoff_secs.clamp(1, 3600);
    let channel_max_backoff_secs =
        s.channel_max_backoff_secs.clamp(s.channel_initial_backoff_secs.max(1), 3600);
    let scheduler_poll_secs = s.scheduler_poll_secs.clamp(1, 3600);
    let scheduler_retries = s.scheduler_retries.clamp(0, 20);
    let mut reliability = ReliabilityConfig::default();
    reliability.provider_retries = provider_retries;
    reliability.provider_backoff_ms = provider_backoff_ms;
    reliability.channel_initial_backoff_secs = channel_initial_backoff_secs;
    reliability.channel_max_backoff_secs = channel_max_backoff_secs;
    reliability.scheduler_poll_secs = scheduler_poll_secs;
    reliability.scheduler_retries = scheduler_retries;
    reliability
}


pub fn update(state: &mut ReliabilitySettingsState, message: SettingsMessage) -> Option<ReliabilityConfig> {
    match message {
        SettingsMessage::ReliabilityProviderRetriesChanged(v) => {
            state.provider_retries = v.clamp(0, 20);
            state.save_error = None;
            Some(persist_reliability_settings(state))
        }
        SettingsMessage::ReliabilityProviderBackoffMsChanged(v) => {
            state.provider_backoff_ms = v.clamp(0, 60_000);
            state.save_error = None;
            Some(persist_reliability_settings(state))
        }
        SettingsMessage::ReliabilityChannelInitialBackoffSecsChanged(v) => {
            state.channel_initial_backoff_secs = v.clamp(1, 3600);
            if state.channel_max_backoff_secs
                < state.channel_initial_backoff_secs
            {
                state.channel_max_backoff_secs =
                    state.channel_initial_backoff_secs;
            }
            state.save_error = None;
            Some(persist_reliability_settings(state))
        }
        SettingsMessage::ReliabilityChannelMaxBackoffSecsChanged(v) => {
            let min_v = state.channel_initial_backoff_secs.max(1);
            state.channel_max_backoff_secs = v.clamp(min_v, 3600);
            state.save_error = None;
            Some(persist_reliability_settings(state))
        }
        SettingsMessage::ReliabilitySchedulerPollSecsChanged(v) => {
            state.scheduler_poll_secs = v.clamp(1, 3600);
            state.save_error = None;
            Some(persist_reliability_settings(state))
        }
        SettingsMessage::ReliabilitySchedulerRetriesChanged(v) => {
            state.scheduler_retries = v.clamp(0, 20);
            state.save_error = None;
            Some(persist_reliability_settings(state))
        }
        SettingsMessage::ReliabilitySave => {
            state.save_error = None;
            Some(persist_reliability_settings(state))
        }
        SettingsMessage::ReliabilityHelpOpen => {
            state.show_help_modal = true;
            None
        }
        SettingsMessage::ReliabilityHelpClose => {
            state.show_help_modal = false;
            None
        }
        _ => None,
    }
}
#[cfg(test)]
#[path = "reliability_tests.rs"]
mod reliability_tests;
