use super::*;
use vw_api_external_session::{
    ExternalSessionId, ExternalSessionIdentity, SessionCapabilities, SessionSource,
};
use vw_api_transport::ProjectId;

fn scope() -> ProjectScope {
    ProjectScope::for_default_tenant(ProjectId::from("proj")).expect("valid project scope")
}

fn meta(
    id: &str,
    provider: SessionProvider,
    title: Option<&str>,
    summary: Option<&str>,
    project_dir: Option<&str>,
    source_path: Option<&str>,
    last_active_at: i64,
) -> SessionMeta {
    SessionMeta {
        identity: ExternalSessionIdentity {
            scope: scope(),
            target_host: "local".into(),
            instance_id: "default".into(),
            provider,
            session_id: ExternalSessionId(id.into()),
            source: SessionSource::File { relative_path: format!("{id}.jsonl") },
        },
        capabilities: SessionCapabilities {
            read: true,
            delete: false,
            resume: false,
            export_markdown: true,
        },
        title: title.map(str::to_owned),
        summary: summary.map(str::to_owned),
        project_dir: project_dir.map(str::to_owned),
        created_at: Some(last_active_at),
        last_active_at: Some(last_active_at),
        source_path: source_path.map(str::to_owned),
    }
}

fn query(search: &str, page_size: usize) -> CatalogQuery {
    CatalogQuery {
        provider: None,
        target_host: Some("local".into()),
        instance_id: Some("default".into()),
        project_dir: None,
        search: search.into(),
        page_size,
    }
}

#[test]
fn catalog_page_matches_keywords_case_insensitively_across_fields_without_cross_boundary_hits() {
    let sessions = vec![
        meta(
            "Sess-Alpha",
            SessionProvider::Claude,
            Some("Refactor Gateway HTTP"),
            Some("Eliminate O(N^2) Bottleneck"),
            Some("/Users/Dev/ShiJu"),
            Some("/logs/Alpha_Run.jsonl"),
            300,
        ),
        meta(
            "Sess-Beta",
            SessionProvider::Codex,
            Some("Foo"),
            Some("Bar"),
            Some("/Users/Dev/Other"),
            Some("/logs/beta.jsonl"),
            200,
        ),
        meta(
            "Sess-Gamma",
            SessionProvider::Claude,
            Some("性能优化记录"),
            Some("Unicode Über Case"),
            Some("/Users/Dev/ShiJu"),
            Some("/logs/gamma.jsonl"),
            100,
        ),
    ];

    let mut catalog = Catalog::from_batches(scope(), [Ok(sessions)]).expect("build catalog");

    let multi_word = catalog
        .page(&scope(), &query("GATEWAY shiju alpha_run", 10), None)
        .expect("multi-word case-insensitive query");
    assert_eq!(multi_word.total, 1);
    assert_eq!(multi_word.sessions[0].identity.session_id.0, "Sess-Alpha");

    let unicode = catalog
        .page(&scope(), &query("性能优化 ÜBER", 10), None)
        .expect("unicode case-insensitive query");
    assert_eq!(unicode.total, 1);
    assert_eq!(unicode.sessions[0].identity.session_id.0, "Sess-Gamma");

    let cross_boundary =
        catalog.page(&scope(), &query("foobar", 10), None).expect("cross-field boundary query");
    assert_eq!(
        cross_boundary.total, 0,
        "precomputed search text must not match words spanning across separate fields"
    );

    let first_page = catalog.page(&scope(), &query("", 2), None).expect("first page");
    assert_eq!(first_page.total, 3);
    assert_eq!(first_page.sessions.len(), 2);
    assert_eq!(first_page.sessions[0].identity.session_id.0, "Sess-Alpha");
    assert_eq!(first_page.sessions[1].identity.session_id.0, "Sess-Beta");
    let cursor = first_page.next_cursor.as_deref().expect("next cursor");

    let second_page = catalog.page(&scope(), &query("", 2), Some(cursor)).expect("second page");
    assert_eq!(second_page.total, 3);
    assert_eq!(second_page.sessions.len(), 1);
    assert_eq!(second_page.sessions[0].identity.session_id.0, "Sess-Gamma");
    assert!(second_page.next_cursor.is_none());
}
