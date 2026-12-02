use super::initialize_reply;

const REPLY: &str = "{\"jsonrpc\":\"2.0\",\"id\":1,\"result\":{\"protocolVersion\":1}}\n";
const NOTICE: &str = "{\"jsonrpc\":\"2.0\",\"method\":\"notifications/message\",\"params\":{}}\n";

#[tokio::test]
async fn windows_corust_agent_initialize_accepts_notifications_before_response() {
    let frames = format!("{NOTICE}{REPLY}");
    let reply = initialize_reply(frames.as_bytes()).await.unwrap();
    assert_eq!(reply["id"], 1);
}

#[tokio::test]
async fn windows_corust_agent_initialize_rejects_unrelated_or_failed_responses() {
    for frame in [
        r#"{"jsonrpc":"2.0","id":2,"result":{"protocolVersion":1}}"#,
        r#"{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":2}}"#,
        r#"{"jsonrpc":"2.0","id":1,"error":{"code":-32603}}"#,
        r#"{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":1},"error":null}"#,
        r#"{"jsonrpc":"2.0","id":7,"method":"fs/read_text_file","params":{}}"#,
        r#"{"jsonrpc":"1.0","id":1,"result":{"protocolVersion":1}}"#,
        r#"{"jsonrpc":"2.0","method":"notice","result":{}}"#,
        r#"{"jsonrpc":"2.0","id":null,"method":"notice"}"#,
        "not JSON",
    ] {
        let frames = format!("{frame}\n{REPLY}");
        assert!(initialize_reply(frames.as_bytes()).await.is_err(), "accepted {frame}");
    }
}

#[tokio::test]
async fn windows_corust_agent_initialize_rejects_eof_and_unterminated_frames() {
    for frames in ["", NOTICE, REPLY.trim_end()] {
        assert!(initialize_reply(frames.as_bytes()).await.is_err());
    }
}

#[tokio::test]
async fn windows_corust_agent_initialize_bounds_notifications_and_total_bytes() {
    let permitted = format!("{}{REPLY}", NOTICE.repeat(63));
    initialize_reply(permitted.as_bytes()).await.unwrap();
    let notifications = format!("{}{REPLY}", NOTICE.repeat(64));
    assert!(initialize_reply(notifications.as_bytes()).await.is_err());
    let oversized = format!("{}\n{REPLY}", " ".repeat(64 * 1024));
    assert!(initialize_reply(oversized.as_bytes()).await.is_err());
    let large_notice = format!(
        "{{\"jsonrpc\":\"2.0\",\"method\":\"notice\",\"params\":{{\"text\":\"{}\"}}}}\n",
        "x".repeat(32 * 1024),
    );
    let cumulative = format!("{}{REPLY}", large_notice.repeat(2));
    assert!(initialize_reply(cumulative.as_bytes()).await.is_err());
}
