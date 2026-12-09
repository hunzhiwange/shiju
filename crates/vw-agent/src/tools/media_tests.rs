use std::sync::Arc;

use agent_gateway::api::media::MediaJobState;

use crate::gateway::api::handlers::media::tests::Fixture;
use crate::tools::{
    ToolCallError, ToolRuntimeContext, execute_tool_from_registry, execution_tools_for_context,
};

use super::*;

fn registry(fixture: &Fixture, context: &ToolUseContext) -> Vec<Box<dyn Tool>> {
    let workspace = fixture.workspace();
    let config = crate::config::Config {
        workspace_dir: workspace.to_path_buf(),
        config_path: workspace.join(".vibewindow.json"),
        ..Default::default()
    };
    execution_tools_for_context(
        &ToolRuntimeContext::new(context.session(), Some(workspace.to_string_lossy().into_owned()))
            .with_tool_use_context(context.clone())
            .with_test_config(config),
    )
}

async fn call(
    tools: &[Box<dyn Tool>],
    context: Arc<ToolUseContext>,
    name: &str,
    input: Value,
) -> Result<MediaJob, ToolCallError> {
    let result = execute_tool_from_registry(tools, name, input, context).await?;
    Ok(serde_json::from_value(result.result.model_result).expect("structured media job"))
}

#[tokio::test]
async fn media_agent_tool_discovers_checks_permissions_and_submits_once() {
    let fixture = Fixture::new_shiju().await;
    let context = fixture.tool_context(true).await.unwrap();
    let context = Arc::new(
        (*context).clone().with_message_id("assistant-turn").with_tool_call_id("call-image"),
    );
    let tools = registry(&fixture, &context);
    let spec = |name| tools.iter().find(|tool| tool.name() == name).unwrap().spec();
    assert!(!spec(MEDIA_SUBMIT_TOOL_ID).read_only);
    assert!(spec(MEDIA_STATUS_TOOL_ID).read_only);
    assert_eq!(
        spec(MEDIA_SUBMIT_TOOL_ID).input_schema["properties"]["operation"]["enum"]
            .as_array()
            .unwrap()
            .len(),
        7
    );

    assert!(fixture.tool_context(false).await.is_none());
    let unauthenticated = Arc::new(ToolUseContext::new(context.session(), None));
    let input = json!({"operation": "image_generate", "text": "draw"});
    let denied = call(&tools, unauthenticated, MEDIA_SUBMIT_TOOL_ID, input.clone()).await;
    assert!(matches!(denied, Err(ToolCallError::Denied { .. })));

    let readonly =
        Arc::new((*context).clone().with_security(Arc::new(agent_security::SecurityPolicy {
            autonomy: agent_security::AutonomyLevel::ReadOnly,
            ..Default::default()
        })));
    let denied = call(&tools, readonly, MEDIA_SUBMIT_TOOL_ID, input.clone()).await;
    assert!(denied.unwrap_err().message().contains("read-only"));

    let denied = call(
        &tools,
        context.clone(),
        MEDIA_SUBMIT_TOOL_ID,
        json!({
            "operation": "image_generate", "text": "draw",
            "deployment_id": fixture.model.deployment_id, "model_id": "not-entitled"
        }),
    )
    .await;
    assert!(matches!(denied, Err(ToolCallError::Denied { .. })));
    assert_eq!(fixture.image_posts(), 0);

    let context = Arc::new((*context).clone().with_media_model_selection(
        agent_gateway::api::media::MediaModelSelection {
            operation: MediaOperation::ImageGenerate,
            deployment_id: fixture.model.deployment_id.clone(),
            model_id: fixture.model.model_id.clone(),
        },
    ));
    // The turn selection overrides guessed tool arguments, while retries keep the same journal ID.
    let input = json!({"operation": "image_generate", "text": "draw", "model_id": "not-entitled"});
    let (first, second) = tokio::join!(
        call(&tools, context.clone(), MEDIA_SUBMIT_TOOL_ID, input.clone()),
        call(&tools, context.clone(), MEDIA_SUBMIT_TOOL_ID, input),
    );
    let first = first.unwrap();
    assert_eq!(first.id, second.unwrap().id);
    let expected = fixture.wait(first.id).await;
    let job =
        call(&tools, context, MEDIA_STATUS_TOOL_ID, json!({"job_id": first.id})).await.unwrap();
    assert_eq!(job.state, expected);
    let MediaJobState::Succeeded { result } = job.state else { panic!("expected an image") };
    let [asset] = result.assets.as_slice() else { panic!("expected one asset") };
    assert_eq!(asset.mime, "image/png");
    assert!(!asset.id.is_empty());
    assert_eq!(fixture.image_posts(), 1);
}

#[tokio::test]
async fn media_agent_tool_honors_explicit_eligible_deployment_and_reads_existing_job() {
    let fixture = Fixture::new().await;
    let request = fixture.submission(MediaOperation::ImageGenerate, "draw");
    assert_eq!(fixture.submit(&request).await.status(), reqwest::StatusCode::ACCEPTED);
    let expected = fixture.wait(request.request_id).await;
    assert!(matches!(expected, MediaJobState::Succeeded { .. }));

    let context = fixture.tool_context(true).await.unwrap();
    let context = Arc::new(
        (*context).clone().with_message_id("assistant-turn").with_tool_call_id("call-direct"),
    );
    let tools = registry(&fixture, &context);
    let generated = call(
        &tools,
        context.clone(),
        MEDIA_SUBMIT_TOOL_ID,
        json!({
            "operation": "image_generate", "text": "draw",
            "deployment_id": fixture.model.deployment_id, "model_id": fixture.model.model_id
        }),
    )
    .await
    .unwrap();
    assert_ne!(generated.id, request.request_id);
    assert!(matches!(fixture.wait(generated.id).await, MediaJobState::Succeeded { .. }));

    let input = json!({"job_id": request.request_id});
    let result = call(&tools, context.clone(), MEDIA_STATUS_TOOL_ID, input.clone()).await.unwrap();
    assert_eq!(result.state, expected);

    let foreign =
        call(&tools, fixture.other_tool_context().await, MEDIA_STATUS_TOOL_ID, input.clone())
            .await
            .unwrap_err();
    assert_eq!(foreign.message(), "Media resource not found.");

    // Delegation to a different session drops the parent's gateway authority.
    let child = Arc::new(
        (*context).clone().for_child("different-session".into(), vec![MEDIA_STATUS_TOOL_ID.into()]),
    );
    let denied = call(&tools, child, MEDIA_STATUS_TOOL_ID, input).await;
    assert!(matches!(denied, Err(ToolCallError::Denied { .. })));
    assert_eq!(fixture.image_posts(), 2);
}

#[tokio::test]
async fn media_agent_tool_uses_operation_default_until_the_turn_picks_another_model() {
    let fixture = Fixture::new().await;
    let context = fixture.tool_context(true).await.unwrap();
    let context = Arc::new(
        (*context).clone().with_message_id("assistant-turn").with_tool_call_id("default-image"),
    );
    crate::config::update_global_for_tenant(
        &context.tenant_scope(),
        json!({
            "multimodal": { "media_models": { "image_generate": {
                "deployment_id": fixture.model.deployment_id,
                "model_id": "unavailable-default",
            } } }
        }),
    )
    .await
    .unwrap();
    let tools = registry(&fixture, &context);
    let input = json!({"operation": "image_generate", "text": "draw"});
    let unavailable = call(&tools, context.clone(), MEDIA_SUBMIT_TOOL_ID, input.clone()).await;
    assert!(matches!(unavailable, Err(ToolCallError::Denied { .. })));
    assert_eq!(fixture.image_posts(), 0);

    let context = Arc::new((*context).clone().with_media_model_selection(
        agent_gateway::api::media::MediaModelSelection {
            operation: MediaOperation::ImageGenerate,
            deployment_id: fixture.model.deployment_id.clone(),
            model_id: fixture.model.model_id.clone(),
        },
    ));
    let job = call(&tools, context, MEDIA_SUBMIT_TOOL_ID, input).await.unwrap();
    assert!(matches!(fixture.wait(job.id).await, MediaJobState::Succeeded { .. }));
    assert_eq!(fixture.image_posts(), 1);
}

#[tokio::test]
async fn media_agent_tool_submits_a_named_model_batch_and_waits_for_both_jobs() {
    let fixture = Fixture::new_shiju().await;
    let context = fixture.tool_context(true).await.unwrap();
    let context = Arc::new(
        (*context).clone().with_message_id("batch-turn").with_tool_call_id("batch-images"),
    );
    let tools = registry(&fixture, &context);
    let input = json!({
        "operation": "image_generate",
        "model_id": format!("shiju/{}", fixture.model.model_id),
        "text": "draw two variations",
        "count": 2,
    });
    let call = execute_tool_from_registry(&tools, MEDIA_SUBMIT_TOOL_ID, input, context.clone())
        .await
        .unwrap();
    let jobs: Vec<MediaJob> =
        serde_json::from_value(call.result.model_result["jobs"].clone()).unwrap();
    assert_eq!(jobs.len(), 2);
    assert_ne!(jobs[0].id, jobs[1].id);
    assert_eq!(
        call.result.render_hint.unwrap().metadata["media_jobs"].as_array().unwrap().len(),
        2
    );

    let ids: Vec<_> = jobs.iter().map(|job| job.id).collect();
    let input = json!({"job_ids": ids, "wait_seconds": 10});
    let status =
        execute_tool_from_registry(&tools, MEDIA_STATUS_TOOL_ID, input, context).await.unwrap();
    let jobs: Vec<MediaJob> =
        serde_json::from_value(status.result.model_result["jobs"].clone()).unwrap();
    assert_eq!(jobs.iter().map(|job| job.id).collect::<Vec<_>>(), ids);
    assert!(jobs.iter().all(
        |job| matches!(&job.state, MediaJobState::Succeeded { result } if result.assets.len() == 1)
    ));
    assert_eq!(fixture.image_posts(), 2);
}
