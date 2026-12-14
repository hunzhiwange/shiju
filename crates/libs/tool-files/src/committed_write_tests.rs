use crate::{file_edit::FileEditTool, file_write::FileWriteTool, host_migration_34_tests::Host};
use agent_security::{AutonomyLevel, SecurityPolicy};
use serde_json::json;
use std::{
    path::Path,
    sync::{Arc, mpsc},
};
use tool_context::context::{ToolUseContext, scope_tool_use_context};
use tool_types::{CommittedFileDelta, FileDeltaScope, FileState, Tool};

fn security(root: &Path) -> Arc<SecurityPolicy> {
    Arc::new(SecurityPolicy {
        autonomy: AutonomyLevel::Supervised,
        workspace_dir: root.to_owned(),
        allowed_roots: vec![root.to_owned()],
        ..SecurityPolicy::default()
    })
}

async fn capture(root: &Path, body: impl Future<Output = ()>) -> Vec<CommittedFileDelta> {
    let (sender, receiver) = mpsc::channel();
    let scope = FileDeltaScope::new(root, "direct", move |delta| sender.send(delta).unwrap());
    let context = ToolUseContext::<Host>::new("test", Some(root.display().to_string()));
    scope.scope(scope_tool_use_context(Arc::new(context), body)).await;
    receiver.try_iter().collect()
}

#[tokio::test]
async fn direct_committed_delta_tracks_empty_create_overwrite_and_repeated_edits() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let write = FileWriteTool::<Host>::new(security(&root));
    let edit = FileEditTool::<Host>::new(security(&root));
    let path = "说明.txt";
    let deltas = capture(&root, async {
        for content in ["", "", "甲\n"] {
            let result = write.execute(json!({"path":path,"content":content})).await.unwrap();
            assert!(result.success, "{:?}", result.error);
        }
        for (old, new) in [("甲", "乙"), ("乙", "丙")] {
            let result =
                edit.call(json!({"path":path,"old_string":old,"new_string":new})).await.unwrap();
            assert_eq!(result.data["kind"], "update");
        }
        let result =
            edit.execute(json!({"path":path,"old_string":"丙","new_string":"丙"})).await.unwrap();
        assert!(result.success);
    })
    .await;

    assert_eq!(std::fs::read_to_string(root.join(path)).unwrap(), "丙\n");
    assert!(!root.join(".git").exists());
    assert_eq!(deltas.len(), 4);
    assert!(deltas.windows(2).all(|pair| pair[0].sequence < pair[1].sequence));
    let mut before = FileState::Missing;
    for (delta, text) in deltas.into_iter().zip(["", "甲\n", "乙\n", "丙\n"]) {
        assert_eq!(delta.root, root);
        let change = delta.change.unwrap();
        assert_eq!(change.old_path, Path::new(path));
        assert_eq!(change.new_path, change.old_path);
        assert!(change.overwritten.is_none());
        assert_eq!(change.before, before);
        before = FileState::Text(text.into());
        assert_eq!(change.after, before);
    }
}

#[tokio::test]
async fn direct_committed_delta_rejects_unread_and_concurrently_modified_files() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let write = FileWriteTool::<Host>::new(security(&root));
    let edit = FileEditTool::<Host>::new(security(&root));
    let path = "shared.txt";
    let target = root.join(path);
    let overwrite = json!({"path":path,"content":"replacement"});
    let replace = json!({"path":path,"old_string":"external","new_string":"replacement"});
    std::fs::write(&target, "external").unwrap();
    let rejected = capture(&root, async {
        for result in [
            write.execute(overwrite.clone()).await.unwrap(),
            edit.execute(replace.clone()).await.unwrap(),
        ] {
            assert!(!result.success);
            assert!(result.error.unwrap().contains("without a prior file_read"));
        }
    })
    .await;
    assert!(rejected.is_empty());
    std::fs::remove_file(&target).unwrap();
    let deltas = capture(&root, async {
        assert!(write.execute(json!({"path":path,"content":"initial"})).await.unwrap().success);
        std::fs::write(&target, "external").unwrap();
        for result in
            [write.execute(overwrite).await.unwrap(), edit.execute(replace).await.unwrap()]
        {
            assert!(!result.success);
            assert!(result.error.unwrap().contains("file changed"));
        }
    })
    .await;
    assert_eq!(deltas.len(), 1);
    assert_eq!(deltas[0].change.as_ref().unwrap().after, FileState::Text("initial".into()));
    assert_eq!(std::fs::read_to_string(target).unwrap(), "external");
}

#[tokio::test]
async fn direct_committed_delta_rejects_target_existence_races_at_open() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let path = root.join("race.txt");
    let deltas = capture(&root, async {
        std::fs::write(&path, "external").unwrap();
        assert!(crate::commit_direct_write(&path, None, "new".into()).await.is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "external");
        std::fs::remove_file(&path).unwrap();
        assert!(
            crate::commit_direct_write(&path, Some("external".into()), "new".into()).await.is_err()
        );
        assert!(!path.exists());
    })
    .await;
    assert!(deltas.is_empty());
}
