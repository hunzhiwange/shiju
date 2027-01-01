use serde_json::json;
use vw_api_session::session::{
    GatewaySessionCreateBody, GatewaySessionDiffQuery, GatewaySessionForkBody,
    GatewaySessionMessageListQuery, GatewaySessionMessagePageQuery, GatewaySessionPatchBody,
    GatewaySessionPatchTime, GatewaySessionResetBody, GatewaySessionSummarizeBody,
    GatewaySessionTitleGenerateBody, GatewaySessionTodoItem, GatewaySessionTodoPutBody,
};
use vw_api_todo::todo::{TodoPriority, TodoStatus};
use session_ui_types::{ChatMessage, ChatRole, ChatSession};
use session_ui_types::{SessionMessageDelta, SessionMessageRecord};

use super::{session_diff_query, session_message_list_query, session_message_page_query};
use crate::test_support;

#[tokio::test]
async fn archived_chat_delete_encodes_id_directory_and_reads_deleted_ids() {
    let server = test_support::server(vec![(200, json!({"deleted_ids": ["child", "s/one"]}))]);
    let result =
        server.client().session_delete_archived("s/one", Some("/repo path")).await.unwrap();
    assert_eq!(result.deleted_ids, ["child", "s/one"]);
    let request = server.take_request();
    assert_eq!(request.method, "DELETE");
    assert_eq!(request.path, "/v1/session/s%2Fone/archived?directory=%2Frepo+path");
    server.join();
}

#[tokio::test]
async fn archived_chat_delete_surfaces_failure_and_rejects_blank_id() {
    let server = test_support::server(vec![(500, json!({"message": "storage failed"}))]);
    let client = server.client();
    assert!(client.session_delete_archived(" ", None).await.is_err());
    let error = client.session_delete_archived("root", None).await.unwrap_err();
    assert!(error.contains("storage failed"), "{error}");
    assert_eq!(server.take_request().path, "/v1/session/root/archived");
    server.join();
}

fn chat_session() -> ChatSession {
    ChatSession {
        id: "s1".to_string(),
        title: "Session".to_string(),
        messages: vec![ChatMessage {
            role: ChatRole::User,
            content: "hello".to_string(),
            model: None,
            think_timing: Vec::new(),
            processing_timing: None,
        }],
        message_ids: vec![Some("m1".to_string())],
        calls: Vec::new(),
        steps: Vec::new(),
        created_ms: 1,
        updated_ms: 2,
    }
}

#[test]
fn session_message_list_query_omits_blank_directory_and_keeps_zero_limit() {
    let pairs = session_message_list_query(&GatewaySessionMessageListQuery {
        directory: Some("  \t".to_string()),
        limit: Some(0),
        cursor: None,
    });

    assert_eq!(pairs, vec![("limit".to_string(), "0".to_string())]);
    assert!(
        session_message_list_query(&GatewaySessionMessageListQuery {
            directory: None,
            limit: None,
            cursor: None,
        })
        .is_empty()
    );
}

#[test]
fn session_message_page_client_encodes_cursor() {
    let pairs = session_message_page_query(&GatewaySessionMessagePageQuery {
        directory: Some("/repo path".into()),
        cursor: Some("opaque+/=".into()),
        limit: Some(64),
        direction: Default::default(),
    });
    assert_eq!(
        pairs,
        vec![
            ("directory".into(), "/repo path".into()),
            ("cursor".into(), "opaque+/=".into()),
            ("limit".into(), "64".into()),
            ("direction".into(), "older".into()),
        ]
    );
}

#[tokio::test]
async fn session_message_page_client_sends_bounded_query() {
    let server = test_support::server(vec![(
        200,
        json!({
            "items": [], "next_cursor": null, "previous_cursor": null, "total_count": 10000
        }),
    )]);
    let page = server
        .client()
        .session_message_page(
            "s1",
            &GatewaySessionMessagePageQuery {
                directory: Some("/repo".into()),
                cursor: Some("abc".into()),
                limit: Some(64),
                direction: Default::default(),
            },
        )
        .await
        .expect("page");
    assert_eq!(page.total_count, 10_000);
    let request = server.take_request();
    assert_eq!(request.method, "GET");
    assert_eq!(
        request.path,
        "/v1/session/s1/ui/messages?directory=%2Frepo&cursor=abc&limit=64&direction=older"
    );
    server.join();
}

#[tokio::test]
async fn session_message_delta_client_sends_patch_body() {
    let server =
        test_support::server(vec![(200, json!({"upserted_rows": 1, "truncated_rows": 0}))]);
    let delta = SessionMessageDelta {
        session_id: "s1".into(),
        expected_updated_ms: 1,
        updated_ms: 2,
        upserts: vec![SessionMessageRecord {
            seq_no: 1,
            message_id: None,
            message: ChatMessage {
                role: ChatRole::User,
                content: "hi".into(),
                model: None,
                think_timing: Vec::new(),
                processing_timing: None,
            },
        }],
        truncate_after: None,
    };
    let result = server.client().session_message_delta("s1", Some("/repo"), &delta).await.unwrap();
    assert_eq!(result.upserted_rows, 1);
    let request = server.take_request();
    assert_eq!(request.method, "PATCH");
    assert_eq!(request.path, "/v1/session/s1/ui/messages?directory=%2Frepo");
    assert_eq!(request.body["expected_updated_ms"], 1);
    server.join();
}

#[test]
fn session_diff_query_omits_blank_ids_and_keeps_non_blank_id() {
    let blank = session_diff_query(&GatewaySessionDiffQuery {
        directory: Some("  ".to_string()),
        message_id: Some("\n\t".to_string()),
    });
    let populated = session_diff_query(&GatewaySessionDiffQuery {
        directory: None,
        message_id: Some("  m1  ".to_string()),
    });

    assert!(blank.is_empty());
    assert_eq!(populated, vec![("messageID".to_string(), "  m1  ".to_string())]);
}

#[tokio::test]
async fn session_create_and_fork_send_null_for_absent_optional_bodies() {
    let server =
        test_support::server(vec![(200, json!({"id": "created"})), (200, json!({"id": "forked"}))]);

    let created: serde_json::Value =
        server.client().session_create("/repo", &None).await.expect("create");
    let forked: serde_json::Value =
        server.client().session_fork("s1", None, &None).await.expect("fork");

    assert_eq!(created["id"], "created");
    assert_eq!(forked["id"], "forked");
    let create_request = server.take_request();
    assert_eq!(create_request.method, "POST");
    assert_eq!(create_request.path, "/v1/session?directory=%2Frepo");
    assert_eq!(create_request.body, serde_json::Value::Null);
    let fork_request = server.take_request();
    assert_eq!(fork_request.method, "POST");
    assert_eq!(fork_request.path, "/v1/session/s1/fork");
    assert_eq!(fork_request.body, serde_json::Value::Null);
    server.join();
}

#[tokio::test]
async fn session_fork_before_turn_serializes_boundary_and_target() {
    use vw_api_session::session::GatewaySessionForkTarget;

    let server = test_support::server(vec![(200, json!({"id": "forked"}))]);
    let body = GatewaySessionForkBody {
        before_turn_id: Some("msg-user".to_string()),
        target: Some(GatewaySessionForkTarget::Worktree { name: Some("topic".to_string()) }),
        ..Default::default()
    };
    let result: serde_json::Value =
        server.client().session_fork("source", Some("/repo"), &Some(body)).await.expect("fork");
    assert_eq!(result["id"], "forked");
    let request = server.take_request();
    assert_eq!(request.method, "POST");
    assert_eq!(request.path, "/v1/session/source/fork?directory=%2Frepo");
    assert_eq!(
        request.body,
        json!({"beforeTurnId":"msg-user","target":{"type":"worktree","name":"topic"}})
    );
    server.join();
}

#[tokio::test]
async fn session_optional_reads_distinguish_not_found_from_server_errors() {
    let server = test_support::server(vec![
        (404, json!({"message": "missing ui"})),
        (404, json!({"message": "missing raw payload"})),
        (500, json!({"message": "gateway unavailable"})),
    ]);

    assert!(
        server
            .client()
            .session_ui_get("missing", Some("/repo"))
            .await
            .expect("missing UI is not an error")
            .is_none()
    );
    assert!(
        server
            .client()
            .session_step_llm_raw_get("missing", "turn-missing", 0, None)
            .await
            .expect("missing raw payload is not an error")
            .is_none()
    );
    let error = server
        .client()
        .session_ui_get("failed", None)
        .await
        .expect_err("server error must be surfaced");

    assert!(error.contains("gateway request failed: 500"));
    assert_eq!(server.take_request().path, "/v1/session/missing/ui?directory=%2Frepo");
    assert_eq!(server.take_request().path, "/v1/session/missing/turn/turn-missing/step/0/llm-raw");
    assert_eq!(server.take_request().path, "/v1/session/failed/ui");
    server.join();
}

#[tokio::test]
async fn session_step_llm_raw_get_reads_only_requested_step() {
    let server = test_support::server(vec![(
        200,
        json!({"messages": [{"role": "user", "content": "requested step"}]}),
    )]);

    let response = server
        .client()
        .session_step_llm_raw_get("requested-session", "turn-17", 17, Some("/repo path"))
        .await;
    let request = server.take_request();

    assert_eq!(request.method, "GET");
    assert_eq!(
        request.path,
        "/v1/session/requested-session/turn/turn-17/step/17/llm-raw?directory=%2Frepo+path"
    );
    let payload = response.expect("raw payload request").expect("raw payload");
    assert_eq!(payload["messages"][0]["content"], "requested step");
    server.join();
}

#[tokio::test]
async fn session_step_llm_raw_get_distinguishes_null_not_found_and_server_errors() {
    let server = test_support::server(vec![
        (200, json!(null)),
        (404, json!({"message": "missing raw payload"})),
        (500, json!({"message": "storage failed"})),
    ]);

    assert!(
        server
            .client()
            .session_step_llm_raw_get("s1", "turn-a", 1, None)
            .await
            .expect("JSON null should be an absent payload")
            .is_none()
    );
    assert!(
        server
            .client()
            .session_step_llm_raw_get("s1", "turn-b", 2, None)
            .await
            .expect("404 should be an absent payload")
            .is_none()
    );
    let error = server
        .client()
        .session_step_llm_raw_get("s1", "turn-c", 3, None)
        .await
        .expect_err("storage failure should be surfaced");

    assert!(error.contains("gateway request failed: 500"));
    assert_eq!(server.take_request().path, "/v1/session/s1/turn/turn-a/step/1/llm-raw");
    assert_eq!(server.take_request().path, "/v1/session/s1/turn/turn-b/step/2/llm-raw");
    assert_eq!(server.take_request().path, "/v1/session/s1/turn/turn-c/step/3/llm-raw");
    server.join();
}

#[tokio::test]
async fn session_step_llm_raw_get_normalizes_legacy_turn_ids() {
    let server = test_support::server(vec![(200, json!(null)), (200, json!(null))]);

    server
        .client()
        .session_step_llm_raw_get("s1", "  ", 4, None)
        .await
        .expect("blank turn id should use legacy lookup");
    server
        .client()
        .session_step_llm_raw_get("s1", "legacy-step-5", 5, None)
        .await
        .expect("legacy cache key should use legacy lookup");

    assert_eq!(server.take_request().path, "/v1/session/s1/turn/legacy/step/4/llm-raw");
    assert_eq!(server.take_request().path, "/v1/session/s1/turn/legacy/step/5/llm-raw");
    server.join();
}

#[tokio::test]
async fn session_ui_get_with_raw_preserves_step_payloads() {
    let server = test_support::server(vec![(
        200,
        json!({
            "id": "s1",
            "title": "Session",
            "llm_raw_step_indices": [1, 7, 9],
            "steps": [
                {
                    "index": 1,
                    "turn_id": "turn-a",
                    "started_ms": 10,
                    "llm_raw": {"messages": [{"role": "user", "content": "hello"}]}
                },
                {"index": 2, "turn_id": "turn-b", "started_ms": 20},
                {
                    "index": 7,
                    "turn_id": "  ",
                    "started_ms": 30,
                    "llm_raw": {"messages": [{"role": "user", "content": "legacy"}]}
                }
            ]
        }),
    )]);

    let loaded = server
        .client()
        .session_ui_get_with_raw("s1", Some("/repo"))
        .await
        .expect("load session with raw")
        .expect("session exists");

    assert_eq!(loaded.session.id, "s1");
    assert_eq!(loaded.session.steps.len(), 3);
    assert_eq!(
        loaded.step_llm_raw[&("s1".to_string(), "turn-a".to_string(), 1)]["messages"][0]["content"],
        "hello"
    );
    assert!(!loaded.step_llm_raw.contains_key(&("s1".to_string(), "turn-b".to_string(), 2)));
    assert_eq!(
        loaded.step_llm_raw[&("s1".to_string(), "legacy-step-7".to_string(), 7)]["messages"][0]["content"],
        "legacy"
    );
    assert_eq!(loaded.session.steps[2].turn_id, None);
    assert_eq!(
        loaded.llm_raw_step_indices,
        vec![
            ("s1".to_string(), "turn-a".to_string(), 1),
            ("s1".to_string(), "legacy-step-7".to_string(), 7),
        ]
    );
    assert_eq!(server.take_request().path, "/v1/session/s1/ui?directory=%2Frepo");
    server.join();
}

#[tokio::test]
async fn session_ui_get_without_raw_uses_lightweight_endpoint() {
    let server = test_support::server(vec![(
        200,
        json!({
            "id": "s1",
            "title": "Session",
            "llm_raw_step_indices": [3],
            "steps": [{"index": 3, "turn_id": "turn-c", "started_ms": 10}]
        }),
    )]);

    let loaded = server
        .client()
        .session_ui_get_without_raw("s1", Some("/repo"))
        .await
        .expect("load session without raw")
        .expect("session exists");

    assert!(loaded.step_llm_raw.is_empty());
    assert_eq!(loaded.llm_raw_step_indices, vec![("s1".to_string(), "turn-c".to_string(), 3)]);
    assert_eq!(server.take_request().path, "/v1/session/s1/ui/without-raw?directory=%2Frepo");
    server.join();
}

#[tokio::test]
async fn session_archived_and_scope_updates_serialize_empty_values() {
    let server = test_support::server(vec![(200, json!(true)), (200, json!(true))]);

    assert!(server.client().session_archived_put(None, &[]).await.expect("clear archived"));
    assert!(server.client().session_scope_put(None).await.expect("clear scope"));

    let archived_request = server.take_request();
    assert_eq!(archived_request.method, "PUT");
    assert_eq!(archived_request.path, "/v1/session/archived");
    assert_eq!(archived_request.body, json!([]));
    let scope_request = server.take_request();
    assert_eq!(scope_request.method, "PUT");
    assert_eq!(scope_request.path, "/v1/session/scope");
    assert_eq!(scope_request.body, json!({}));
    server.join();
}

#[tokio::test]
async fn session_list_surfaces_non_success_status() {
    let server = test_support::server(vec![(500, json!({"message": "gateway unavailable"}))]);

    let error =
        server.client().session_list::<serde_json::Value>(None).await.expect_err("list error");

    assert!(error.contains("gateway request failed: 500"));
    assert_eq!(server.take_request().path, "/v1/session");
    server.join();
}

#[tokio::test]
async fn session_client_uses_core_lifecycle_routes() {
    let server = test_support::server(vec![
        (200, json!({"s/one":{"type":"idle"}})),
        (200, json!([{"id":"child"}])),
    ]);

    let status: serde_json::Value =
        server.client().session_status(Some("/repo path")).await.expect("status");
    let children: serde_json::Value =
        server.client().session_children("s/one", Some("/repo path")).await.expect("children");

    assert!(status.get("s/one").is_some());
    assert_eq!(children[0]["id"], "child");
    assert_eq!(server.take_request().path, "/v1/session/status?directory=%2Frepo+path");
    assert_eq!(server.take_request().path, "/v1/session/s%2Fone/children?directory=%2Frepo+path");
    assert!(server.client().session_get::<serde_json::Value>(" ", None).await.is_err());
    server.join();
}

#[tokio::test]
async fn session_client_uses_content_and_ui_routes() {
    let server = test_support::server(vec![
        (200, json!([{"id":"m/one"}])),
        (200, json!({"id":"m/one","parts":[]})),
        (200, json!({"type":"text","id":"p/one"})),
        (200, json!(true)),
    ]);

    let _: serde_json::Value = server
        .client()
        .session_messages_query(
            "s/one",
            &GatewaySessionMessageListQuery {
                directory: Some("/repo path".to_string()),
                limit: Some(7),
                cursor: None,
            },
        )
        .await
        .expect("messages");
    let _: serde_json::Value = server
        .client()
        .session_message_get("s/one", "m/one", Some("/repo path"))
        .await
        .expect("message");
    let _: serde_json::Value = server
        .client()
        .session_message_part_update(
            "s/one",
            "m/one",
            "p/one",
            Some("/repo path"),
            &json!({"type":"text","id":"p/one"}),
        )
        .await
        .expect("part update");
    assert!(
        server
            .client()
            .session_message_part_delete("s/one", "m/one", "p/one", Some("/repo path"))
            .await
            .expect("part delete")
    );

    assert_eq!(
        server.take_request().path,
        "/v1/session/s%2Fone/message?directory=%2Frepo+path&limit=7"
    );
    assert_eq!(
        server.take_request().path,
        "/v1/session/s%2Fone/message/m%2Fone?directory=%2Frepo+path"
    );
    let update = server.take_request();
    assert_eq!(update.method, "PATCH");
    assert_eq!(
        update.path,
        "/v1/session/s%2Fone/message/m%2Fone/part/p%2Fone?directory=%2Frepo+path"
    );
    let delete = server.take_request();
    assert_eq!(delete.method, "DELETE");
    assert_eq!(
        delete.path,
        "/v1/session/s%2Fone/message/m%2Fone/part/p%2Fone?directory=%2Frepo+path"
    );
    server.join();
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn session_todo_get_blocking_surfaces_non_success_status() {
    let server = test_support::server(vec![(500, json!({"message": "gateway unavailable"}))]);

    let error =
        server.client().session_todo_get_blocking("s1", None).expect_err("blocking todo error");

    assert!(error.contains("gateway request failed: 500"));
    assert_eq!(server.take_request().path, "/v1/session/s1/todo");
    server.join();
}

#[tokio::test]
async fn session_api_routes_lifecycle_messages_ui_scope_and_title_calls() {
    let server = test_support::server(vec![
        (200, json!({"items": [{"id": "s1"}]})),
        (200, json!({"id": "s1", "title": "Session"})),
        (200, json!([{"id": "m1"}])),
        (200, json!([{"id": "m2"}])),
        (200, json!({"id": "s2"})),
        (200, json!({"id": "s1", "title": "Renamed"})),
        (204, json!(null)),
        (200, json!({"id": "forked"})),
        (200, json!({"id": "s1", "reset": true})),
        (200, json!(true)),
        (200, json!(true)),
        (200, json!([{"content": "Do it", "status": "pending", "priority": "high", "id": 7}])),
        (200, json!({"files": []})),
        (200, json!({"files": []})),
        (200, serde_json::to_value(chat_session()).expect("chat session json")),
        (404, json!({"missing": true})),
        (200, json!(true)),
        (
            200,
            json!([{
                "id": "s1",
                "title": "Session",
                "updated_ms": 2,
                "message_count": 1,
                "call_count": 0,
                "last_content": "hello"
            }]),
        ),
        (404, json!({"missing": true})),
        (404, json!({"missing": true})),
        (200, json!({"messages": [{"role": "User", "content": "hello"}]})),
        (200, json!(["s-old"])),
        (200, json!(true)),
        (200, json!("global-scope")),
        (200, json!(true)),
        (200, json!({"title": "Generated"})),
    ]);

    let list: serde_json::Value = server.client().session_list(Some("/repo")).await.expect("list");
    assert_eq!(list["items"][0]["id"], "s1");
    let get: serde_json::Value =
        server.client().session_get("s1", Some("/repo")).await.expect("get");
    assert_eq!(get["title"], "Session");
    let messages: serde_json::Value =
        server.client().session_messages("s1", Some("/repo")).await.expect("messages");
    assert_eq!(messages[0]["id"], "m1");
    let queried: serde_json::Value = server
        .client()
        .session_messages_query(
            "s1",
            &GatewaySessionMessageListQuery {
                directory: Some("/repo".to_string()),
                limit: Some(25),
                cursor: None,
            },
        )
        .await
        .expect("messages query");
    assert_eq!(queried[0]["id"], "m2");
    let created: serde_json::Value = server
        .client()
        .session_create(
            "/repo",
            &Some(GatewaySessionCreateBody {
                parent_id: Some("parent".to_string()),
                title: Some("New".to_string()),
            }),
        )
        .await
        .expect("create");
    assert_eq!(created["id"], "s2");
    let updated: serde_json::Value = server
        .client()
        .session_update(
            "s1",
            Some("/repo"),
            &GatewaySessionPatchBody {
                title: Some("Renamed".to_string()),
                time: Some(GatewaySessionPatchTime { archived: Some(123) }),
                ..Default::default()
            },
        )
        .await
        .expect("update");
    assert_eq!(updated["title"], "Renamed");
    server.client().session_delete("s1", Some("/repo")).await.expect("delete");
    let forked: serde_json::Value = server
        .client()
        .session_fork(
            "s1",
            Some("/repo"),
            &Some(GatewaySessionForkBody {
                message_id: Some("m1".to_string()),
                ..Default::default()
            }),
        )
        .await
        .expect("fork");
    assert_eq!(forked["id"], "forked");
    let reset: serde_json::Value = server
        .client()
        .session_reset(
            "s1",
            Some("/repo"),
            &GatewaySessionResetBody { message_id: "m1".to_string() },
        )
        .await
        .expect("reset");
    assert!(reset["reset"].as_bool().unwrap());
    assert!(
        server
            .client()
            .session_summarize(
                "s1",
                Some("/repo"),
                &GatewaySessionSummarizeBody { message_id: "m1".to_string() },
            )
            .await
            .expect("summarize")
    );
    assert!(
        server
            .client()
            .session_todo_update(
                "s1",
                Some("/repo"),
                &GatewaySessionTodoPutBody {
                    todos: vec![GatewaySessionTodoItem {
                        id: "todo-1".to_string(),
                        content: "Do it".to_string(),
                        status: TodoStatus::Pending,
                        priority: TodoPriority::High,
                    }],
                },
            )
            .await
            .expect("todo update")
    );
    let todos = server.client().session_todo_get("s1", Some("/repo")).await.expect("todos");
    assert_eq!(todos[0].id, "7");
    let diff: serde_json::Value = server
        .client()
        .session_diff(
            "s1",
            &GatewaySessionDiffQuery {
                directory: Some("/repo".to_string()),
                message_id: Some("m1".to_string()),
            },
        )
        .await
        .expect("diff");
    assert_eq!(diff["files"], json!([]));
    let diff_without_message: serde_json::Value = server
        .client()
        .session_diff(
            "s1",
            &GatewaySessionDiffQuery { directory: None, message_id: Some("   ".to_string()) },
        )
        .await
        .expect("diff without message");
    assert_eq!(diff_without_message["files"], json!([]));
    assert_eq!(
        server.client().session_ui_get("s1", Some("/repo")).await.expect("ui get").expect("ui").id,
        "s1"
    );
    assert!(server.client().session_ui_get_any("missing").await.expect("ui any").is_none());
    assert!(
        server
            .client()
            .session_ui_save("s1", Some("/repo"), &chat_session())
            .await
            .expect("ui save")
    );
    assert_eq!(
        server.client().session_ui_previews(Some("/repo")).await.expect("previews")[0].last_content,
        Some("hello".to_string())
    );
    assert!(
        server
            .client()
            .session_preview_meta_get("missing", Some("/repo"))
            .await
            .expect("preview")
            .is_none()
    );
    assert!(
        server.client().session_path_get("missing", Some("/repo")).await.expect("path").is_none()
    );
    let raw_payload = server
        .client()
        .session_step_llm_raw_get("s1", "turn-2", 2, Some("/repo"))
        .await
        .expect("raw payload")
        .expect("raw payload");
    assert_eq!(raw_payload["messages"][0]["content"], "hello");
    assert_eq!(
        server.client().session_archived_get(Some("/repo")).await.expect("archived"),
        vec!["s-old".to_string()]
    );
    assert!(
        server
            .client()
            .session_archived_put(Some("/repo"), &["s-old".to_string()])
            .await
            .expect("archived put")
    );
    assert_eq!(
        server.client().session_scope_get(Some("/ignored"), Some("project")).await.expect("scope"),
        Some("global-scope".to_string())
    );
    assert!(server.client().session_scope_put(Some("global-scope")).await.expect("scope put"));
    assert_eq!(
        server
            .client()
            .session_title_generate_in_directory(
                "s1",
                Some("/repo"),
                &GatewaySessionTitleGenerateBody {
                    regenerate_if_title: None,
                    content: "hello world".to_string(),
                    preferred_model: Some("gpt".to_string()),
                    acp_agent: None,
                },
            )
            .await
            .expect("title")
            .title,
        "Generated"
    );

    assert_eq!(server.take_request().path, "/v1/session?directory=%2Frepo");
    assert_eq!(server.take_request().path, "/v1/session/s1?directory=%2Frepo");
    assert_eq!(server.take_request().path, "/v1/session/s1/message?directory=%2Frepo");
    assert_eq!(server.take_request().path, "/v1/session/s1/message?directory=%2Frepo&limit=25");
    let request = server.take_request();
    assert_eq!(request.method, "POST");
    assert_eq!(request.path, "/v1/session?directory=%2Frepo");
    assert_eq!(request.body["parentID"], "parent");
    let request = server.take_request();
    assert_eq!(request.method, "PATCH");
    assert_eq!(request.path, "/v1/session/s1?directory=%2Frepo");
    assert_eq!(request.body["time"]["archived"], 123);
    let request = server.take_request();
    assert_eq!(request.method, "DELETE");
    assert_eq!(request.path, "/v1/session/s1?directory=%2Frepo");
    let request = server.take_request();
    assert_eq!(request.path, "/v1/session/s1/fork?directory=%2Frepo");
    assert_eq!(request.body["messageID"], "m1");
    let request = server.take_request();
    assert_eq!(request.path, "/v1/session/s1/reset?directory=%2Frepo");
    assert_eq!(request.body, serde_json::json!({"messageID": "m1"}));
    assert_eq!(server.take_request().path, "/v1/session/s1/summarize?directory=%2Frepo");
    let request = server.take_request();
    assert_eq!(request.method, "PUT");
    assert_eq!(request.path, "/v1/session/s1/todo?directory=%2Frepo");
    assert_eq!(request.body["todos"][0]["priority"], "high");
    assert_eq!(server.take_request().path, "/v1/session/s1/todo?directory=%2Frepo");
    assert_eq!(server.take_request().path, "/v1/session/s1/diff?directory=%2Frepo&messageID=m1");
    assert_eq!(server.take_request().path, "/v1/session/s1/diff");
    assert_eq!(server.take_request().path, "/v1/session/s1/ui?directory=%2Frepo");
    assert_eq!(server.take_request().path, "/v1/session/missing/any");
    let request = server.take_request();
    assert_eq!(request.method, "PUT");
    assert_eq!(request.path, "/v1/session/s1/ui?directory=%2Frepo");
    assert_eq!(request.body["messages"][0]["content"], "hello");
    assert_eq!(server.take_request().path, "/v1/session/ui-previews?directory=%2Frepo");
    assert_eq!(server.take_request().path, "/v1/session/missing/preview?directory=%2Frepo");
    assert_eq!(server.take_request().path, "/v1/session/missing/path?directory=%2Frepo");
    assert_eq!(
        server.take_request().path,
        "/v1/session/s1/turn/turn-2/step/2/llm-raw?directory=%2Frepo"
    );
    assert_eq!(server.take_request().path, "/v1/session/archived?directory=%2Frepo");
    let request = server.take_request();
    assert_eq!(request.method, "PUT");
    assert_eq!(request.path, "/v1/session/archived?directory=%2Frepo");
    assert_eq!(request.body, json!(["s-old"]));
    assert_eq!(server.take_request().path, "/v1/session/scope");
    let request = server.take_request();
    assert_eq!(request.method, "PUT");
    assert_eq!(request.path, "/v1/session/scope");
    assert_eq!(request.body["scope"], "global-scope");
    let request = server.take_request();
    assert_eq!(request.method, "POST");
    assert_eq!(request.path, "/v1/session/s1/title?directory=%2Frepo");
    assert_eq!(request.body["preferred_model"], "gpt");
    server.join();
}

#[cfg(not(target_arch = "wasm32"))]
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn session_todo_get_blocking_uses_same_route_and_directory_query() {
    let tenant = vw_api_transport::TenantScope::new("platform-session", "company-session")
        .expect("tenant scope");
    let server = test_support::server_with_tenant_scope(
        vec![(
            200,
            json!([{"content": "Blocking", "status": "done", "priority": "low", "id": "todo"}]),
        )],
        tenant,
    );

    let todos =
        server.client().session_todo_get_blocking("s1", Some("/repo")).expect("blocking todos");

    assert_eq!(todos[0].content, "Blocking");
    let request = server.take_request();
    assert_eq!(request.path, "/v1/session/s1/todo?directory=%2Frepo");
    assert_eq!(request.header(vw_api_transport::PLATFORM_ID_HEADER), Some("platform-session"));
    assert_eq!(request.header(vw_api_transport::COMPANY_ID_HEADER), Some("company-session"));
    server.join();
}

#[tokio::test]
async fn acp_session_options_follow_capabilities_http_contract() {
    use vw_api_acp_model::acp_session::{AcpOptionKind, AcpSessionSelection};
    let server = test_support::server(vec![
        (200, json!({"connected":false,"options":[]})),
        (200, json!({"connected":true,"options":[]})),
        (400, json!({"error":"rejected"})),
    ]);
    let client = server.client();
    assert!(!client.acp_session_options("session-a", Some("/repo")).await.unwrap().connected);
    let selection = AcpSessionSelection { kind: AcpOptionKind::Mode, value: "code".into() };
    assert!(
        client.acp_session_select("session-a", Some("/repo"), &selection).await.unwrap().connected
    );
    assert!(client.acp_session_select("session-a", Some("/repo"), &selection).await.is_err());
    let requests = [server.take_request(), server.take_request(), server.take_request()];
    server.join();
    assert_eq!(requests[0].method, "GET");
    assert!(requests[0].path.contains("/v1/session/session-a/acp-options"));
    assert_eq!(requests[1].method, "PUT");
    assert_eq!(requests[1].body, json!({"kind":{"kind":"mode"},"value":"code"}));
}

#[tokio::test]
async fn agent_session_identity_preserves_read_only_ui_projection() {
    let mut payload = serde_json::to_value(chat_session()).unwrap();
    payload["agent_binding"] =
        json!({"agent":"acp-codex", "label":"Saved name", "acp_agent":"codex"});
    let server = test_support::server(vec![(200, payload)]);
    let result =
        server.client().session_ui_get_with_raw("s1", Some("/repo")).await.unwrap().unwrap();
    let identity = result.agent_binding.unwrap();
    assert_eq!(identity.agent, "acp-codex");
    assert_eq!(identity.acp_agent.as_deref(), Some("codex"));
    assert_eq!(identity.label.as_deref(), Some("Saved name"));
    let upload = serde_json::to_value(result.session).unwrap();
    assert!(upload.get("agent_binding").is_none(), "UI saves must omit the trusted projection");
}

#[tokio::test]
async fn acp_model_source_ui_round_trips_confirmed_selection_over_http() {
    use vw_api_acp_model::acp_model_source::{
        AcpModelSource, AcpModelSourceUpdate, AcpSessionModelSelection,
    };
    let update = AcpModelSourceUpdate {
        agent: "claude".into(),
        selection: AcpSessionModelSelection {
            source: AcpModelSource::SessionModel,
            provider_id: Some("custom".into()),
            model: Some("custom/nested/model".into()),
        },
    };
    let server = test_support::server(vec![(
        200,
        json!({
            "acp_model_source":"session_model", "connected":false,"options":[],
            "selected_model":update.selection,
            "model_source_capabilities":[{"status":"unsupported","source":"cli_local","reason":"unsupported_cli"}]
        }),
    )]);
    let options =
        server.client().acp_session_model_source("s1", Some("/repo path"), &update).await.unwrap();
    assert_eq!(options.selected_model, Some(update.selection.clone()));
    let request = server.take_request();
    assert_eq!(request.method, "PUT");
    assert_eq!(request.path, "/v1/session/s1/acp-model-source?directory=%2Frepo+path");
    assert_eq!(request.body, json!(update));
    assert!(!request.body.to_string().contains("api_key"));
    server.join();
}

#[tokio::test]
async fn acp_model_source_ui_surfaces_http_rejection_without_fallback() {
    use vw_api_acp_model::acp_model_source::AcpModelSourceUpdate;
    let server =
        test_support::server(vec![(400, json!({"message":"unsupported CLI model source"}))]);
    let update = AcpModelSourceUpdate { agent: "qoder".into(), selection: Default::default() };
    let error = server.client().acp_session_model_source("s1", None, &update).await.unwrap_err();
    assert!(error.contains("unsupported CLI model source"), "{error}");
    assert_eq!(server.take_request().method, "PUT");
    server.join();
}

#[tokio::test]
async fn acp_model_source_draft_checks_the_gateway_without_putting_a_session_selection() {
    use vw_api_acp_model::acp_model_source::{
        AcpModelSourceRejectionReason as Reason, AcpModelSourceUpdate,
    };
    let reason = Reason::UnsupportedProtocol.message();
    let server = test_support::server(vec![(400, json!({"error":reason}))]);
    let update = AcpModelSourceUpdate { agent: "codex".into(), selection: Default::default() };
    let error = server.client().validate_acp_model_source("/repo path", &update).await.unwrap_err();
    assert!(error.contains(reason));
    let request = server.take_request();
    assert_eq!(request.method, "POST");
    assert_eq!(request.path, "/v1/acp-model-source/codex?directory=%2Frepo+path");
    assert_eq!(request.body, json!(update.selection));
    server.join();
}

#[tokio::test]
async fn scoped_diff_request_reconnects_with_same_scope_and_keeps_cli_vector() {
    use vw_api_session::{GatewaySessionChangeDetailQuery, SessionChangeCoverage};
    let response = json!({"sessionID":"s","scope":{"kind":"turn","messageID":"u"},
        "revision":3,"coverage":"complete","files":[]});
    let server =
        test_support::server(vec![(200, response.clone()), (200, response), (200, json!([]))]);
    let query =
        GatewaySessionDiffQuery { directory: Some("/repo".into()), message_id: Some("u".into()) };
    let empty = GatewaySessionDiffQuery { message_id: Some(" ".into()), ..query.clone() };
    assert!(server.client().session_change_summary("s", &empty).await.is_err());
    let summary = server.client().session_change_summary("s", &query).await.unwrap();
    let details = server
        .client()
        .session_change_details(
            "s",
            &GatewaySessionChangeDetailQuery { query: query.clone(), file_id: None },
        )
        .await
        .unwrap();
    assert_eq!(summary.scope, query.scope());
    assert_eq!(summary.revision, details.revision);
    assert_eq!(details.coverage, SessionChangeCoverage::Complete);
    let files: Vec<snapshot_types::FileDiff> =
        server.client().session_diff("s", &GatewaySessionDiffQuery::default()).await.unwrap();
    assert!(files.is_empty());
    assert_eq!(
        server.take_request().path,
        "/v1/session/s/changes/summary?directory=%2Frepo&messageID=u"
    );
    assert_eq!(
        server.take_request().path,
        "/v1/session/s/changes/details?directory=%2Frepo&messageID=u"
    );
    assert_eq!(server.take_request().path, "/v1/session/s/diff");
    server.join();
}

#[tokio::test]
async fn acp_native_14_client_keeps_draft_and_session_scopes_separate() {
    use vw_api_acp_model::native_options::*;
    let server = test_support::server(vec![
        (200, json!("no_capability")),
        (200, json!({"failed":"busy"})),
        (200, json!({"failed":"connection_required"})),
    ]);
    let client = server.client();
    let request = AcpNativeDraftRequest::Query(AcpNativeDraft {
        project_id: "p".into(),
        agent: "profile".into(),
    });
    assert_eq!(
        client.acp_native_draft("window 2", &request).await.unwrap(),
        AcpNativeResponse::NoCapability
    );
    let sent = server.take_request();
    assert_eq!(sent.path, "/v1/acp-native-draft?form=window+2");
    assert_eq!(sent.body, json!({"query":{"project_id":"p","agent":"profile"}}));
    assert_eq!(
        client.acp_native_options("s/1", Some("/repo")).await.unwrap(),
        AcpNativeResponse::Failed(AcpNativeError::Busy)
    );
    assert_eq!(
        server.take_request().path,
        "/v1/session/s%2F1/acp-options?directory=%2Frepo&native=true"
    );
    assert_eq!(
        client.acp_native_update("s/1", None, &AcpNativeSessionUpdate::Clear).await.unwrap(),
        AcpNativeResponse::Failed(AcpNativeError::ConnectionRequired)
    );
    let sent = server.take_request();
    assert_eq!(sent.method, "PUT");
    assert_eq!(sent.path, "/v1/session/s%2F1/acp-options?native=true");
    assert_eq!(sent.body, json!("clear"));
    server.join();
}

#[tokio::test]
async fn collab_12_history_snapshot_stop_and_stale_version() {
    let run = json!({"parent_session_id":"s/1","parent_message_id":"m","request_id":"req",
        "run_id":"r?#","seq":7,"plan_version":1,"status":"running","created_at_ms":1,
        "updated_at_ms":2,"summary":"","actions":["stop"]});
    let mut snapshot = run.clone();
    snapshot["attempts"] = json!([]);
    let server = test_support::server(vec![
        (200, json!({"runs":[run],"next_cursor":"a+b"})),
        (200, json!({"runs":[],"next_cursor":null})),
        (200, snapshot.clone()),
        (200, snapshot),
        (409, json!({"error":"stale_version"})),
        (503, json!({"message":"offline"})),
    ]);
    let client = server.client();
    let dir = Some("/repo");
    let page = client.collaboration_runs(dir, None, 2).await.unwrap();
    assert_eq!(page.runs[0].seq, 7);
    assert_eq!(server.take_request().path, "/v1/chat/collaboration/runs?directory=%2Frepo&limit=2");
    let page =
        client.session_collaborations("s/1", dir, page.next_cursor.as_deref(), 2).await.unwrap();
    assert!(page.runs.is_empty());
    assert_eq!(
        server.take_request().path,
        "/v1/session/s%2F1/collaborations?directory=%2Frepo&limit=2&cursor=a%2Bb"
    );
    assert!(client.collaboration_snapshot("s/1", "..", dir).await.is_err());
    let snapshot = client.collaboration_snapshot("s/1", "r?#", dir).await.unwrap();
    assert_eq!(
        server.take_request().path,
        "/v1/session/s%2F1/collaborations/r%3F%23?directory=%2Frepo"
    );
    let stopped = client.stop_collaboration("s/1", "r?#", dir, snapshot.run.seq).await.unwrap();
    assert_eq!(stopped, snapshot);
    let request = server.take_request();
    assert_eq!(request.method, "POST");
    assert_eq!(request.path, "/v1/session/s%2F1/collaborations/r%3F%23/stop?directory=%2Frepo");
    assert_eq!(request.body, json!({"expected_seq":7}));
    assert!(matches!(
        client.stop_collaboration("s/1", "r?#", dir, 6).await,
        Err(super::CollaborationClientError::Business(
            vw_api_session::CollaborationError::StaleVersion
        ))
    ));
    assert_eq!(server.take_request().body, json!({"expected_seq":6}));
    assert!(matches!(
        client.collaboration_agents(dir).await,
        Err(super::CollaborationClientError::Http(503))
    ));
    assert_eq!(server.take_request().method, "GET");
    server.join();
}
