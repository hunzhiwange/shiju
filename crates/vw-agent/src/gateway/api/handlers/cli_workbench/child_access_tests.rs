use reqwest::StatusCode;
use serde_json::{Value, json};
use vw_api_transport::{ProjectId, TenantScope, USER_ID_HEADER, UserId};
use vw_api_types::cli_workbench::{CliWorkbenchSession, CliWorkbenchTarget};

use super::{ChildAccess, CliWorkbenchChildContext, WORKBENCH};
use crate::gateway::api::handlers::cli_workbench::{ProcessState, Session, capabilities};

#[tokio::test]
async fn cli_workbench_child_access_restricts_project_identity_and_routes() {
    let tenant = TenantScope::new("workbench-child", "fixture")
        .unwrap()
        .with_user_id(UserId::new("bound-user").unwrap());
    let project = "child-project";
    let session_id = "child-session";
    let scope = vw_api_transport::ProjectScope::new(tenant, ProjectId::from(project)).unwrap();
    let access = ChildAccess::start(&scope, session_id).await.unwrap();
    let credential: CliWorkbenchChildContext = serde_json::from_str(access.context()).unwrap();

    struct Cleanup;
    impl Drop for Cleanup {
        fn drop(&mut self) {
            WORKBENCH.lock().sessions.remove("child-session");
        }
    }
    let _cleanup = Cleanup;
    let target = CliWorkbenchTarget::Acp { agent: "acp-fixture".to_owned() };
    WORKBENCH.lock().sessions.insert(
        session_id.to_owned(),
        Session {
            scope,
            acp: None,
            info: CliWorkbenchSession {
                id: session_id.to_owned(),
                project_id: project.to_owned(),
                directory: "/fixture".to_owned(),
                capabilities: capabilities(&target),
                agent_activity: None,
                acp_model_source: None,
                acp_model: None,
                acp_native_selection: None,
                reasoning_effort: None,
                ssh_surface: None,
                recent_request_ids: Vec::new(),
                target,
                state: ProcessState::Running,
            },
            turn: None,
            #[cfg(unix)]
            terminal: None,
            child_access: Some(access),
        },
    );

    let http = reqwest::Client::builder().no_proxy().build().unwrap();
    let base = format!("http://127.0.0.1:{}/v1", credential.port);
    let route = format!("{base}/projects/{project}/cli-workbench/sessions/{session_id}");
    let payload = json!({"request_id": "fixture-request", "text": "review"});
    let response = http.post(format!("{route}/messages")).json(&payload).send().await.unwrap();
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);

    let response = http
        .post(format!("{route}/messages"))
        .bearer_auth(&credential.token)
        .header(USER_ID_HEADER, "untrusted-user")
        .json(&payload)
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::CONFLICT);
    assert_eq!(response.json::<Value>().await.unwrap()["code"], "busy");

    let foreign = format!("{base}/projects/other-project/cli-workbench/sessions/{session_id}");
    let response = http
        .post(format!("{foreign}/messages"))
        .bearer_auth(&credential.token)
        .json(&payload)
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::NOT_FOUND);

    let response =
        http.post(format!("{route}/stop")).bearer_auth(&credential.token).send().await.unwrap();
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn cli_workbench_parallel_dispatch_keeps_local_scope_and_rejects_forwarding() {
    use std::{net::SocketAddr, sync::Arc};

    use axum::{
        Router,
        body::{Body, to_bytes},
        extract::ConnectInfo,
        http::{Request, header},
        middleware::{from_fn, from_fn_with_state},
        response::IntoResponse,
        routing::get,
    };
    use tokio::sync::watch;
    use tokio_util::sync::CancellationToken;
    use tower::ServiceExt;
    use vw_api_types::cli_workbench::{CliWorkbenchMessage, CliWorkbenchMessageId};

    use super::{Binding, authorize, chatgpt, hash_skey};
    use crate::gateway::api::handlers::cli_workbench::{MessageState, Turn};

    let request = |uri: &'static str| {
        Request::builder()
            .uri(uri)
            .header(header::HOST, "127.0.0.1")
            .header(header::AUTHORIZATION, "Bearer child-proof")
            .extension(ConnectInfo("127.0.0.1:12345".parse::<SocketAddr>().unwrap()))
            .body(Body::empty())
            .unwrap()
    };
    let response = Router::new()
        .route(
            "/",
            get(|| async {
                let mut response = StatusCode::NO_CONTENT.into_response();
                response.extensions_mut().insert(chatgpt::local());
                response
            }),
        )
        .layer(from_fn(chatgpt::local_gateway))
        .oneshot(request("/"))
        .await
        .unwrap();
    let local = response.extensions().get::<chatgpt::Local>().unwrap().clone();

    let tenant = TenantScope::new("workbench-child", "local-turn").unwrap();
    let project = "subscription-project";
    let session_id = "subscription-sender";
    let scope = vw_api_transport::ProjectScope::new(tenant, ProjectId::from(project)).unwrap();
    let access = ChildAccess::start(&scope, session_id).await.unwrap();
    struct Cleanup(&'static str);
    impl Drop for Cleanup {
        fn drop(&mut self) {
            WORKBENCH.lock().sessions.remove(self.0);
        }
    }
    let _cleanup = Cleanup(session_id);
    let target = CliWorkbenchTarget::Acp { agent: "acp-fixture".into() };
    WORKBENCH.lock().sessions.insert(
        session_id.into(),
        Session {
            scope: scope.clone(),
            acp: None,
            info: CliWorkbenchSession {
                id: session_id.into(),
                project_id: project.into(),
                directory: "/fixture".into(),
                capabilities: capabilities(&target),
                agent_activity: None,
                acp_model_source: None,
                acp_model: None,
                acp_native_selection: None,
                reasoning_effort: None,
                ssh_surface: None,
                recent_request_ids: Vec::new(),
                target,
                state: ProcessState::Running,
            },
            turn: None,
            #[cfg(unix)]
            terminal: None,
            child_access: Some(access),
        },
    );
    let binding = Arc::new(Binding {
        scope,
        session_id: session_id.into(),
        token_hash: hash_skey("child-proof"),
        terminal_local: local.clone(),
    });
    let router = Router::new()
        .route(
            "/projects/{project}/probe",
            get(|| async {
                chatgpt::spawn_with_local(async { chatgpt::local_enabled_for_test() })
                    .await
                    .unwrap()
                    .to_string()
            }),
        )
        .route_layer(from_fn_with_state(binding, authorize));
    let probe = |forwarded: bool| {
        let mut request = request("/projects/subscription-project/probe");
        if forwarded {
            request.headers_mut().insert(header::FORWARDED, "for=192.0.2.1".parse().unwrap());
        }
        let router = router.clone();
        async move {
            let response = router.oneshot(request).await.unwrap();
            assert_eq!(response.status(), StatusCode::OK);
            to_bytes(response.into_body(), 64).await.unwrap()
        }
    };

    assert_eq!(probe(false).await.as_ref(), b"false");
    let (updates, _) = watch::channel(CliWorkbenchMessage {
        id: CliWorkbenchMessageId {
            request_id: "local".into(),
            sender_user_id: "local".into(),
            target_session_id: session_id.into(),
        },
        turn_id: "local".into(),
        state: MessageState::Submitted,
        manual_submission: false,
        revision: 1,
        approval_request_id: None,
        approval_history: Vec::new(),
        assistant_message_id: None,
        output: String::new(),
        transcript: None,
        output_truncated: false,
        error: None,
    });
    let cancel = CancellationToken::new();
    WORKBENCH.lock().sessions.get_mut(session_id).unwrap().turn = Some(Turn {
        id: "local".into(),
        updates,
        cancel: cancel.clone(),
        chatgpt_local: local,
        assistant_message_id: None,
        pending_approvals: Vec::new(),
    });

    let (first, second, forwarded) = tokio::join!(probe(false), probe(false), probe(true));
    assert_eq!(first.as_ref(), b"true");
    assert_eq!(second.as_ref(), b"true");
    assert_eq!(forwarded.as_ref(), b"false");
    cancel.cancel();
    assert_eq!(probe(false).await.as_ref(), b"false");

    WORKBENCH.lock().sessions.get_mut(session_id).unwrap().info.target =
        CliWorkbenchTarget::ManagedCodex { model: "openai/fixture".into() };
    assert_eq!(probe(false).await.as_ref(), b"true");
    assert_eq!(probe(true).await.as_ref(), b"false");
}
