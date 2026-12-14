use super::*;
use async_trait::async_trait;
use serde_json::json;
use vw_api_tools::PermissionRequestDto;

struct DummyTool;

#[cfg_attr(target_arch = "wasm32", async_trait(?Send))]
#[cfg_attr(not(target_arch = "wasm32"), async_trait)]
impl Tool for DummyTool {
    fn name(&self) -> &str {
        "dummy_tool"
    }

    fn description(&self) -> &str {
        "A deterministic test tool"
    }

    fn parameters_schema(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "value": { "type": "string" }
            }
        })
    }

    async fn execute(&self, args: serde_json::Value) -> anyhow::Result<ToolResult> {
        Ok(ToolResult {
            success: true,
            output: args
                .get("value")
                .and_then(serde_json::Value::as_str)
                .unwrap_or_default()
                .to_string(),
            error: None,
        })
    }
}

#[test]
fn spec_uses_tool_metadata_and_schema() {
    let tool = DummyTool;
    let spec = tool.spec();

    assert_eq!(spec.name, "dummy_tool");
    assert_eq!(spec.description, "A deterministic test tool");
    assert_eq!(spec.parameters["type"], "object");
    assert_eq!(spec.parameters["properties"]["value"]["type"], "string");
}

#[tokio::test]
async fn execute_returns_expected_output() {
    let tool = DummyTool;
    let result = tool.execute(serde_json::json!({ "value": "hello-tool" })).await.unwrap();

    assert!(result.success);
    assert_eq!(result.output, "hello-tool");
    assert!(result.error.is_none());
}

#[test]
fn tool_result_serialization_roundtrip() {
    let result = ToolResult { success: false, output: String::new(), error: Some("boom".into()) };

    let json = serde_json::to_string(&result).unwrap();
    let parsed: ToolResult = serde_json::from_str(&json).unwrap();

    assert!(!parsed.success);
    assert_eq!(parsed.error.as_deref(), Some("boom"));
}

#[test]
fn tool_v2_dto_conversion_uses_structured_fields() {
    let tool = DummyTool;
    let spec = tool.spec();
    let dto = spec.to_dto();

    assert_eq!(dto.id.0, "dummy_tool");
    assert_eq!(dto.display_name, "dummy_tool");
    assert_eq!(dto.input_schema["properties"]["value"]["type"], "string");

    let result = ToolCallResult::from_legacy_result(ToolResult {
        success: true,
        output: "hello-dto".to_string(),
        error: None,
    });
    let dto = result.to_dto_with_meta(Some("dummy_tool"), Some("call-1"));

    assert_eq!(dto.tool_id.as_ref().map(|id| id.0.as_str()), Some("dummy_tool"));
    assert_eq!(dto.tool_use_id.as_deref(), Some("call-1"));
    assert_eq!(dto.success, Some(true));
    assert_eq!(dto.model_result, json!("hello-dto"));
}

#[test]
fn tool_result_dto_preserves_permission_request() {
    let mut result = ToolCallResult::from_legacy_result(ToolResult {
        success: false,
        output: String::new(),
        error: Some("Approval required".to_string()),
    });
    result.permission_request = Some(PermissionRequestDto {
        reason: "Approval required for file write".to_string(),
        warning: Some("High-risk path".to_string()),
        updated_input: Some(json!({"path": "src/main.rs"})),
    });

    let dto = result.to_dto_with_meta(Some("file_write"), Some("call-2"));

    let permission_request = dto.permission_request.expect("permission request should exist");
    assert_eq!(permission_request.reason, "Approval required for file write");
    assert_eq!(permission_request.warning.as_deref(), Some("High-risk path"));
    assert_eq!(permission_request.updated_input, Some(json!({"path": "src/main.rs"})));
}

use std::path::Path;
use std::sync::{Arc, Mutex};

fn delta_scope(root: &Path, id: &str) -> (FileDeltaScope, Arc<Mutex<Vec<CommittedFileDelta>>>) {
    let events = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&events);
    let scope = FileDeltaScope::new(root, id, move |event| sink.lock().unwrap().push(event));
    (scope, events)
}

#[tokio::test]
async fn committed_file_delta_stays_local_and_ordered() {
    use FileState::*;
    let root = std::env::temp_dir().canonicalize().unwrap();
    let (scope, events) = delta_scope(&root, "call-1");
    let (nested, inner) = delta_scope(&root, "call-2");
    let path = Path::new("local-only.txt");
    let result = scope
        .scope(async {
            record_committed_file_delta(path, Missing, None, Text(String::new()));
            tokio::task::yield_now().await;
            nested.sync_scope(record_incomplete_file_delta);
            record_committed_file_delta(
                &root.join(path),
                Text(String::new()),
                Some((Path::new("moved.txt"), Text("overwritten".into()))),
                Text("private-body".into()),
            );
            DummyTool.call(json!({"value":"ok"})).await.unwrap()
        })
        .await;
    record_incomplete_file_delta();
    let records = events.lock().unwrap();
    assert_eq!(records.len(), 2);
    assert_eq!(records[0].root, root);
    assert_eq!(records[0].call_id, "call-1");
    assert!(records[0].sequence < records[1].sequence);
    let first = records[0].change.as_ref().unwrap();
    assert_eq!(first.before, Missing);
    assert_eq!(first.after, Text(String::new()));
    let moved = records[1].change.as_ref().unwrap();
    assert_eq!(moved.old_path, path);
    assert_eq!(moved.new_path, Path::new("moved.txt"));
    assert_eq!(moved.before, first.after);
    assert_eq!(moved.overwritten, Some(Text("overwritten".into())));
    assert_eq!(moved.after, Text("private-body".into()));
    assert_eq!(inner.lock().unwrap()[0].call_id, "call-2");
    assert_eq!(result.model_text(), "ok");
    for output in [
        serde_json::to_string(&result).unwrap(),
        serde_json::to_string(&result.to_dto()).unwrap(),
        format!("{result:?} {records:?} {moved:?} {:?}", moved.after),
    ] {
        for private in ["private-body", "local-only.txt", "moved.txt", "overwritten"] {
            assert!(!output.contains(private));
        }
    }
}

#[test]
fn committed_file_delta_rejects_unsafe_or_unknown_snapshots() {
    use FileState::*;
    let root = std::env::temp_dir().canonicalize().unwrap();
    let (scope, events) = delta_scope(&root, "call");
    scope.sync_scope(|| {
        let path = Path::new("safe.txt");
        for bad in [
            Path::new("../escape"),
            Path::new(".ENV.local"),
            Path::new(".ssh/key"),
            Path::new("secret.pem"),
            root.parent().unwrap(),
        ] {
            record_committed_file_delta(bad, Missing, None, Text("private".into()));
        }
        record_committed_file_delta(path, Unknown, None, Text("private".into()));
        record_committed_file_delta(
            path,
            Text("private".into()),
            Some((Path::new(".env"), Missing)),
            Text("new".into()),
        );
        record_committed_file_delta(
            path,
            Missing,
            None,
            Text("x".repeat(MAX_FILE_DELTA_BYTES + 1)),
        );
    });
    let records = events.lock().unwrap();
    assert_eq!(records.len(), 8);
    assert!(records.iter().all(|record| record.change.is_none()));
}

#[cfg(unix)]
#[test]
fn committed_file_delta_keeps_committed_prefix_and_rejects_symlink_escape() {
    use FileState::*;
    use std::fs;
    let root = std::env::temp_dir().join(format!("tool-types-delta-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let (scope, events) = delta_scope(&root, "partial");
    let path = root.join("created.txt");
    let link = root.join("outside");
    std::os::unix::fs::symlink(root.parent().unwrap(), &link).unwrap();
    let result = scope.sync_scope(|| -> std::io::Result<()> {
        fs::write(&path, "saved")?;
        record_committed_file_delta(&path, Missing, None, Text("saved".into()));
        record_committed_file_delta(&link.join("escape"), Missing, None, Text("private".into()));
        fs::File::create_new(&path)?;
        Ok(())
    });
    fs::remove_file(&link).unwrap();
    fs::remove_file(&path).unwrap();
    fs::remove_dir(&root).unwrap();
    assert_eq!(result.unwrap_err().kind(), std::io::ErrorKind::AlreadyExists);
    let records = events.lock().unwrap();
    assert_eq!(records.len(), 2);
    assert_eq!(records[0].change.as_ref().unwrap().after, Text("saved".into()));
    assert!(records[1].change.is_none());
}
