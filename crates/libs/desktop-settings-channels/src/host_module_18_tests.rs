//! 验证渠道设置总览、分类标签、启用摘要与错误横幅。
//! 单渠道、多渠道和空摘要用例用于约束全局面板的计数与文案来源。

use crate::messages::Message;
use crate::{
    common::enabled_channels, overview::channel_tab_descriptors, test_support::Fixture as App,
    view::view,
};
use iced::advanced::widget::Tree;

// 总览 fixture 不预启用任何渠道，便于精确验证摘要从配置推导。
fn test_app() -> App {
    App::new().0
}

fn keep_element(element: iced::Element<'_, Message>) {
    std::hint::black_box(element);
}

#[test]
fn view_builds_empty_enabled_channel_summary() {
    let app = test_app();

    assert_eq!(enabled_channels(app.view()), ["CLI"]);
    keep_element(view(app.view()));
}

#[test]
fn channels_error_banner_follows_channel_tabs() {
    let mut app = test_app();

    for descriptor in channel_tab_descriptors() {
        app.channels_settings.active_tab = descriptor.tab;
        let clean_children = {
            let clean = view(app.view());
            let clean_tree = Tree::new(clean.as_widget());
            // The outer Container forwards the content Column's widget tree.
            clean_tree.children.len()
        };
        assert_eq!(clean_children, 6);

        app.channels_settings.save_error = Some("channel save failed".to_string());
        let error_children = {
            let error = view(app.view());
            let error_tree = Tree::new(error.as_widget());
            error_tree.children.len()
        };
        assert_eq!(error_children, 7);
        app.channels_settings.save_error = None;
    }
}

#[test]
fn view_builds_cli_enabled_channel_summary() {
    let mut app = test_app();
    app.channels_settings.cli = true;

    assert_eq!(enabled_channels(app.view()), ["CLI"]);
    keep_element(view(app.view()));
}

#[test]
fn view_builds_multi_channel_enabled_summary() {
    let mut app = test_app();
    app.channels_settings.cli = true;
    app.channels_settings.webhook = Some(config_channel_types::WebhookConfig { port: 8787, secret: None });

    let enabled = enabled_channels(app.view());

    assert!(enabled.contains(&"CLI"));
    assert!(enabled.contains(&"Webhook"));
    keep_element(view(app.view()));
}

#[path = "host_module_18_ui_tests.rs"]
mod ui;
