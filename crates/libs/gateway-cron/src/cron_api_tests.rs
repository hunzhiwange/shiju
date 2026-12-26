use serde_json::json;

use crate::test_support;

use super::{CronAddRequest, CronUpdateRequest};

fn add_request() -> CronAddRequest {
    CronAddRequest {
        name: Some("nightly".to_string()),
        job_type: "command".to_string(),
        schedule_kind: "cron".to_string(),
        schedule: "0 0 * * *".to_string(),
        at: None,
        every_ms: None,
        command: Some("date".to_string()),
        prompt: None,
        session_target: None,
        model: None,
        agent: None,
        acp_agent: None,
        project_path: Some("/work".to_string()),
        wake: Some(true),
        fallbacks: None,
        full_access: None,
        delivery_mode: None,
        delivery_channel: None,
        delivery_to: None,
        delivery_best_effort: None,
        delete_after_run: None,
        ..Default::default()
    }
}

#[tokio::test]
async fn cron_api_covers_list_runs_probe_mutations_and_fallbacks() {
    let server = test_support::server(vec![
        (
            200,
            json!({"jobs": [{
                "id": "job_1",
                "name": "nightly",
                "job_type": "command",
                "schedule_kind": "cron",
                "expression": "0 0 * * *",
                "at": null,
                "every_ms": null,
                "command": "date",
                "prompt": null,
                "model": null,
                "agent": null,
                "project_path": "/work",
                "wake": true,
                "fallbacks": [],
                "full_access": false,
                "delivery_mode": "ui",
                "delivery_channel": null,
                "delivery_to": null,
                "delete_after_run": false,
                "next_run": "2026-06-12T00:00:00Z",
                "last_run": null,
                "last_status": null,
                "last_output": null,
                "enabled": true
            }]}),
        ),
        (404, json!({"error": "missing primary"})),
        (
            200,
            json!({"runs": [{
                "id": 7,
                "job_id": "job_1",
                "started_at": "start",
                "finished_at": "finish",
                "status": "ok",
                "output": "done",
                "duration_ms": 12
            }]}),
        ),
        (404, json!({"error": "not found"})),
        (200, json!({"status": "ok", "job": null})),
        (405, json!({"error": "patch unsupported"})),
        (405, json!({"error": "post unsupported"})),
        (200, json!({"status": "ok", "job": null})),
        (204, json!({})),
    ]);

    let jobs = server.client().cron_jobs_get().await.expect("jobs");
    assert_eq!(jobs[0].id, "job_1");
    assert!(jobs[0].delivery_best_effort);

    let runs = server.client().cron_job_runs_get("job_1").await.expect("runs");
    assert_eq!(runs[0].id, 7);

    assert!(!server.client().cron_extended_api_supported().await.expect("probe"));

    let created = server.client().cron_job_add(&add_request()).await.expect("add");
    assert_eq!(created.status, "ok");

    let updated = server
        .client()
        .cron_job_update("job_1", &CronUpdateRequest { enabled: Some(false), ..Default::default() })
        .await
        .expect("update");
    assert_eq!(updated.status, "ok");

    server.client().cron_job_delete("job_1").await.expect("delete");

    assert_eq!(server.take_request().path, "/v1/cron");
    assert_eq!(server.take_request().path, "/v1/cron/job_1/runs");
    assert_eq!(server.take_request().path, "/v1/cron/runs/job_1");
    assert_eq!(server.take_request().path, "/v1/cron/runs/__probe__");
    let recorded = server.take_request();
    assert_eq!(recorded.method, "POST");
    assert_eq!(recorded.path, "/v1/cron");
    assert_eq!(recorded.body["name"], "nightly");
    assert_eq!(server.take_request().method, "PATCH");
    assert_eq!(server.take_request().method, "POST");
    let recorded = server.take_request();
    assert_eq!(recorded.method, "PUT");
    assert_eq!(recorded.path, "/v1/cron/job_1");
    assert_eq!(recorded.body["enabled"], false);
    let recorded = server.take_request();
    assert_eq!(recorded.method, "DELETE");
    assert_eq!(recorded.path, "/v1/cron/job_1");
    server.join();
}

#[tokio::test]
async fn cron_api_covers_primary_successes_and_legacy_mutation_errors() {
    let server = test_support::server(vec![
        (200, json!({"runs": []})),
        (404, json!({"error": "missing primary"})),
        (404, json!({"error": "missing fallback"})),
        (200, json!({"runs": []})),
        (500, json!({"error": "boom"})),
        (200, json!(null)),
        (200, json!({"status": "ok", "job": null})),
        (405, json!({"error": "patch unsupported"})),
        (200, json!({"status": "ok", "job": null})),
        (405, json!({"error": "patch unsupported"})),
        (200, json!(null)),
    ]);

    assert!(server.client().cron_job_runs_get("ok").await.expect("primary").is_empty());
    assert!(
        server
            .client()
            .cron_job_runs_get("missing")
            .await
            .expect_err("unsupported")
            .contains("定时任务历史接口")
    );
    assert!(server.client().cron_extended_api_supported().await.expect("probe ok"));
    assert!(
        server.client().cron_extended_api_supported().await.expect_err("probe err").contains("500")
    );
    assert_eq!(
        server.client().cron_job_add(&add_request()).await.expect("legacy add").status,
        "ok"
    );
    assert_eq!(
        server
            .client()
            .cron_job_update(
                "patch_ok",
                &CronUpdateRequest { enabled: Some(true), ..Default::default() }
            )
            .await
            .expect("patch ok")
            .status,
        "ok"
    );
    assert_eq!(
        server
            .client()
            .cron_job_update(
                "post_ok",
                &CronUpdateRequest { enabled: Some(true), ..Default::default() }
            )
            .await
            .expect("post ok")
            .status,
        "ok"
    );
    assert_eq!(
        server
            .client()
            .cron_job_update(
                "legacy_post",
                &CronUpdateRequest { enabled: Some(true), ..Default::default() }
            )
            .await
            .expect("legacy post")
            .status,
        "ok"
    );

    assert_eq!(server.take_request().path, "/v1/cron/ok/runs");
    assert_eq!(server.take_request().path, "/v1/cron/missing/runs");
    assert_eq!(server.take_request().path, "/v1/cron/runs/missing");
    assert_eq!(server.take_request().path, "/v1/cron/runs/__probe__");
    assert_eq!(server.take_request().path, "/v1/cron/runs/__probe__");
    assert_eq!(server.take_request().path, "/v1/cron");
    assert_eq!(server.take_request().method, "PATCH");
    assert_eq!(server.take_request().method, "PATCH");
    assert_eq!(server.take_request().method, "POST");
    assert_eq!(server.take_request().method, "PATCH");
    assert_eq!(server.take_request().method, "POST");
    server.join();
}

#[tokio::test]
async fn cron_api_preserves_non_legacy_errors() {
    let server = test_support::server(vec![
        (500, json!({"error": "primary failed"})),
        (404, json!({"error": "missing primary"})),
        (500, json!({"error": "fallback failed"})),
        (500, json!({"error": "add failed"})),
        (500, json!({"error": "patch failed"})),
        (405, json!({"error": "patch unsupported"})),
        (405, json!({"error": "post unsupported"})),
        (500, json!({"error": "put failed"})),
    ]);

    assert!(
        server
            .client()
            .cron_job_runs_get("primary")
            .await
            .expect_err("primary error")
            .contains("500")
    );
    assert!(
        server
            .client()
            .cron_job_runs_get("fallback")
            .await
            .expect_err("fallback error")
            .contains("500")
    );
    assert!(
        server.client().cron_job_add(&add_request()).await.expect_err("add error").contains("500")
    );
    assert!(
        server
            .client()
            .cron_job_update(
                "patch",
                &CronUpdateRequest { enabled: Some(true), ..Default::default() }
            )
            .await
            .expect_err("patch error")
            .contains("500")
    );
    assert!(
        server
            .client()
            .cron_job_update(
                "put",
                &CronUpdateRequest { enabled: Some(true), ..Default::default() }
            )
            .await
            .expect_err("put error")
            .contains("500")
    );

    assert_eq!(server.take_request().path, "/v1/cron/primary/runs");
    assert_eq!(server.take_request().path, "/v1/cron/fallback/runs");
    assert_eq!(server.take_request().path, "/v1/cron/runs/fallback");
    assert_eq!(server.take_request().path, "/v1/cron");
    assert_eq!(server.take_request().method, "PATCH");
    assert_eq!(server.take_request().method, "PATCH");
    assert_eq!(server.take_request().method, "POST");
    assert_eq!(server.take_request().method, "PUT");
    server.join();
}

#[tokio::test]
async fn cron_api_encodes_job_ids_and_starts_updates_with_canonical_patch() {
    let server = test_support::server(vec![
        (200, json!({"runs": []})),
        (200, json!({"status": "ok", "job": null})),
        (204, json!(null)),
    ]);

    server.client().cron_job_runs_get("job /一").await.expect("runs");
    server
        .client()
        .cron_job_update(
            "job /一",
            &CronUpdateRequest { enabled: Some(false), ..Default::default() },
        )
        .await
        .expect("update");
    server.client().cron_job_delete("job /一").await.expect("delete");

    let runs = server.take_request();
    assert_eq!(runs.method, "GET");
    assert_eq!(runs.path, "/v1/cron/job%20%2F%E4%B8%80/runs");
    let update = server.take_request();
    assert_eq!(update.method, "PATCH");
    assert_eq!(update.path, "/v1/cron/job%20%2F%E4%B8%80");
    let delete = server.take_request();
    assert_eq!(delete.method, "DELETE");
    assert_eq!(delete.path, "/v1/cron/job%20%2F%E4%B8%80");
    server.join();
}

#[test]
fn wb_schedule_api_patch_window_distinguishes_missing_null_and_value() {
    let missing: CronUpdateRequest = serde_json::from_value(json!({})).unwrap();
    let clear: CronUpdateRequest = serde_json::from_value(json!({"starts_at":null})).unwrap();
    let set: CronUpdateRequest =
        serde_json::from_value(json!({"ends_at":"2099-01-01T00:00:00Z"})).unwrap();
    assert!(serde_json::to_value(missing).unwrap().get("starts_at").is_none());
    assert_eq!(serde_json::to_value(clear).unwrap().get("starts_at"), Some(&json!(null)));
    assert_eq!(serde_json::to_value(set).unwrap()["ends_at"], "2099-01-01T00:00:00Z");
}

#[tokio::test]
async fn wb_schedule_api_preview_transports_normalized_fields() {
    use super::{CronPreviewRequest, CronPreviewResponse};
    let normalized = json!({"schedule_kind":"biweekly", "anchor_date":"2099-01-01", "weekdays":[1,3], "hour":9, "minute":30, "timezone":"Asia/Shanghai", "starts_at":"2098-12-31T16:00:00+00:00", "ends_at":"2099-03-01T16:00:00+00:00"});
    let server = test_support::server(vec![(
        200,
        json!({"normalized":normalized, "timezone":"Asia/Shanghai", "candidates":["2099-01-05T01:30:00+00:00"]}),
    )]);
    let request: CronPreviewRequest = serde_json::from_value(json!({"schedule_kind":"biweekly", "anchor_date":"2099-01-01", "weekdays":[1,3], "hour":9, "minute":30, "timezone":"Asia/Shanghai", "start_date":"2099-01-01", "end_date":"2099-03-01"})).unwrap();
    let result: CronPreviewResponse =
        server.client().cron_schedule_preview(&request).await.unwrap();
    assert_eq!(result.timezone, "Asia/Shanghai");
    assert_eq!(result.normalized.weekdays, Some(vec![1, 3]));
    assert_eq!(result.normalized.starts_at, Some(Some("2098-12-31T16:00:00+00:00".into())));
    assert_eq!(result.candidates, vec!["2099-01-05T01:30:00+00:00"]);
    let sent = server.take_request();
    assert_eq!(sent.method, "POST");
    assert_eq!(sent.path, "/v1/cron/preview");
    assert_eq!(sent.body["timezone"], "Asia/Shanghai");
    assert_eq!(sent.body["start_date"], "2099-01-01");
    assert_eq!(sent.body["weekdays"], json!([1, 3]));
    server.join();
}

#[tokio::test]
async fn wb_schedule_api_new_fields_reject_unsupported_gateway_before_mutating() {
    for (status, response) in [
        (404, json!({"error":"unsupported"})),
        (405, json!({"error":"unsupported"})),
        (500, json!({"error":"Failed to update cron job: Cron job 'preview' not found"})),
        (200, json!({"status":"ok","job":null})),
    ] {
        let server = test_support::server(vec![(status, response)]);
        let request =
            super::CronAddRequest { timezone: Some("Asia/Shanghai".into()), ..add_request() };
        let error = server.client().cron_job_add(&request).await.unwrap_err();
        assert!(error.contains("不支持"), "{error}");
        assert_eq!(server.take_request().path, "/v1/cron/preview");
        server.join();
    }
}

#[tokio::test]
async fn wb_schedule_api_new_update_never_retries_legacy_methods() {
    let server = test_support::server(vec![
        (
            200,
            json!({"normalized":{"schedule_kind":"every","every_ms":1000,"timezone":"UTC"},"timezone":"UTC","candidates":["2099-01-01T00:00:00+00:00"]}),
        ),
        (405, json!({"error":"unsupported patch"})),
    ]);
    let request = CronUpdateRequest { ends_at: Some(None), ..Default::default() };
    assert!(server.client().cron_job_update("job-1", &request).await.unwrap_err().contains("405"));
    assert_eq!(server.take_request().path, "/v1/cron/preview");
    let sent = server.take_request();
    assert_eq!(sent.method, "PATCH");
    assert_eq!(sent.body.get("ends_at"), Some(&json!(null)));
    server.join();
}

#[tokio::test]
async fn wb_schedule_api_local_at_and_date_fields_survive_transport() {
    let server = test_support::server(vec![
        (
            200,
            json!({"normalized":{"schedule_kind":"at","at":"2099-01-01T01:00:00+00:00","timezone":"UTC"},"timezone":"UTC","candidates":["2099-01-01T01:00:00+00:00"]}),
        ),
        (200, json!({"status":"ok","job":null})),
    ]);
    let request = super::CronAddRequest {
        schedule_kind: "at".into(),
        schedule: String::new(),
        local_at: Some("2099-01-01T09:00".into()),
        timezone: Some("Asia/Shanghai".into()),
        ..add_request()
    };
    server.client().cron_job_add(&request).await.unwrap();
    server.take_request();
    let sent = server.take_request();
    assert_eq!(sent.body["local_at"], "2099-01-01T09:00");
    assert_eq!(sent.body["timezone"], "Asia/Shanghai");
    server.join();
}

#[tokio::test]
async fn wb_schedule_api_capability_probe_rejects_legacy_before_updates() {
    let server = test_support::server(vec![(
        400,
        json!({"error":"RFC3339 time is required for at schedule"}),
    )]);
    let request = super::CronAddRequest { timezone: Some("UTC".into()), ..add_request() };
    let error = server.client().cron_job_add(&request).await.unwrap_err();
    let sent = server.take_request();
    assert_eq!(sent.body["schedule_kind"], "at");
    assert!(sent.body.get("at").is_none());
    assert_eq!(sent.body["local_at"], "9999-01-01T00:00");
    assert_eq!(sent.body["timezone"], "UTC");
    assert!(error.contains("不支持"), "{error}");
    server.join();
}

#[tokio::test]
async fn cron_history_client_decodes_running_and_finished() {
    let server = test_support::server(vec![(
        200,
        json!({"runs":[
        {"id":null,"execution_id":"active-1","job_id":"a","name":null,"started_at":"start","finished_at":null,"duration_ms":null,"status":"running","output":null},
        {"id":1,"execution_id":null,"job_id":"b","name":"任务","started_at":"start","finished_at":"end","duration_ms":12,"status":"ok","output":"done"},
        {"id":2,"execution_id":null,"job_id":"b","name":"任务","started_at":"start","finished_at":"end","duration_ms":12,"status":"error","output":null},
        {"id":3,"execution_id":null,"job_id":"b","name":"任务","started_at":"start","finished_at":"end","duration_ms":12,"status":"unknown","output":null}
    ],"finished_limit":200,"truncated":true}),
    )]);
    let history = server.client().cron_history_get().await.unwrap();
    assert_eq!(history.runs.len(), 4);
    assert_eq!(history.runs[0].execution_id.as_deref(), Some("active-1"));
    assert!(history.runs[0].finished_at.is_none());
    assert_eq!(history.runs[1].id, Some(1));
    assert_eq!(history.runs[2].status, "error");
    assert_eq!(history.runs[3].status, "unknown");
    assert!(history.truncated);
    assert_eq!(history.finished_limit, 200);
    assert_eq!(server.take_request().path, "/v1/cron/history");
    server.join();
}

#[tokio::test]
async fn cron_history_client_propagates_errors() {
    let server = test_support::server(vec![
        (401, json!({"error":"unauthorized"})),
        (404, json!({"error":"unsupported"})),
        (500, json!({"error":"failed"})),
    ]);
    for code in ["401", "404", "500"] {
        assert!(server.client().cron_history_get().await.unwrap_err().contains(code));
        assert_eq!(server.take_request().path, "/v1/cron/history");
    }
    server.join();
}

#[tokio::test]
async fn cron_history_client_reports_network_and_decode_errors() {
    let server = test_support::server(vec![]);
    let client = server.client().clone();
    server.join();
    assert!(client.cron_history_get().await.is_err());
    let server = test_support::server(vec![(200, json!({"runs":[]}))]);
    assert!(server.client().cron_history_get().await.is_err());
    assert_eq!(server.take_request().path, "/v1/cron/history");
    server.join();
}

#[tokio::test]
async fn wb_schedule_acceptance_transport_preserves_configuration_through_edit() {
    let fields = json!({
        "schedule_kind":"biweekly", "anchor_date":"2096-12-24", "weekdays":[1,5],
        "hour":9, "minute":30, "timezone":"Asia/Shanghai",
        "starts_at":"2096-12-23T16:00:00+00:00", "ends_at":"2097-01-31T16:00:00+00:00"
    });
    let preview = json!({"normalized":fields,"timezone":"Asia/Shanghai",
        "candidates":["2096-12-24T01:30:00+00:00"]});
    let probe = json!({"normalized":{"schedule_kind":"at","at":"9999-01-01T00:00:00+00:00","timezone":"UTC"},
        "timezone":"UTC","candidates":["9999-01-01T00:00:00+00:00"]});
    let mut saved = fields.clone();
    for (key, value) in json!({"id":"acceptance", "name":"中文任务", "job_type":"agent",
        "prompt":"检查项目", "agent":"fixture", "model":"fixture-model", "project_path":"/fixture",
        "full_access":false, "delivery_mode":"announce", "delivery_channel":"slack",
        "delivery_to":"fixture-target", "delivery_best_effort":false,
        "enabled":true, "next_run":"2096-12-24T01:30:00+00:00"})
    .as_object()
    .unwrap()
    {
        saved[key] = value.clone();
    }
    let mut edited = saved.clone();
    edited["weekdays"] = json!([3, 7]);
    edited["ends_at"] = json!(null);
    let server = test_support::server(vec![
        (200, preview),
        (200, probe.clone()),
        (200, json!({"status":"ok","job":saved})),
        (200, json!({"jobs":[saved]})),
        (200, probe),
        (200, json!({"status":"ok","job":edited})),
        (200, json!({"jobs":[edited]})),
    ]);
    let client = server.client();
    let input: super::CronPreviewRequest = serde_json::from_value(fields.clone()).unwrap();
    let normalized = client.cron_schedule_preview(&input).await.unwrap().normalized;
    assert_eq!(normalized.timezone.as_deref(), Some("Asia/Shanghai"));
    let mut create = saved.clone();
    create["schedule"] = json!("");
    let request: CronAddRequest = serde_json::from_value(create).unwrap();
    client.cron_job_add(&request).await.unwrap();
    let read = client.cron_jobs_get().await.unwrap().remove(0);
    assert_eq!(read.prompt.as_deref(), Some("检查项目"));
    assert_eq!(read.delivery_to.as_deref(), Some("fixture-target"));
    assert!(!read.full_access);
    let patch =
        CronUpdateRequest { weekdays: Some(vec![3, 7]), ends_at: Some(None), ..Default::default() };
    client.cron_job_update(&read.id, &patch).await.unwrap();
    let reopened = client.cron_jobs_get().await.unwrap().remove(0);
    assert_eq!(reopened.weekdays, Some(vec![3, 7]));
    assert!(reopened.ends_at.is_none());
    assert_eq!(reopened.timezone, read.timezone);
    assert_eq!(reopened.project_path, read.project_path);
    let preview_sent = server.take_request();
    assert_eq!(preview_sent.path, "/v1/cron/preview");
    assert_eq!(preview_sent.body["ends_at"], fields["ends_at"]);
    server.take_request();
    let created_sent = server.take_request();
    assert_eq!(created_sent.path, "/v1/cron");
    for key in [
        "timezone",
        "starts_at",
        "ends_at",
        "weekdays",
        "anchor_date",
        "prompt",
        "delivery_to",
        "full_access",
    ] {
        assert_eq!(created_sent.body[key], saved[key], "{key}");
    }
    server.take_request();
    server.take_request();
    let edit_sent = server.take_request();
    assert_eq!(edit_sent.method, "PATCH");
    assert_eq!(edit_sent.path, "/v1/cron/acceptance");
    assert_eq!(edit_sent.body["weekdays"], json!([3, 7]));
    assert_eq!(edit_sent.body["ends_at"], json!(null));
    assert!(edit_sent.body.get("starts_at").is_none());
    server.take_request();
    server.join();
}

#[tokio::test]
async fn acp_native_06_client_checks_support_and_transmits_explicit_null() {
    let selection = json!({"backend":"local","values":[{"address":"model","value":"组织/模型 A"}]});
    let request = CronAddRequest {
        job_type: "agent".into(),
        prompt: Some("run".into()),
        command: None,
        acp_agent: Some("local".into()),
        acp_model_source: Some(crate::AcpModelSource::CliLocal),
        acp_native_selection: Some(serde_json::from_value(selection.clone()).unwrap()),
        ..add_request()
    };
    let supported = json!({"execution_options_supported":true,"acp_native_selection_supported":true});
    let server = test_support::server(vec![
        (200, json!({"execution_options_supported":true})),
        (200, supported.clone()),
        (200, json!({"status":"ok"})),
        (200, supported),
        (200, json!({"status":"ok"})),
    ]);
    let client = server.client();
    assert!(client.cron_job_add(&request).await.is_err());
    client.cron_job_add(&request).await.unwrap();
    let patch = CronUpdateRequest { acp_native_selection: Some(None), ..Default::default() };
    client.cron_job_update("job", &patch).await.unwrap();
    assert_eq!(server.take_request().method, "GET");
    assert_eq!(server.take_request().method, "GET");
    let create = server.take_request();
    assert_eq!(create.body["acp_native_selection"], selection);
    assert!(create.body["model"].is_null());
    assert_eq!(server.take_request().method, "GET");
    let update = server.take_request();
    assert_eq!(update.method, "PATCH");
    assert_eq!(update.body.get("acp_native_selection"), Some(&serde_json::Value::Null));
    server.join();
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn acp_native_12_api_patch_reaches_cron_gateway_without_generic_effort() {
    use crate::{handlers::cron_add_patch, requests::CronAddBody};
    let saved = json!({"backend":"local","values":[{"address":"model","value":"组织/模型 A"}]});
    let body: CronAddBody = serde_json::from_value(json!({
        "job_type":"agent","prompt":"run","acp_agent":"local","acp_model_source":"cli_local",
        "acp_native_selection":saved,"reasoning_effort":"high","fallbacks":["client/backup"]
    })).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let config = agent_config::runtime::Config {
        workspace_dir: dir.path().to_owned(), ..Default::default()
    };
    let mut patch = cron_add_patch(&body);
    patch.job_type = Some(agent_cron::JobType::Agent);
    patch.prompt = body.prompt;
    patch.reasoning_effort = body.reasoning_effort.map(Some);
    let job = agent_cron::create_job(&config, agent_cron::Schedule::Every { every_ms: 60000 }, patch).unwrap();
    let job = agent_cron::get_job(&config, &job.id).unwrap();
    let (_, request) = agent_cron::scheduler::cron_gateway_agent_request(&config, &job, "run", None).unwrap();
    assert_eq!(request.options.unwrap()["acp_native_selection"], saved);
    assert!(request.reasoning_effort.is_none() && request.model.is_none());
    assert_eq!(job.fallbacks, ["client/backup"]);
}
