#![allow(unused_imports, dead_code)]

use crate::{test_support::Fixture as App, messages::Message};
use config_channel_types::{
    GroupReplyConfig, GroupReplyMode,
    WebhookConfig,
};
use config_channel_services::{
    DingTalkConfig, DingTalkInstanceConfig, FeishuConfig, FeishuInstanceConfig,
};

fn test_app() -> App {
    App::new().0
}

fn keep_element(element: iced::Element<'_, Message>) {
    std::hint::black_box(element);
}

fn group_reply() -> GroupReplyConfig {
    GroupReplyConfig {
        mode: Some(GroupReplyMode::MentionOnly),
        allowed_sender_ids: vec!["alice".to_string(), "bob".to_string()],
    }
}

#[test]
fn basic_channels_tests_are_wired() {
    assert!(module_path!().contains("basic_channels_tests"));
}

mod channel_instance_settings {
    use super::*;
}
