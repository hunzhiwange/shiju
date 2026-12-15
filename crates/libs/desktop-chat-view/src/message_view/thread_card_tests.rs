use super::{render_cache::build_render_cache_entry, thread_card::sidebar_states};
use desktop_chat_tools::threads::{collect, status};
use iced::Theme;
use serde_json::json;
use std::collections::HashMap;

#[test]
fn waits_update_in_creation_order_and_timeout_is_not_failure() {
    let mut rows = Vec::new();
    for id in ["a", "b"] {
        collect(
            &mut rows,
            "create_thread",
            &json!({
                "output": json!({"thread_id": id, "state":"running", "title":id}).to_string()
            }),
        );
    }
    collect(
        &mut rows,
        "wait_threads",
        &json!({
            "status":"completed",
            "data":{"timed_out":true, "tasks":[
                {"thread_id":"b","state":"failed","error":"{\"message\":\"offline\"}"},
                {"thread_id":"a","state":"running"}
            ]}
        }),
    );
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].state, "running");
    assert_eq!(rows[1].state, "failed");
    assert_eq!(rows[1].detail.as_deref(), Some("offline"));
    collect(
        &mut rows,
        "wait_threads",
        &json!({"data":{"tasks":[
            {"thread_id":"a","state":"succeeded","summary":"完成"}
        ]}}),
    );
    assert_eq!(rows[0].title.as_deref(), Some("a"));
    assert_eq!(rows[0].detail.as_deref(), Some("完成"));
    collect(
        &mut rows,
        "send_message_to_thread",
        &json!({"data":{"thread_id":"a","state":"running"}}),
    );
    assert!(rows[0].detail.is_none());
    assert_eq!(rows.len(), 2);
}

#[test]
fn sidebar_uses_latest_cached_observation_and_ignores_plain_text() {
    let create = "tool create_thread\n{\"data\":{\"thread_id\":\"a\",\"state\":\"running\"}}";
    let wait =
        "tool wait_threads\n{\"data\":{\"tasks\":[{\"thread_id\":\"a\",\"state\":\"succeeded\"}]}}";
    let cache = HashMap::from([
        (3, build_render_cache_entry(wait, "", 0, true)),
        (1, build_render_cache_entry(create, "", 0, true)),
        (4, build_render_cache_entry("wait_threads failed", "", 0, true)),
    ]);
    assert_eq!(sidebar_states(&cache).get("a"), Some(&(3, "succeeded")));
}

#[test]
fn status_distinguishes_failure_blocking_and_success_in_both_themes() {
    for theme in [Theme::Dark, Theme::Light] {
        let (_, label, green) = status("succeeded", &theme);
        assert_eq!(label, "成功");
        assert!(green.g > green.r);
        assert_eq!(status("blocked", &theme).1, "已阻塞");
        assert_eq!(status("failed", &theme).1, "失败");
        assert_eq!(status("unknown", &theme).1, "状态未知");
    }
}
