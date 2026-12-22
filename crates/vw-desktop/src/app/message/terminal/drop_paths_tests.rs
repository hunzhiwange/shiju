use super::{expand_project_directory, working_directory};
use crate::app::App;
use std::path::Path;

#[test]
fn dropped_file_uses_its_parent_and_dropped_directory_uses_itself() {
    let root = tempfile::tempdir().expect("temporary directory");
    let directory = root.path().join("有 空格");
    std::fs::create_dir(&directory).expect("create directory");
    let file = directory.join("README");
    std::fs::write(&file, "").expect("create file");

    assert_eq!(working_directory(&file).unwrap(), directory.as_path());
    assert_eq!(working_directory(&directory).unwrap(), directory.as_path());
    assert!(working_directory(&directory.join("missing")).is_err());
    assert!(working_directory(Path::new("relative")).is_err());
}

#[test]
fn drop_expands_the_directory_itself_and_its_ancestors() {
    let mut app = App::new().0;
    let project = tempfile::tempdir().expect("project directory");
    let root = project.path().to_str().unwrap().to_owned();
    app.navigation_tabs.project_path = Some(root.clone());
    app.file_tree_interaction.collapsed_project_roots.insert(root.clone());

    assert!(expand_project_directory(&mut app, &project.path().join("a/b")));
    assert!(!app.file_tree_interaction.collapsed_project_roots.contains(&root));
    assert!(app.workspace_state.file_tree_expanded_set.contains("a"));
    assert!(app.workspace_state.file_tree_expanded_set.contains("a/b"));

    assert!(!expand_project_directory(&mut app, &project.path().join("../outside")));
    assert!(!app.workspace_state.file_tree_expanded_set.contains("../outside"));
}
