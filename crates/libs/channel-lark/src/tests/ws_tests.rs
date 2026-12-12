use super::*;

#[test]
fn lark_channel_name() {
    let ch = make_channel();
    assert_eq!(ch.name(), "feishu");
}

#[test]
fn lark_ws_activity_refreshes_heartbeat_watchdog() {
    assert!(should_refresh_last_recv(&WsMsg::Binary(vec![1, 2, 3].into())));
    assert!(should_refresh_last_recv(&WsMsg::Ping(vec![9, 9].into())));
    assert!(should_refresh_last_recv(&WsMsg::Pong(vec![8, 8].into())));
}

#[test]
fn lark_ws_non_activity_frames_do_not_refresh_heartbeat_watchdog() {
    assert!(!should_refresh_last_recv(&WsMsg::Text("hello".into())));
    assert!(!should_refresh_last_recv(&WsMsg::Close(None)));
}
