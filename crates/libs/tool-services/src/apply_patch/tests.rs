use super::super::*;
use crate::app::agent::security::{AutonomyLevel, SecurityPolicy};
use crate::app::agent::tools::context::scope_tool_use_context;
use crate::app::agent::tools::{FileSnapshot, ToolUseContext};
use serde_json::json;
use tempfile::TempDir;
use vw_api_tools::ToolResultContentDto;

fn test_security(workspace: std::path::PathBuf) -> Arc<SecurityPolicy> {
    Arc::new(SecurityPolicy {
        autonomy: AutonomyLevel::Supervised,
        workspace_dir: workspace,
        ..SecurityPolicy::default()
    })
}

#[test]
fn schema_is_object() {
    let s = ApplyPatchTool::schema();

    assert!(s.is_object());
    assert_eq!(s["type"], "object");

    assert!(s["properties"].is_object());

    assert!(s["properties"]["patchText"].is_object());
}

#[test]
fn tool_metadata_and_failure_results_are_stable() {
    let dir = TempDir::new().unwrap();
    let tool = ApplyPatchTool::new(test_security(dir.path().to_path_buf()));

    assert_eq!(tool.name(), "apply_patch");
    assert!(tool.description().contains("apply_patch"));
    assert_eq!(tool.parameters_schema(), ApplyPatchTool::schema());

    let failure = ApplyPatchTool::failure("blocked");
    assert!(!failure.success);
    assert_eq!(failure.output, "blocked");
    assert_eq!(failure.error.as_deref(), Some("blocked"));
}

#[tokio::test]
async fn apply_patch_rejects_invalid_empty_and_noop_inputs() {
    let dir = TempDir::new().unwrap();
    let tool = ApplyPatchTool::new(test_security(dir.path().to_path_buf()));

    let missing = tool.call(json!({})).await.unwrap_err();
    assert!(missing.to_string().contains("Missing or invalid 'patchText' parameter"));

    let wrong_type = tool.call(json!({"patchText": 7})).await.unwrap_err();
    assert!(wrong_type.to_string().contains("Missing or invalid 'patchText' parameter"));

    let empty = tool.call(json!({"patchText": "   "})).await.unwrap();
    assert!(!empty.is_success());
    assert!(empty.error_text().unwrap_or_default().contains("Missing patchText"));

    let noop = tool.call(json!({"patchText": "*** Begin Patch\n*** End Patch"})).await.unwrap();
    assert!(!noop.is_success());
    assert!(noop.error_text().unwrap_or_default().contains("empty patch"));
}

#[tokio::test]
async fn apply_patch_move_updates_destination_and_removes_source() {
    let dir = TempDir::new().unwrap();
    tokio::fs::write(dir.path().join("source.txt"), "old\n").await.unwrap();
    let tool = ApplyPatchTool::new(test_security(dir.path().to_path_buf()));

    let result = tool
        .call(json!({
            "patchText": "*** Begin Patch\n*** Update File: source.txt\n*** Move to: nested/target.txt\n@@\n-old\n+new\n*** End Patch"
        }))
        .await
        .unwrap();

    assert!(result.is_success(), "error: {:?}", result.error_text());
    assert_eq!(result.data["files"][0]["operation"], json!("move"));
    assert_eq!(result.data["files"][0]["from_path"], json!("source.txt"));
    assert_eq!(result.data["files"][0]["file"]["path"], json!("nested/target.txt"));
    assert!(!dir.path().join("source.txt").exists());
    assert_eq!(
        tokio::fs::read_to_string(dir.path().join("nested/target.txt")).await.unwrap(),
        "new\n"
    );
}

#[tokio::test]
async fn apply_patch_add_file_succeeds() {
    let dir = std::env::temp_dir().join("vibewindow_test_tools_apply_patch_add");
    let _ = tokio::fs::remove_dir_all(&dir).await;
    tokio::fs::create_dir_all(&dir).await.unwrap();
    let tool = ApplyPatchTool::new(test_security(dir.clone()));

    let result = tool
        .call(json!({
            "patchText": "*** Begin Patch\n*** Add File: a.txt\n+hello\n*** End Patch"
        }))
        .await
        .unwrap();

    assert!(result.is_success(), "error: {:?}", result.error_text());
    assert_eq!(result.data["kind"], json!("apply_patch"));
    assert_eq!(result.data["files"][0]["operation"], json!("add"));
    assert_eq!(result.data["files"][0]["file"]["path"], json!("a.txt"));
    assert_eq!(
        result.render_hint.as_ref().and_then(|hint| hint.kind.as_deref()),
        Some("apply_patch")
    );
    assert!(matches!(
        result.content_blocks.first(),
        Some(ToolResultContentDto::StructuredPatch { hunks }) if !hunks.is_empty()
    ));

    let content = tokio::fs::read_to_string(dir.join("a.txt")).await.unwrap();
    assert_eq!(content, "hello\n");

    let _ = tokio::fs::remove_dir_all(&dir).await;
}

#[tokio::test]
async fn apply_patch_output_contains_changes_metadata() {
    let dir = std::env::temp_dir().join("vibewindow_test_tools_apply_patch_changes");
    let _ = tokio::fs::remove_dir_all(&dir).await;
    tokio::fs::create_dir_all(&dir).await.unwrap();
    tokio::fs::write(dir.join("a.txt"), "old\n").await.unwrap();

    let tool = ApplyPatchTool::new(test_security(dir.clone()));
    let result = tool
        .call(json!({
            "patchText": "*** Begin Patch\n*** Update File: a.txt\n@@\n-old\n+new\n*** End Patch"
        }))
        .await
        .unwrap();

    assert!(result.is_success(), "error: {:?}", result.error_text());
    assert_eq!(result.data["kind"], json!("apply_patch"));
    assert_eq!(result.data["files"][0]["operation"], json!("update"));
    assert_eq!(result.data["files"][0]["additions"], json!(1));
    assert_eq!(result.data["files"][0]["deletions"], json!(1));
    assert!(matches!(
        result.content_blocks.first(),
        Some(ToolResultContentDto::StructuredPatch { hunks }) if !hunks.is_empty()
    ));

    let _ = tokio::fs::remove_dir_all(&dir).await;
}

#[tokio::test]
async fn apply_patch_reports_partial_read_state_when_context_present() {
    let dir = std::env::temp_dir().join("vibewindow_test_tools_apply_patch_read_state");
    let _ = tokio::fs::remove_dir_all(&dir).await;
    tokio::fs::create_dir_all(&dir).await.unwrap();
    tokio::fs::write(dir.join("a.txt"), "old\nsecond\n").await.unwrap();

    let tool = ApplyPatchTool::new(test_security(dir.clone()));
    let context = Arc::new(ToolUseContext::new(
        "apply-patch-read-state",
        Some(dir.to_string_lossy().to_string()),
    ));
    {
        let read_state = context.read_state_handle();
        read_state.lock().unwrap_or_else(|error| error.into_inner()).note_read(
            Some(dir.as_path()),
            "a.txt",
            8,
            true,
            Some(1),
            Some(1),
            Some(FileSnapshot::from_text("old\nsecond\n")),
        );
    }

    let result = scope_tool_use_context(
        context.clone(),
        tool.call(json!({
            "patchText": "*** Begin Patch\n*** Update File: a.txt\n@@\n-old\n+new\n*** End Patch"
        })),
    )
    .await
    .unwrap();

    assert!(result.is_success(), "error: {:?}", result.error_text());
    assert_eq!(result.data["files"][0]["read_state"]["status"], json!("partial"));
    assert_eq!(result.data["files"][0]["read_state"]["offset"], json!(1));

    let mut snapshot = context.read_state_snapshot();
    let entry = snapshot.get(Some(dir.as_path()), "a.txt").expect("read state missing");
    assert_eq!(entry.snapshot, Some(FileSnapshot::from_text("new\nsecond\n")));

    let _ = tokio::fs::remove_dir_all(&dir).await;
}

#[tokio::test]
async fn apply_patch_invalidates_read_state_for_deleted_file() {
    let dir = std::env::temp_dir().join("vibewindow_test_tools_apply_patch_delete_state");
    let _ = tokio::fs::remove_dir_all(&dir).await;
    tokio::fs::create_dir_all(&dir).await.unwrap();
    tokio::fs::write(dir.join("a.txt"), "old\n").await.unwrap();

    let tool = ApplyPatchTool::new(test_security(dir.clone()));
    let context = Arc::new(ToolUseContext::new(
        "apply-patch-delete-state",
        Some(dir.to_string_lossy().to_string()),
    ));
    {
        let read_state = context.read_state_handle();
        read_state.lock().unwrap_or_else(|error| error.into_inner()).note_read(
            Some(dir.as_path()),
            "a.txt",
            4,
            false,
            None,
            None,
            Some(FileSnapshot::from_text("old\n")),
        );
    }

    let result = scope_tool_use_context(
        context.clone(),
        tool.call(json!({
            "patchText": "*** Begin Patch\n*** Delete File: a.txt\n*** End Patch"
        })),
    )
    .await
    .unwrap();

    assert!(result.is_success(), "error: {:?}", result.error_text());
    assert_eq!(result.data["files"][0]["operation"], json!("delete"));

    let mut snapshot = context.read_state_snapshot();
    assert!(snapshot.get(Some(dir.as_path()), "a.txt").is_none());

    let _ = tokio::fs::remove_dir_all(&dir).await;
}

#[tokio::test]
async fn patch_committed_delta_rejected_then_move_overwrite() {
    use tool_types::{FileDeltaScope, FileState};

    let dir = TempDir::new().unwrap();
    std::fs::write(dir.path().join("a.txt"), "old\n").unwrap();
    std::fs::write(dir.path().join("b.txt"), "existing\n").unwrap();
    let tool = ApplyPatchTool::new(test_security(dir.path().to_owned()));
    let (tx, rx) = std::sync::mpsc::channel();
    FileDeltaScope::new(dir.path(), "patch", move |delta| tx.send(delta).unwrap())
        .scope(async {
            let rejected = tool.call(json!({
                "patchText": "*** Begin Patch\n*** Add File: skipped.txt\n+skip\n*** Delete File: missing.txt\n*** End Patch"
            })).await.unwrap();
            assert!(!rejected.is_success());
            assert!(!dir.path().join("skipped.txt").exists());
            assert!(rx.try_recv().is_err());

            let result = tool.call(json!({
                "patchText": "*** Begin Patch\n*** Update File: a.txt\n*** Move to: b.txt\n@@\n-old\n+new\n*** End Patch"
            })).await.unwrap();
            assert!(result.is_success());
            assert!(!result.data.to_string().contains("existing"));
        })
        .await;
    let change = rx.try_recv().unwrap().change.unwrap();
    assert_eq!(change.old_path, std::path::Path::new("a.txt"));
    assert_eq!(change.new_path, std::path::Path::new("b.txt"));
    assert_eq!(change.before, FileState::Text("old\n".into()));
    assert_eq!(change.overwritten, Some(FileState::Text("existing\n".into())));
    assert_eq!(change.after, FileState::Text("new\n".into()));
    assert!(rx.try_recv().is_err());
}
