use super::*;

#[test]
fn jump_click_handles_quoted_and_plain_paths_but_leaves_code_symbols_to_lsp() {
    for (line, hit, plain, expected) in [
        (r#"{"schema": "../协议/Data 接口.json"}"#, "接口", false, Some("../协议/Data 接口.json")),
        ("import './view.tsx'", "view", false, Some("./view.tsx")),
        ("参见：配置.yaml，详情", "配置", true, Some("配置.yaml")),
        ("src/main.rs:12:4", "main", false, Some("src/main.rs:12:4")),
        ("let x = state.value;", "value", false, None),
        ("let x = a/b;", "a/b", false, None),
        (r#"href="https://example.com/app.css""#, "app", false, None),
        ("data = 1.25", "25", true, None),
    ] {
        assert_eq!(path_at(line, line.find(hit).unwrap(), plain), expected, "{line}");
    }
}

#[test]
fn project_links_respect_the_root_and_split_source_locations() {
    assert_eq!(resolve_project_path("/repo", "src/../api.yaml").as_deref(), Some("/repo/api.yaml"));
    assert_eq!(resolve_project_path("/repo", "../api.yaml"), None);
    assert_eq!(split_location("src/app.go:12:4"), ("src/app.go", Some((12, 4))));
    assert_eq!(split_location("guide.txt#L9-L12"), ("guide.txt", Some((9, 1))));
    assert_eq!(split_location("data.csv?raw=1#L3"), ("data.csv", Some((3, 1))));
}

#[test]
fn document_paths_resolve_from_the_source_directory_within_the_checkout() {
    assert_eq!(
        resolve_document_path("docs/说明.md", None, "../src/./lib.rs").as_deref(),
        Some("src/lib.rs")
    );
    assert_eq!(
        resolve_document_path(r"C:\repo\docs\说明.md", Some(r"C:\repo"), "../实施/Data 接口.md")
            .as_deref(),
        Some("C:/repo/实施/Data 接口.md")
    );
    for link in ["../../private.md", "/etc/passwd", r"..\..\private.md", "C:/private.md"] {
        assert_eq!(resolve_document_path("/repo/docs/说明.md", Some("/repo"), link), None);
        assert_eq!(resolve_document_path("docs/说明.md", None, link), None);
    }
}
