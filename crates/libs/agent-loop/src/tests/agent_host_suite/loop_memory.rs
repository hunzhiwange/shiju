use super::helpers::{
    ScriptedProvider, build_agent_with_memory, make_sqlite_memory, text_response,
};

#[tokio::test]
async fn auto_save_stores_only_user_messages_in_memory() {
    let (mem, _tmp) = make_sqlite_memory();

    let provider = Box::new(ScriptedProvider::new(vec![text_response("I remember everything")]));

    let mut agent = build_agent_with_memory(
        provider,
        vec![],
        mem.clone(),
        true,
    );

    let _ = agent.turn("Remember this fact").await.unwrap();

    let count = mem.count().await.unwrap();
    assert_eq!(count, 1, "预期仅有 1 条用户内存记录，实际得到 {count}");

    let stored = mem.get("user_msg").await.unwrap();
    assert!(stored.is_some(), "预期 user_msg 键存在");
    assert_eq!(stored.unwrap().content, "Remember this fact", "保存的内存内容应与原始用户消息匹配");

    let assistant = mem.get("assistant_resp").await.unwrap();
    assert!(assistant.is_none(), "assistant_resp 不应被自动保存");
}

#[tokio::test]
async fn auto_save_disabled_does_not_store() {
    let (mem, _tmp) = make_sqlite_memory();

    let provider = Box::new(ScriptedProvider::new(vec![text_response("hello")]));

    let mut agent = build_agent_with_memory(
        provider,
        vec![],
        mem.clone(),
        false,
    );

    let _ = agent.turn("test message").await.unwrap();

    let count = mem.count().await.unwrap();
    assert_eq!(count, 0, "禁用 auto_save 时应预期 0 条内存记录");
}
