// 验证频道启停、动态实例编号分配与默认配置创建。
// 测试夹具围绕目标分支构造可控状态；跨模块行为由对应集成测试负责。

use super::*;
use crate::state::ChannelsSettingsState as App;
use config_channel_services::QQReceiveMode;

fn app() -> App {
    App::default()
}

// 数据边界：覆盖规范化、默认值以及相关状态字段的既定规则。
// 这里固定可观察结果，避免依赖处理过程中的临时实现细节。
#[test]
fn toggle_enabled_creates_static_channel_defaults() {
    let mut app = app();
    let channels = [
        "webhook",
        #[cfg(not(target_arch = "wasm32"))]
        "email",
        "qq",
    ];

    for channel in channels {
        toggle_enabled(&mut app, channel, true);
    }

    let webhook = app.webhook.as_ref().expect("webhook");
    assert_eq!(webhook.port, 8787);
    assert!(webhook.secret.is_none());
    #[cfg(not(target_arch = "wasm32"))]
    {
        let email = app.email.as_ref().expect("email");
        assert_eq!(email.imap_port, 993);
        assert_eq!(email.smtp_port, 465);
        assert!(email.smtp_tls);
    }
    assert_eq!(app.qq.as_ref().expect("qq").receive_mode, QQReceiveMode::Webhook);
}

#[test]
fn toggle_enabled_disables_every_static_channel() {
    let mut app = app();
    let channels = [
        "webhook",
        #[cfg(not(target_arch = "wasm32"))]
        "email",
        "qq",
    ];

    for channel in channels {
        toggle_enabled(&mut app, channel, true);
        toggle_enabled(&mut app, channel, false);
    }
    assert!(app.webhook.is_none());
    #[cfg(not(target_arch = "wasm32"))]
    assert!(app.email.is_none());
    assert!(app.qq.is_none());
}

#[test]
fn toggle_enabled_ignores_unknown_channel() {
    let mut app = app();

    toggle_enabled(&mut app, "unknown", false);
    toggle_enabled(&mut app, "unknown", true);
    assert_eq!(app.active_tab, crate::state::ChannelsSettingsTab::Global);
}

#[test]
fn next_instance_id_returns_first_unused_numeric_id() {
    assert_eq!(next_instance_id(false, std::iter::empty::<&str>()), "1");
    assert_eq!(next_instance_id(true, ["1", "3"].into_iter()), "2");
    assert_eq!(next_instance_id(false, ["custom", "1", "2"].into_iter()), "3");
}
