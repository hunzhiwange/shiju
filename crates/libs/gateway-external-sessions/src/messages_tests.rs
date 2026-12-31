use super::*;

struct TestDir(PathBuf);

impl TestDir {
    fn new(prefix: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("{prefix}-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).expect("create test temp dir");
        let canonical = std::fs::canonicalize(&dir).expect("canonicalize test temp dir");
        Self(canonical)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TestDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn test_scope() -> vw_api_transport::ProjectScope {
    vw_api_transport::ProjectScope::new(
        TenantScope::default(),
        vw_api_transport::local_project_id(),
    )
    .expect("valid local project scope")
}

fn claude_identity(session_id: &str, relative_path: &str) -> ExternalSessionIdentity {
    ExternalSessionIdentity {
        scope: test_scope(),
        target_host: "local".into(),
        instance_id: "default".into(),
        provider: SessionProvider::Claude,
        session_id: ExternalSessionId(session_id.into()),
        source: SessionSource::File { relative_path: relative_path.into() },
    }
}

#[test]
fn resolve_direct_session_reads_single_claude_file_without_scanning_siblings() {
    let dir = TestDir::new("shiju-ext-msg-direct");
    let root = dir.path().join("claude");
    let home = dir.path().join("home");
    std::fs::create_dir_all(root.join("projects/demo")).expect("create projects dir");
    std::fs::create_dir_all(&home).expect("create home dir");

    let session_file = root.join("projects/demo/session-direct.jsonl");
    std::fs::write(
        &session_file,
        concat!(
            r#"{"type":"user","sessionId":"session-direct","cwd":"/workspace/demo","timestamp":"2026-01-01T00:00:00Z","message":{"role":"user","content":"hello direct"}}"#,
            "\n"
        ),
    )
    .expect("write claude session");

    // Sibling file with invalid content that should not affect single-file direct resolution.
    std::fs::write(root.join("projects/demo/broken-sibling.jsonl"), "{not valid json\n")
        .expect("write sibling");

    let id = claude_identity("session-direct", "projects/demo/session-direct.jsonl");
    let (meta, resolved_root, target) =
        resolve_direct_session_for_instance(&root, &home, &id).expect("direct resolve");

    assert_eq!(meta.identity, id);
    assert_eq!(meta.project_dir.as_deref(), Some("/workspace/demo"));
    assert_eq!(resolved_root, root);
    assert_eq!(target, session_file);

    let mut registry = SourceRegistry::new(
        id.scope.clone(),
        id.target_host.clone(),
        id.instance_id.clone(),
        id.provider,
        vec![resolved_root],
    )
    .expect("registry");
    registry.register(&meta, target).expect("register direct source");
    let source = registry.resolve(&id).expect("resolve registered source");
    assert_eq!(source.path(), session_file);
}

#[test]
fn resolve_direct_session_rejects_traversal_non_session_files_and_symlinks() {
    let dir = TestDir::new("shiju-ext-msg-sec");
    let root = dir.path().join("claude");
    let outside = dir.path().join("outside");
    let home = dir.path().join("home");
    std::fs::create_dir_all(root.join("projects/demo")).expect("create projects dir");
    std::fs::create_dir_all(&outside).expect("create outside dir");
    std::fs::create_dir_all(&home).expect("create home dir");
    std::fs::write(root.join("settings.json"), r#"{"secret":"token"}"#).expect("write settings");
    std::fs::write(
        outside.join("secret.jsonl"),
        r#"{"type":"user","sessionId":"secret","message":{"role":"user","content":"secret"}}"#,
    )
    .expect("write outside secret");
    std::fs::write(
        root.join("projects/demo/real.jsonl"),
        r#"{"type":"user","sessionId":"real-id","message":{"role":"user","content":"hi"}}"#,
    )
    .expect("write real session");

    // 1. Path traversal must be rejected as InvalidInput (400).
    let traversal = claude_identity("secret", "../outside/secret.jsonl");
    let (status, body) = resolve_direct_session_for_instance(&root, &home, &traversal)
        .expect_err("traversal must fail");
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body.0.code, ExternalSessionErrorCode::InvalidInput);

    // 2. Arbitrary non-session file inside instance root must be rejected as Forbidden (403).
    let non_session = claude_identity("settings", "settings.json");
    let (status, body) = resolve_direct_session_for_instance(&root, &home, &non_session)
        .expect_err("non-session file must fail");
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(body.0.code, ExternalSessionErrorCode::Forbidden);

    // 3. Mismatched session_id against file content must return NotFound (404).
    let wrong_id = claude_identity("other-id", "projects/demo/real.jsonl");
    let (status, body) = resolve_direct_session_for_instance(&root, &home, &wrong_id)
        .expect_err("mismatched session id must fail");
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(body.0.code, ExternalSessionErrorCode::NotFound);

    // 4. Missing file must return NotFound (404).
    let missing = claude_identity("missing", "projects/demo/missing.jsonl");
    let (status, body) = resolve_direct_session_for_instance(&root, &home, &missing)
        .expect_err("missing session must fail");
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(body.0.code, ExternalSessionErrorCode::NotFound);

    // 5. Symlink escape inside projects/ must be rejected as Forbidden (403).
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(
            outside.join("secret.jsonl"),
            root.join("projects/demo/escape.jsonl"),
        )
        .expect("create symlink");
        let symlinked = claude_identity("secret", "projects/demo/escape.jsonl");
        let (status, body) = resolve_direct_session_for_instance(&root, &home, &symlinked)
            .expect_err("symlink escape must fail");
        assert_eq!(status, StatusCode::FORBIDDEN);
        assert_eq!(body.0.code, ExternalSessionErrorCode::Forbidden);
    }
}
