//! 请求工具集合交集、别名与动态工具授权边界。

use super::{allowed_tool_ids_for_request_from_specs, allowed_tool_ids_from_specs};
use serde_json::json;
use std::collections::HashSet;
use tool_types as tools;

#[test]
fn request_filter_keeps_required_tools_and_excludes_unselected_optional_tools() {
    let specs = vec![
        tools::ToolSpec::new(
            tools::todo_ids::TODO_WRITE_TOOL_ID,
            "Write todos",
            json!({"type": "object"}),
        )
        .with_aliases([tools::todo_ids::TODO_WRITE_TOOL_ALIAS]),
        tools::ToolSpec::new(
            "AskUserQuestion",
            "Ask the user a question",
            json!({"type": "object"}),
        )
        .with_aliases(["question"]),
        tools::ToolSpec::new(
            "mcp__rustcodegraph__search",
            "Search code graph",
            json!({"type": "object"}),
        )
        .with_aliases(["mcp_alias"]),
        tools::ToolSpec::new(
            "file_read",
            "Read file",
            json!({"type": "object"}),
        ),
        tools::ToolSpec::new(
            "web_fetch",
            "Fetch URL",
            json!({"type": "object"}),
        ),
        tools::ToolSpec::new(
            "skill",
            "Read skill instructions",
            json!({"type": "object"}),
        ),
    ];

    let allowed =
        allowed_tool_ids_for_request_from_specs(&specs, &json!({"allowed_tools": ["file_read"]}));

    assert_eq!(
        allowed,
        HashSet::from([
            "file_read".to_string(),
            "skill".to_string(),
            tools::todo_ids::TODO_WRITE_TOOL_ID.to_string(),
            tools::todo_ids::TODO_WRITE_TOOL_ALIAS.to_string(),
            "AskUserQuestion".to_string(),
            "question".to_string(),
        ])
    );
    assert!(!allowed.contains("web_fetch"));
    assert!(allowed.contains(tools::todo_ids::TODO_WRITE_TOOL_ID));
    assert!(allowed.contains("AskUserQuestion"));
    assert!(!allowed.contains("mcp__rustcodegraph__search"));
    assert!(!allowed.contains("mcp_alias"));
    assert!(!allowed.contains("missing-tool"));
}

#[test]
fn allowed_tool_ids_for_request_does_not_expand_to_unselected_dynamic_mcp_specs() {
    let specs = vec![
        tools::ToolSpec::new(
            "mcp__rustcodegraph__search",
            "Search code graph",
            json!({"type": "object"}),
        )
        .with_aliases(["mcp_alias"]),
        tools::ToolSpec::new(
            "file_read",
            "Read file",
            json!({"type": "object"}),
        ),
    ];

    let allowed = allowed_tool_ids_for_request_from_specs(
        &specs,
        &json!({"allowed_tools": ["file_read", "missing"]}),
    );

    assert_eq!(allowed, HashSet::from(["file_read".to_string()]));
    assert!(allowed_tool_ids_from_specs(&specs).contains("mcp_alias"));
}

#[test]
fn request_can_inherit_live_mcp_tools_without_enabling_other_tools() {
    use tool_assembly::tool_search::{TOOL_SEARCH_ID, ToolDiscoverySession};
    use vw_api_chat::INHERIT_MCP_TOOLS;
    use vw_api_tools::{ToolExposure, ToolSource};

    let mut mcp = tools::ToolSpec::new("mcp__rustcodegraph__search", "Search code", json!({}));
    mcp.source = ToolSource::Mcp;
    mcp.exposure = ToolExposure::Deferred;
    let mut client = tools::ToolSpec::new("mcp__client__search", "Search client", json!({}));
    client.source = ToolSource::Client;
    client.exposure = ToolExposure::Deferred;
    let mut hidden = tools::ToolSpec::new("mcp__hidden__search", "Search hidden", json!({}));
    hidden.source = ToolSource::Mcp;
    hidden.exposure = ToolExposure::Hidden;
    let specs = vec![
        tools::ToolSpec::new(TOOL_SEARCH_ID, "Find tools", json!({})),
        tools::ToolSpec::new("file_read", "Read file", json!({})),
        tools::ToolSpec::new("web_fetch", "Fetch URL", json!({})),
        client,
        hidden,
        mcp,
    ];
    let inherited = json!({"allowed_tools": ["file_read", INHERIT_MCP_TOOLS]});
    let without_search = allowed_tool_ids_for_request_from_specs(&specs, &inherited);
    assert_eq!(
        without_search,
        HashSet::from(["file_read", "mcp__rustcodegraph__search"].map(String::from))
    );
    let fallback = ToolDiscoverySession::new(
        specs.iter().filter(|spec| without_search.contains(&spec.id)).cloned().collect(),
    );
    assert!(fallback.exposed_specs().iter().any(|spec| spec.source == ToolSource::Mcp));
    assert!(!fallback.authorizes(TOOL_SEARCH_ID));

    let options = json!({"allowed_tools": ["file_read", TOOL_SEARCH_ID, INHERIT_MCP_TOOLS]});
    let allowed = allowed_tool_ids_for_request_from_specs(&specs, &options);
    assert_eq!(
        allowed,
        HashSet::from(
            ["file_read", TOOL_SEARCH_ID, "mcp__rustcodegraph__search"].map(String::from)
        ),
    );
    assert_eq!(
        allowed_tool_ids_for_request_from_specs(&specs[..specs.len() - 1], &inherited),
        HashSet::from(["file_read".to_string()]),
    );
    assert_eq!(
        allowed_tool_ids_for_request_from_specs(
            &specs,
            &json!({"allowed_tools": ["file_read", INHERIT_MCP_TOOLS], "acp_agent": "codex-acp"}),
        ),
        HashSet::from(["file_read".to_string()]),
    );

    let discovery = ToolDiscoverySession::new(
        specs.into_iter().filter(|spec| allowed.contains(&spec.id)).collect(),
    );
    assert!(!discovery.exposed_specs().iter().any(|spec| spec.source == ToolSource::Mcp));
    discovery.search(json!({"query": "search code"})).unwrap();
    assert!(discovery.exposed_specs().iter().any(|spec| spec.id == "mcp__rustcodegraph__search"));
}

#[test]
fn allowed_tool_ids_from_specs_collects_ids_aliases_and_deduplicates_collisions() {
    let specs = vec![
        tools::ToolSpec::new(
            "file_read",
            "Read file",
            json!({"type": "object"}),
        )
        .with_aliases(["read", "shared"]),
        tools::ToolSpec::new(
            "file_write",
            "Write file",
            json!({"type": "object"}),
        )
        .with_aliases(["write", "shared", "file_read"]),
    ];

    assert_eq!(
        allowed_tool_ids_from_specs(&specs),
        HashSet::from([
            "file_read".to_string(),
            "read".to_string(),
            "shared".to_string(),
            "file_write".to_string(),
            "write".to_string(),
        ])
    );
    assert!(allowed_tool_ids_from_specs(&[]).is_empty());
}

#[test]
// 缺少工具列表表示沿用默认集合，显式空列表表示禁用全部工具。
fn request_filter_distinguishes_missing_list_from_explicit_empty_list() {
    let specs = vec![
        tools::ToolSpec::new(
            "file_read",
            "Read file",
            json!({"type": "object"}),
        ),
        tools::ToolSpec::new(
            "custom_tool",
            "Custom tool",
            json!({"type": "object"}),
        ),
    ];
    let all = HashSet::from(["file_read".to_string(), "custom_tool".to_string()]);

    for options in
        [json!({}), json!({"allowed_tools": null}), json!({"allowed_tools": "file_read"})]
    {
        assert_eq!(allowed_tool_ids_for_request_from_specs(&specs, &options), all);
    }
    for options in [json!({"allowed_tools": []}), json!({"allowed_tools": [null, false, 42, "  "]})]
    {
        assert_eq!(
            allowed_tool_ids_for_request_from_specs(&specs, &options),
            HashSet::from(["file_read".to_string()])
        );
    }
}

#[test]
fn request_filter_returns_empty_when_tools_are_explicitly_disabled() {
    let specs = vec![tools::ToolSpec::new(
        "AskUserQuestion",
        "Ask the user a question",
        json!({"type": "object"}),
    )];

    assert!(
        allowed_tool_ids_for_request_from_specs(
            &specs,
            &json!({"disable_tools": true, "allowed_tools": ["AskUserQuestion"]}),
        )
        .is_empty()
    );
}

#[test]
fn request_filter_trims_names_accepts_aliases_and_discards_unknown_tools() {
    let specs = vec![
        tools::ToolSpec::new(
            "file_read",
            "Read file",
            json!({"type": "object"}),
        )
        .with_aliases(["read"]),
        tools::ToolSpec::new(
            "file_write",
            "Write file",
            json!({"type": "object"}),
        ),
    ];

    let allowed = allowed_tool_ids_for_request_from_specs(
        &specs,
        &json!({"allowed_tools": [" read ", "file_write", "missing", "read"]}),
    );

    assert_eq!(
        allowed,
        HashSet::from(["file_read".to_string(), "read".to_string(), "file_write".to_string()])
    );
}

#[test]
fn request_tool_list_keeps_registered_builtins_without_expanding_custom_tools() {
    let specs = vec![
        tools::ToolSpec::new(
            "file_read",
            "Read file",
            json!({"type": "object"}),
        ),
        tools::ToolSpec::new(
            "memory_store",
            "Store memory",
            json!({"type": "object"}),
        ),
        tools::ToolSpec::new(
            "custom_tool",
            "Custom tool",
            json!({"type": "object"}),
        ),
        tools::ToolSpec::new(
            "other_custom_tool",
            "Other custom tool",
            json!({"type": "object"}),
        ),
    ];
    let options = json!({"allowed_tools": ["custom_tool"]});

    let allowed = allowed_tool_ids_for_request_from_specs(&specs, &options);
    assert_eq!(allowed, HashSet::from(["file_read".to_string(), "custom_tool".to_string()]));
}

#[test]
fn request_filter_keeps_shell_lifecycle_but_does_not_restore_optional_tools() {
    let ids =
        ["bash", "bash_wait", "bash_cancel", "pdf_read", "memory_store", "Browser", "AgentTool"];
    let specs = ids
        .iter()
        .map(|id| tools::ToolSpec::new(*id, "test", json!({"type":"object"})))
        .collect::<Vec<_>>();
    let allowed = allowed_tool_ids_for_request_from_specs(&specs, &json!({"allowed_tools":[]}));
    assert_eq!(
        allowed,
        ["bash", "bash_wait", "bash_cancel"].into_iter().map(String::from).collect()
    );
    let selected =
        allowed_tool_ids_for_request_from_specs(&specs, &json!({"allowed_tools":["pdf_read"]}));
    assert!(selected.contains("pdf_read"));
    assert!(!selected.contains("memory_store"));
}

#[test]
fn builtin_search_and_batch_respect_each_explicit_request_filter() {
    let specs = ["tool_search", "batch", "file_read"]
        .map(|id| tools::ToolSpec::new(id, id, json!({})));
    for (options, expected) in [
        (json!({}), vec!["tool_search", "batch", "file_read"]),
        (json!({"allowed_tools":["batch"]}), vec!["batch", "file_read"]),
        (json!({"allowed_tools":["tool_search"]}), vec!["tool_search", "file_read"]),
        (json!({"allowed_tools":[]}), vec!["file_read"]),
        (json!({"disable_tools":true}), vec![]),
    ] {
        assert_eq!(
            allowed_tool_ids_for_request_from_specs(&specs, &options),
            expected.into_iter().map(String::from).collect::<HashSet<_>>(),
        );
    }
}

#[test]
fn workflow_search_requires_a_request_grant_and_permission() {
    use super::workflow_allowed_tool_ids;
    let mut deferred = tools::ToolSpec::new("memory_recall", "Recall", json!({}));
    deferred.exposure = vw_api_tools::ToolExposure::Deferred;
    let specs = [tools::ToolSpec::new("tool_search", "Search", json!({})), deferred];
    let handoff = json!({"tool_ids": ["memory_recall"]});
    for (options, permitted, expected) in [
        (json!({}), true, true),
        (json!({"allowed_tools":["memory_recall", "tool_search"]}), true, true),
        (json!({"allowed_tools":["memory_recall"]}), true, false),
        (json!({}), false, false),
    ] {
        let allowed = workflow_allowed_tool_ids(&specs, &options, &handoff, |spec| {
            spec.id != "tool_search" || permitted
        })
        .unwrap();
        assert_eq!(allowed.contains("tool_search"), expected);
        assert!(allowed.contains("memory_recall"));
    }
}
