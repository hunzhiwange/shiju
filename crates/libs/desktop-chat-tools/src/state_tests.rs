use crate::state::*;
use desktop_settings_skills::types::SkillsDirectoryScope;

#[test]
fn tool_selector_buckets_match_runtime_surfaces() {
    assert_eq!(tool_bucket("read"), SessionToolBucket::ReadOnly);
    assert_eq!(tool_bucket("file_edit"), SessionToolBucket::Edit);
    assert_eq!(tool_bucket("bash"), SessionToolBucket::Execution);
    assert_eq!(tool_bucket("browser"), SessionToolBucket::Browser);
    assert_eq!(tool_bucket("AgentTool"), SessionToolBucket::Agent);
    assert_eq!(tool_bucket("create_thread"), SessionToolBucket::Agent);
    assert_eq!(tool_group("create_thread"), SessionToolGroup::Collaboration);
    assert_eq!(tool_display_name("create_thread"), "创建任务");
}

#[test]
fn tool_selector_filters_tools_by_enabled_bucket() {
    let mut selector = SessionToolSelectorState::default();
    assert!(!selector.has_tool_filter());

    assert!(selector.toggle_bucket(SessionToolBucket::Browser));
    assert!(selector.has_tool_filter());

    let filtered = selector.filter_tools(&[
        "read".to_string(),
        "browser".to_string(),
        "AgentTool".to_string(),
    ]);

    assert_eq!(filtered, vec!["read".to_string(), "AgentTool".to_string()]);
}

#[test]
fn tool_selector_keeps_last_bucket_enabled() {
    let mut selector = SessionToolSelectorState::default();
    assert!(selector.toggle_bucket(SessionToolBucket::ReadOnly));
    assert!(selector.toggle_bucket(SessionToolBucket::Edit));
    assert!(selector.toggle_bucket(SessionToolBucket::Execution));
    assert!(selector.toggle_bucket(SessionToolBucket::Browser));
    assert!(selector.toggle_bucket(SessionToolBucket::Agent));
    assert!(!selector.toggle_bucket(SessionToolBucket::Other));
    assert!(selector.is_bucket_enabled(SessionToolBucket::Other));
}

#[test]
fn tool_selector_tracks_tab_and_group_collapse_state() {
    let mut selector = SessionToolSelectorState::default();

    assert_eq!(selector.active_tab(), SessionToolSelectorTab::Agent);
    selector.select_tab(SessionToolSelectorTab::Tools);
    selector.toggle_group_collapsed(SessionToolGroup::Execute);

    assert_eq!(selector.active_tab(), SessionToolSelectorTab::Tools);
    assert!(selector.is_group_collapsed(SessionToolGroup::Execute));
    assert_eq!(SessionToolSelectorTab::Skills.label(), "技能");
}

#[test]
fn tool_selector_tracks_search_and_skill_directory_scope() {
    let mut selector = SessionToolSelectorState::default();

    assert_eq!(selector.query(), "");
    assert_eq!(selector.skill_directory_scope(), SkillsDirectoryScope::All);

    selector.set_query("web".to_string());
    selector.select_skill_directory_scope(SkillsDirectoryScope::Global);

    assert_eq!(selector.query(), "web");
    assert_eq!(selector.skill_directory_scope(), SkillsDirectoryScope::Global);

    selector.reset();

    assert_eq!(selector.query(), "");
    assert_eq!(selector.skill_directory_scope(), SkillsDirectoryScope::Global);
}

#[test]
fn tool_selector_tracks_manual_context_selections() {
    let mut selector = SessionToolSelectorState::default();

    selector.toggle_manual_tool("web_search");
    selector.toggle_manual_tool("read");
    selector.toggle_manual_skill("writing-plans");

    assert!(selector.has_manual_context_selection());
    assert!(selector.is_manual_tool_selected("read"));
    assert!(selector.is_manual_skill_selected("writing-plans"));
    assert_eq!(
        selector.selected_manual_tools(),
        vec!["read".to_string(), "web_search".to_string()]
    );
    assert_eq!(selector.selected_manual_skills(), vec!["writing-plans".to_string()]);

    selector.toggle_manual_tool("read");
    assert!(!selector.is_manual_tool_selected("read"));

    selector.reset();
    assert!(!selector.has_manual_context_selection());
}

#[test]
fn tool_selector_tracks_multiple_shiju_functions_and_reset() {
    let mut selector = SessionToolSelectorState::default();
    let first = ShijuSkillSelection::new(7, "document-review".to_string(), "文档审查".to_string());
    let second = ShijuSkillSelection::new(9, "meeting-notes".to_string(), "会议纪要".to_string());

    selector.toggle_shiju_skill(first.clone());
    assert!(selector.is_shiju_skill_selected(first.skill_id()));

    selector.toggle_shiju_skill(second.clone());
    assert_eq!(selector.selected_shiju_skills(), vec![first.clone(), second.clone()]);

    selector.toggle_shiju_skill(second);
    assert_eq!(selector.selected_shiju_skills(), vec![first.clone()]);

    selector.toggle_manual_skill("local-skill");
    selector.toggle_shiju_skill(first.clone());
    assert_eq!(selector.selected_manual_skills(), vec!["local-skill".to_string()]);
    assert!(!selector.is_shiju_skill_selected(first.skill_id()));

    selector.reset();
    assert!(selector.selected_shiju_skills().is_empty());
    assert!(selector.selected_manual_skills().is_empty());
}

#[test]
fn expert_package_selection_is_visible_and_cancellable() {
    let mut selector = SessionToolSelectorState::default();
    let id = "skillhub--skillset--fixture-suite";
    selector.select_manual_skill(id);
    selector.select_manual_skill(id);
    assert_eq!(selector.selected_manual_skills(), vec![id.to_string()]);
    selector.toggle_manual_skill(id);
    assert!(selector.selected_manual_skills().is_empty());
}

#[test]
fn tool_selector_filters_tools_by_explicit_selection() {
    let mut selector = SessionToolSelectorState::default();
    let tools = vec!["read".to_string(), "apply_patch".to_string(), "bash".to_string()];

    assert!(selector.toggle_tool(&tools, "bash"));

    assert_eq!(selector.filter_tools(&tools), vec!["read".to_string(), "apply_patch".to_string()]);
    assert!(selector.has_custom_tool_selection());
}

#[test]
fn thread_tools_can_be_disabled_individually() {
    let names = [
        "create_thread",
        "fork_thread",
        "list_threads",
        "read_thread",
        "send_message_to_thread",
        "set_thread_title",
        "set_thread_pinned",
        "set_thread_archived",
        "wait_threads",
    ];
    let mut tools = vec!["read".to_string()];
    tools.extend(names.iter().map(|name| (*name).to_string()));

    for name in names {
        let mut selector = SessionToolSelectorState::default();
        assert_eq!(tool_group(name), SessionToolGroup::Collaboration);
        assert_eq!(tool_bucket(name), SessionToolBucket::Agent);
        assert!(selector.toggle_tool(&tools, name), "could not disable {name}");
        let filtered = selector.filter_tools(&tools);
        assert!(!filtered.iter().any(|tool| tool == name));
        assert_eq!(filtered.len(), tools.len() - 1);
    }
}

#[test]
fn tool_selector_prevents_disabling_last_enabled_tool() {
    let mut selector = SessionToolSelectorState::default();
    let tools = vec!["read".to_string()];

    assert!(!selector.toggle_tool(&tools, "read"));
    assert_eq!(selector.filter_tools(&tools), tools);
}

#[test]
fn tool_selector_group_toggle_respects_last_enabled_tool() {
    let mut selector = SessionToolSelectorState::default();
    let tools = vec!["read".to_string(), "bash".to_string()];

    assert!(selector.toggle_group_tools(&tools, SessionToolGroup::Files));
    assert_eq!(selector.filter_tools(&tools), vec!["bash".to_string()]);

    let single_tool = vec!["read".to_string()];
    assert!(!selector.toggle_group_tools(&single_tool, SessionToolGroup::Files));
}

#[test]
fn tool_selector_select_all_clears_explicit_selection() {
    let mut selector = SessionToolSelectorState::default();
    let tools = vec!["read".to_string(), "apply_patch".to_string(), "bash".to_string()];

    assert!(selector.toggle_tool(&tools, "bash"));
    assert!(selector.has_custom_tool_selection());

    selector.select_all_tools(&tools);

    assert_eq!(selector.filter_tools(&tools), tools);
    assert!(!selector.has_custom_tool_selection());
}

#[test]
fn tool_selector_invert_uses_current_enabled_complement() {
    let mut selector = SessionToolSelectorState::default();
    let tools = vec!["read".to_string(), "apply_patch".to_string(), "bash".to_string()];

    assert!(selector.toggle_tool(&tools, "bash"));
    assert!(selector.invert_tools(&tools));

    assert_eq!(selector.filter_tools(&tools), vec!["bash".to_string()]);
}

#[test]
fn tool_selector_invert_rejects_empty_result() {
    let mut selector = SessionToolSelectorState::default();
    let tools = vec!["read".to_string(), "bash".to_string()];

    assert!(!selector.invert_tools(&tools));
}

#[test]
fn tool_selector_group_and_display_name_match_known_tools() {
    assert_eq!(tool_group("read"), SessionToolGroup::Files);
    assert_eq!(tool_group("grep"), SessionToolGroup::Search);
    assert_eq!(tool_group("bash"), SessionToolGroup::Execute);
    assert_eq!(tool_group("browser"), SessionToolGroup::Web);
    assert_eq!(tool_display_name("apply_patch"), "补丁编辑".to_string());
}

#[test]
fn labels_and_descriptions_cover_all_groups() {
    let labels = SessionToolGroup::ALL
        .into_iter()
        .map(|group| (group.label(), group.description()))
        .collect::<Vec<_>>();

    assert_eq!(labels.len(), 9);
    assert!(labels.contains(&("文件", "读取、写入和修改工作区文件。")));
    assert!(labels.contains(&("其他", "当前未归类的工具。")));
    assert_eq!(tool_group("mcp__server__run"), SessionToolGroup::Mcp);
}

#[test]
fn manual_context_selection_trims_and_ignores_empty_values() {
    let mut selector = SessionToolSelectorState::default();

    selector.toggle_manual_tool("  bash  ");
    selector.toggle_manual_tool("   ");
    selector.toggle_manual_skill("  skill-a  ");
    selector.toggle_manual_skill("");

    assert_eq!(selector.selected_manual_tools(), vec!["bash".to_string()]);
    assert_eq!(selector.selected_manual_skills(), vec!["skill-a".to_string()]);
}

#[test]
fn reconcile_drops_explicit_tools_no_longer_available() {
    let mut selector = SessionToolSelectorState::default();
    let tools = vec!["read".to_string(), "bash".to_string(), "browser".to_string()];

    assert!(selector.toggle_tool(&tools, "browser"));
    assert_eq!(selector.filter_tools(&tools), vec!["read".to_string(), "bash".to_string()]);

    selector.reconcile_tools(&["read".to_string()]);

    assert_eq!(selector.filter_tools(&["read".to_string()]), vec!["read".to_string()]);
    assert!(!selector.has_custom_tool_selection());
}

#[test]
fn tool_display_name_title_cases_unknown_ids() {
    assert_eq!(tool_display_name("custom-tool_id"), "Custom Tool Id");
}

#[test]
fn advanced_surface_specs_cover_exact_mappings_and_reject_unknown_tools() {
    let spec = explicit_advanced_tool_surface_spec("mcp_linear").unwrap();
    assert_eq!(spec.label, "mcp_* 集成");
    assert_eq!(spec.state, AdvancedToolSurfaceState::Planned);
    for id in ["enter_worktree", "exit_worktree"] {
        assert!(explicit_advanced_tool_surface_spec(id).is_none());
    }

    assert_eq!(AdvancedToolSurfaceState::Available.label(), "available");
    assert_eq!(AdvancedToolSurfaceState::Planned.label(), "planned");
    assert!(explicit_advanced_tool_surface_spec("mcp").is_none());
    assert!(explicit_advanced_tool_surface_spec("unknown_tool").is_none());
}

#[test]
fn tool_selector_toggle_bucket_reenables_removed_bucket() {
    let mut selector = SessionToolSelectorState::default();

    assert!(selector.toggle_bucket(SessionToolBucket::Browser));
    assert!(!selector.is_bucket_enabled(SessionToolBucket::Browser));
    assert!(selector.toggle_bucket(SessionToolBucket::Browser));
    assert!(selector.is_bucket_enabled(SessionToolBucket::Browser));
    assert!(!selector.has_tool_filter());
}

#[test]
fn tool_selector_reset_clears_filters_but_preserves_view_preferences() {
    let mut selector = SessionToolSelectorState::default();
    let tools = vec!["read".to_string(), "bash".to_string(), "browser".to_string()];

    assert!(selector.toggle_bucket(SessionToolBucket::Browser));
    assert!(selector.toggle_tool(&tools, "bash"));
    selector.toggle_manual_tool("read");
    selector.toggle_manual_skill("skill-a");
    selector.select_tab(SessionToolSelectorTab::Skills);
    selector.toggle_group_collapsed(SessionToolGroup::Files);
    selector.select_skill_directory_scope(SkillsDirectoryScope::Global);
    selector.set_query("read".to_string());

    selector.reset();

    assert_eq!(selector.filter_tools(&tools), tools);
    assert!(!selector.has_tool_filter());
    assert!(!selector.has_manual_context_selection());
    assert_eq!(selector.active_tab(), SessionToolSelectorTab::Skills);
    assert!(selector.is_group_collapsed(SessionToolGroup::Files));
    assert_eq!(selector.skill_directory_scope(), SkillsDirectoryScope::Global);
    assert_eq!(selector.query(), "");
}

#[test]
fn tool_selector_group_toggle_reenables_partial_group_and_ignores_empty_group() {
    let mut selector = SessionToolSelectorState::default();
    let tools = vec!["read".to_string(), "file_write".to_string(), "bash".to_string()];

    assert!(selector.toggle_tool(&tools, "read"));
    assert_eq!(selector.filter_tools(&tools), vec!["file_write".to_string(), "bash".to_string()]);
    assert!(selector.toggle_group_tools(&tools, SessionToolGroup::Files));
    assert_eq!(selector.filter_tools(&tools), tools);
    assert!(selector.toggle_group_tools(&tools, SessionToolGroup::Integration));
    assert_eq!(selector.filter_tools(&tools), tools);
}

#[test]
fn tool_selector_falls_back_when_explicit_selection_misses_new_inventory() {
    let mut selector = SessionToolSelectorState::default();
    let tools = vec!["read".to_string(), "bash".to_string()];

    assert!(selector.toggle_tool(&tools, "bash"));
    assert_eq!(selector.filter_tools(&tools), vec!["read".to_string()]);
    assert_eq!(selector.filter_tools(&["bash".to_string()]), vec!["bash".to_string()]);
}

#[test]
fn tool_selector_handles_empty_single_and_unknown_tool_boundaries() {
    let mut selector = SessionToolSelectorState::default();
    let tools = vec!["read".to_string(), "bash".to_string()];

    assert!(selector.toggle_tool(&tools, "bash"));
    assert!(selector.has_custom_tool_selection());
    assert!(selector.toggle_tool(&tools, "unknown_tool"));
    assert_eq!(selector.filter_tools(&tools), vec!["read".to_string()]);
    assert!(!selector.invert_tools(&[]));
    assert!(!selector.invert_tools(&["read".to_string()]));

    selector.select_all_tools(&[]);

    assert!(!selector.has_custom_tool_selection());
    assert_eq!(selector.filter_tools(&tools), tools);
}

#[test]
fn tool_selector_normalizes_explicit_selection_after_bucket_filter_changes() {
    let mut selector = SessionToolSelectorState::default();
    let tools = vec!["read".to_string(), "browser".to_string()];

    assert!(selector.toggle_tool(&tools, "browser"));
    assert_eq!(selector.filter_tools(&tools), vec!["read".to_string()]);

    assert!(selector.toggle_bucket(SessionToolBucket::ReadOnly));
    selector.reconcile_tools(&tools);

    assert!(!selector.has_custom_tool_selection());
    assert_eq!(selector.filter_tools(&tools), vec!["browser".to_string()]);

    selector.select_all_tools(&["read".to_string()]);
    assert_eq!(selector.filter_tools(&["read".to_string()]), Vec::<String>::new());
}

#[test]
fn tool_selector_toggles_group_collapse_and_manual_skill_off_again() {
    let mut selector = SessionToolSelectorState::default();

    selector.toggle_group_collapsed(SessionToolGroup::Files);
    selector.toggle_manual_skill("skill-a");
    assert!(selector.is_group_collapsed(SessionToolGroup::Files));
    assert!(selector.is_manual_skill_selected("skill-a"));

    selector.toggle_group_collapsed(SessionToolGroup::Files);
    selector.toggle_manual_skill("skill-a");
    assert!(!selector.is_group_collapsed(SessionToolGroup::Files));
    assert!(!selector.is_manual_skill_selected("skill-a"));
}

#[test]
fn selector_tab_labels_and_tool_groups_cover_every_variant() {
    assert_eq!(SessionToolSelectorTab::Agent.label(), "智能体");
    assert_eq!(SessionToolSelectorTab::Tools.label(), "工具");
    assert_eq!(SessionToolSelectorTab::Skills.label(), "技能");

    let cases = [
        ("file_write", SessionToolGroup::Files),
        ("code_search", SessionToolGroup::Search),
        ("bash", SessionToolGroup::Execute),
        ("http_request", SessionToolGroup::Web),
        ("question", SessionToolGroup::Collaboration),
        ("batch", SessionToolGroup::Integration),
        ("state_get", SessionToolGroup::Other),
        ("unregistered_tool", SessionToolGroup::Other),
    ];

    for (tool_id, expected) in cases {
        assert_eq!(tool_group(tool_id), expected);
    }
    assert_eq!(tool_bucket("unregistered_tool"), SessionToolBucket::Other);
}

#[test]
fn legacy_read_file_alias_keeps_read_only_bucket_and_existing_other_group() {
    assert_eq!(tool_bucket("read_file"), SessionToolBucket::ReadOnly);
    assert_eq!(tool_group("read_file"), SessionToolGroup::Other);
    assert_eq!(tool_display_name("read_file"), "Read File");
}

#[test]
fn tool_buckets_cover_supported_runtime_aliases() {
    let cases = [
        ("file_read", SessionToolBucket::ReadOnly),
        ("pdf_read", SessionToolBucket::ReadOnly),
        ("glob", SessionToolBucket::ReadOnly),
        ("lsp", SessionToolBucket::ReadOnly),
        ("write", SessionToolBucket::Edit),
        ("edit", SessionToolBucket::Edit),
        ("edit_file", SessionToolBucket::Edit),
        ("editfile", SessionToolBucket::Edit),
        ("notebook_edit", SessionToolBucket::Edit),
        ("shell", SessionToolBucket::Execution),
        ("process", SessionToolBucket::Execution),
        ("browser_open", SessionToolBucket::Browser),
        ("fetch_webpage", SessionToolBucket::Browser),
        ("screenshot", SessionToolBucket::Browser),
        ("cron_add", SessionToolBucket::Agent),
        ("cron_runs", SessionToolBucket::Agent),
        ("todoread", SessionToolBucket::Agent),
    ];

    for (tool_id, expected) in cases {
        assert_eq!(tool_bucket(tool_id), expected);
    }
}

#[test]
fn tool_groups_cover_supported_runtime_aliases() {
    let cases = [
        ("write", SessionToolGroup::Files),
        ("lsp", SessionToolGroup::Search),
        ("edit", SessionToolGroup::Execute),
        ("notebook_edit", SessionToolGroup::Execute),
        ("fetch_webpage", SessionToolGroup::Web),
        ("screenshot", SessionToolGroup::Web),
        ("Agent", SessionToolGroup::Collaboration),
        ("cron_update", SessionToolGroup::Collaboration),
        ("todoread", SessionToolGroup::Collaboration),
    ];

    for (tool_id, expected) in cases {
        assert_eq!(tool_group(tool_id), expected);
    }
}

#[test]
fn tool_display_names_cover_known_runtime_surfaces() {
    let cases = [
        ("read", "读取文件"),
        ("pdf_read", "读取文档"),
        ("ls", "目录列表"),
        ("file_write", "写入文件"),
        ("apply_patch", "补丁编辑"),
        ("grep", "文本搜索"),
        ("content_search", "内容搜索"),
        ("glob", "文件匹配"),
        ("glob_search", "组合搜索"),
        ("codesearch", "代码检索"),
        ("shell", "命令行"),
        ("bash_wait", "等待命令"),
        ("bash_cancel", "停止命令"),
        ("process", "后台进程"),
        ("git_operations", "Git 操作"),
        ("browser", "浏览器交互"),
        ("browser_open", "打开页面"),
        ("http_request", "网络请求"),
        ("web_fetch", "网页抓取"),
        ("web_search_tool", "联网搜索"),
        ("agent", "委托代理"),
        ("question", "用户提问"),
        ("skill", "加载技能"),
    ];

    for (tool_id, expected) in cases {
        assert_eq!(tool_display_name(tool_id), expected);
    }
    assert_eq!(tool_display_name("__custom--tool__"), "Custom Tool");
    assert_eq!(tool_display_name("---"), "");
}

#[test]
fn chat_knowledge_selection_snapshot() {
    let mut selector = SessionToolSelectorState::default();
    selector.knowledge.restore("tenant", "chat", vec!["b".into(), "a".into(), "b".into()]);
    assert_eq!(selector.knowledge.snapshot(), ["b", "a"]);
}

fn knowledge_entry(id: &str) -> KnowledgeEntry {
    KnowledgeEntry {
        document_count: 0,
        chunk_count: 0,
        id: id.into(),
        name: "项目".into(),
        description: format!("Team {id}"),
    }
}

#[test]
fn chat_knowledge_selection_search_and_clear() {
    let mut selector = SessionToolSelectorState::default();
    let tools = vec!["read".into(), "bash".into()];
    assert!(selector.toggle_tool(&tools, "bash"));
    selector.toggle_manual_tool("read");
    selector.toggle_manual_skill("skill");
    selector.set_query("tools".into());
    let state = &mut selector.knowledge;
    state.restore("tenant", "chat", vec![]);
    let request = state.begin_refresh();
    let entries = vec![
        knowledge_entry("a"),
        knowledge_entry("b"),
        knowledge_entry("a"),
    ];
    assert_eq!(
        state.finish_refresh(&request, Some(entries)),
        KnowledgeRefresh::Updated(vec![])
    );
    state.toggle("a");
    state.query = "team B".into();
    assert_eq!(state.visible(), [&knowledge_entry("b")]);
    state.toggle("b");
    assert_eq!(state.snapshot(), ["b", "a"]);
    state.query = "项目".into();
    assert_eq!(
        state.visible(),
        [&knowledge_entry("b"), &knowledge_entry("a")]
    );
    state.toggle("b");
    assert_eq!(state.snapshot(), ["a"]);
    state.clear();
    assert!(state.snapshot().is_empty());
    assert_eq!(state.visible()[0].id, "b");
    state.restore("tenant", "other", vec![]);
    assert!(state.visible().is_empty());
    assert!(state.query.is_empty());
    assert_eq!(selector.query(), "tools");
    assert_eq!(selector.filter_tools(&tools), ["read"]);
    assert!(selector.is_manual_tool_selected("read"));
    assert!(selector.is_manual_skill_selected("skill"));
}

#[test]
fn chat_knowledge_selection_refresh() {
    let mut selector = SessionToolSelectorState::default();
    let state = &mut selector.knowledge;
    state.restore("one", "a", vec!["x".into()]);
    let first = state.begin_refresh();
    let snapshot = state.snapshot();
    state.restore("one", "b", vec!["y".into()]);
    let second = state.begin_refresh();
    assert_eq!(
        state.finish_refresh(&first, Some(vec![])),
        KnowledgeRefresh::Stale
    );
    assert_eq!(state.snapshot(), ["y"]);
    state.restore("two", "b", vec![]);
    let third = state.begin_refresh();
    assert_eq!(
        state.finish_refresh(&second, Some(vec![])),
        KnowledgeRefresh::Stale
    );
    state.restore("one", "a", snapshot);
    let old = state.begin_refresh();
    let current = state.begin_refresh();
    for stale in [first, third, old] {
        assert_eq!(
            state.finish_refresh(&stale, Some(vec![])),
            KnowledgeRefresh::Stale
        );
    }
    assert_eq!(
        state.finish_refresh(&current, None),
        KnowledgeRefresh::Failed
    );
    assert_eq!(state.snapshot(), ["x"]);
    let next = state.begin_refresh();
    assert_eq!(
        state.finish_refresh(&next, Some(vec![knowledge_entry("y")])),
        KnowledgeRefresh::Updated(vec!["x".into()])
    );
    assert!(state.snapshot().is_empty());
    state.toggle("y");
    let pending = state.begin_refresh();
    selector.reset();
    assert!(selector.knowledge.snapshot().is_empty());
    assert_eq!(
        selector.knowledge.finish_refresh(&pending, Some(vec![])),
        KnowledgeRefresh::Stale
    );
}

#[test]
fn local_knowledge_suggestions_do_not_change_selection() {
    let mut state = SessionToolSelectorState::default().knowledge;
    state.restore("tenant", "chat", vec![]);
    let request = state.begin_refresh();
    let mut entry = knowledge_entry("manual");
    entry.name = "财务报销".into();
    entry.chunk_count = 10;
    let _ = state.finish_refresh(&request, Some(vec![entry]));
    assert_eq!(state.suggested("住宿费如何报销？"), Some("manual"));
    assert!(state.snapshot().is_empty());
    state.toggle("manual");
    assert_eq!(state.suggested("住宿费如何报销？"), None);
}

#[test]
fn manual_tags_stay_in_insertion_order_and_follow_edits_on_either_side() {
    let mut selector = SessionToolSelectorState::default();
    let skill = ManualContextItem::Skill("review".into());
    let tool = ManualContextItem::Tool("read".into());
    let at = "前".len();
    selector.select_manual_skill("review");
    selector.sync_context_positions("前后", at);
    selector.toggle_manual_tool("read");
    selector.sync_context_positions("前后", at);
    assert_eq!(selector.context_position(&skill), Some((at, 0)));
    assert_eq!(selector.context_position(&tool), Some((at, 1)));
    selector.set_context_after_cursor(Some(tool.clone()));
    selector.sync_context_positions("前中后", "前中".len());
    assert_eq!(selector.context_position(&skill), Some((at, 0)));
    assert_eq!(selector.context_position(&tool), Some(("前中".len(), 1)));
    selector.sync_context_positions("新前中后", "新".len());
    assert_eq!(selector.context_position(&skill), Some(("新前".len(), 0)));
    assert_eq!(selector.context_position(&tool), Some(("新前中".len(), 1)));
    selector.toggle_manual_tool("read");
    selector.toggle_manual_tool("read");
    selector.sync_context_positions("新前中后", 0);
    assert_eq!(selector.context_position(&tool), Some((0, 0)));
    selector.clear_manual_context_selection();
    assert_eq!(selector.context_position(&tool), None);
}

#[test]
fn clipboard_preserves_source_tokens_offsets_and_unavailable_text() {
    use ManualContextItem::{Skill, Tool};
    let text = "[[skill:bundled:review]]审查[[tool:read]] @\"目录/a b.rs:4\"\n[[skill:missing]]";
    let (body, entries) =
        ManualContextItem::parse_paste(text, |item| !matches!(item, Skill(id) if id == "missing"));
    assert_eq!(body, "审查 @\"目录/a b.rs:4\"\n[[skill:missing]]");
    assert_eq!(entries, [(Skill("bundled:review".into()), 0), (Tool("read".into()), "审查".len())]);
    assert_eq!(
        ManualContextItem::marked_text(&body, entries.iter().map(|(item, at)| (item, *at))),
        text,
    );
    let plain = "shiju workbench list [[tool:]] [[skill:unfinished";
    assert_eq!(ManualContextItem::parse_paste(plain, |_| true), (plain.to_owned(), vec![]));
}
