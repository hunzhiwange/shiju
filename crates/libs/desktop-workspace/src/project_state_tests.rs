use super::{PROJECT_FILE_CACHE_MAX_PROJECTS, State};

fn empty_state() -> State<()> {
    State::new(&serde_json::json!({}), Vec::new(), Vec::new(), Default::default())
}

#[test]
fn project_file_caches_evict_lru_projects_beyond_capacity() {
    let mut state = empty_state();

    for idx in 0..(PROJECT_FILE_CACHE_MAX_PROJECTS + 4) {
        let project = format!("/workspace/project-{idx:02}");
        state.set_file_index(&project, vec![format!("{project}/src/lib.rs")]);
    }

    assert_eq!(state.file_index_cache.len(), PROJECT_FILE_CACHE_MAX_PROJECTS);
    assert_eq!(state.file_tree_model_cache.len(), PROJECT_FILE_CACHE_MAX_PROJECTS);
    for evicted in 0..4 {
        let path = format!("/workspace/project-{evicted:02}");
        assert!(!state.file_index_cache.contains_key(&path), "expected {path} to be evicted");
        assert!(!state.file_tree_model_cache.contains_key(&path), "expected {path} tree evicted");
    }
    for kept in 4..(PROJECT_FILE_CACHE_MAX_PROJECTS + 4) {
        let path = format!("/workspace/project-{kept:02}");
        assert!(state.file_index_cache.contains_key(&path), "expected {path} to remain cached");
        assert!(state.file_tree_model_cache.contains_key(&path), "expected {path} tree cached");
    }
}

#[test]
fn touching_project_refreshes_lru_order_before_eviction() {
    let mut state = empty_state();

    for idx in 0..PROJECT_FILE_CACHE_MAX_PROJECTS {
        let project = format!("/workspace/p-{idx:02}");
        state.set_file_index(&project, vec![format!("{project}/README.md")]);
    }

    // Refreshing search panel for p-00 promotes it to most-recently-used.
    state.refresh_search_panel(Some("/workspace/p-00"), "readme".to_string());
    state.set_file_index("/workspace/p-new", vec!["/workspace/p-new/main.rs".to_string()]);

    assert_eq!(state.file_index_cache.len(), PROJECT_FILE_CACHE_MAX_PROJECTS);
    assert!(state.file_index_cache.contains_key("/workspace/p-00"));
    assert!(state.file_tree_model_cache.contains_key("/workspace/p-00"));
    assert!(!state.file_index_cache.contains_key("/workspace/p-01"));
    assert!(!state.file_tree_model_cache.contains_key("/workspace/p-01"));
    assert!(state.file_index_cache.contains_key("/workspace/p-new"));
}

#[test]
fn visible_file_tree_rows_cache_reuses_until_state_revisions_change() {
    let mut state = empty_state();
    let root = "/workspace/cached";
    state.set_file_index(root, vec![format!("{root}/src/main.rs"), format!("{root}/README.md")]);

    let first = state.visible_file_tree_rows(root, "", false, &[], 0, None, None);
    assert_eq!(state.file_tree_visible_cache.rebuild_count(), 1);
    let second = state.visible_file_tree_rows(root, "", false, &[], 0, None, None);
    assert_eq!(state.file_tree_visible_cache.rebuild_count(), 1);
    assert!(std::sync::Arc::ptr_eq(&first, &second));

    state.file_tree_expanded_set.insert("src".to_string());
    state.bump_file_tree_expanded_revision();
    let expanded = state.visible_file_tree_rows(root, "", false, &[], 0, None, None);
    assert_eq!(state.file_tree_visible_cache.rebuild_count(), 2);
    assert!(expanded.rows.len() > first.rows.len());
}
