use super::*;
use gateway_desktop_settings::{
    memos::{Body, Notebook},
    stickies::{Board, Folder, Paper},
};

fn fixture(call: &str) -> (tempfile::TempDir, Scope) {
    let dir = tempfile::tempdir().unwrap();
    let db = GlobalDatabase::new(dir.path().join("store.sqlite")).unwrap();
    let store = GatewaySettingsStore::new(db).unwrap();
    let tenant = TenantScope::with_company_and_user("platform", "company", "alice").unwrap();
    let scope = Scope {
        store,
        tenant,
        receipt: dir.path().join("receipts").join(call),
    };
    (dir, scope)
}

fn with_call(scope: &Scope, call: &str) -> Scope {
    Scope {
        store: scope.store.clone(),
        tenant: scope.tenant.clone(),
        receipt: scope.receipt.parent().unwrap().join(call),
    }
}

async fn run(scope: &Scope, kind: NoteCreateKind, args: Value) -> ToolResult {
    let scope = scope.clone();
    let tool = NoteCreateTool { kind, resolve: Arc::new(move || Ok(scope.clone())) };
    assert!(!tool.is_read_only());
    assert!(!tool.to_audit_input(&args).to_string().contains("secret content"));
    tool.execute(args).await.unwrap()
}

#[tokio::test]
async fn memo_create_persists_text_memo_with_normalized_title_and_replay_idempotency() {
    let (_dir, scope) = fixture("call-1");
    let args = json!({
        "title": "  会议纪要\n第二行  ",
        "text": "secret content\n- 第一项"
    });
    let first = run(&scope, NoteCreateKind::Memo, args.clone()).await;
    assert!(first.success, "{:?}", first.error);
    let replay = run(&scope, NoteCreateKind::Memo, args).await;
    assert_eq!(replay.output, first.output);

    let mismatched =
        run(&scope, NoteCreateKind::Memo, json!({"text": "different payload"})).await;
    assert!(!mismatched.success);

    let second_scope = with_call(&scope, "call-2");
    let second = run(&second_scope, NoteCreateKind::Memo, json!({"text": "无标题备忘"})).await;
    assert!(second.success, "{:?}", second.error);

    let raw = scope
        .store
        .get(&scope.tenant, MEMOS_NAMESPACE, scope.tenant.user_id().as_ref())
        .unwrap()
        .unwrap();
    let book: Notebook = serde_json::from_str(&raw).unwrap();
    assert_eq!(book.revision, 2);
    assert_eq!(book.notes.len(), 2);
    assert_eq!(book.notes[0].title, "");
    assert_eq!(book.notes[0].body, Body::Text("无标题备忘".into()));
    assert_eq!(book.notes[1].title, "会议纪要 第二行");
    assert_eq!(book.notes[1].body, Body::Text("secret content\n- 第一项".into()));

    let other_user = TenantScope::with_company_and_user("platform", "company", "bob").unwrap();
    assert!(
        scope
            .store
            .get(&other_user, MEMOS_NAMESPACE, other_user.user_id().as_ref())
            .unwrap()
            .is_none()
    );
}

#[tokio::test]
async fn sticky_create_cycles_paper_and_rejects_invalid_inputs() {
    let (_dir, scope) = fixture("sticky-1");
    for bad in [
        json!({}),
        json!({"text": "   "}),
        json!({"title": "not allowed", "text": "body"}),
    ] {
        let res = run(&scope, NoteCreateKind::Sticky, bad).await;
        assert!(!res.success);
        assert!(!scope.receipt.exists());
    }

    let first = run(&scope, NoteCreateKind::Sticky, json!({"text": "secret content 1"})).await;
    assert!(first.success, "{:?}", first.error);
    let second = run(
        &with_call(&scope, "sticky-2"),
        NoteCreateKind::Sticky,
        json!({"text": "便签二"}),
    )
    .await;
    assert!(second.success, "{:?}", second.error);

    let raw = scope
        .store
        .get(&scope.tenant, STICKIES_NAMESPACE, scope.tenant.user_id().as_ref())
        .unwrap()
        .unwrap();
    let board: Board = serde_json::from_str(&raw).unwrap();
    assert_eq!(board.revision, 2);
    assert_eq!(board.notes.len(), 2);
    assert_eq!(board.notes[0].text, "便签二");
    assert_eq!(board.notes[0].paper, Paper::cycle(1));
    assert_eq!(board.notes[0].folder, Folder::Board);
    assert_eq!(board.notes[1].text, "secret content 1");
    assert_eq!(board.notes[1].paper, Paper::cycle(0));
}
