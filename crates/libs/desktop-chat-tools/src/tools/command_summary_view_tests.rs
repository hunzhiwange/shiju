use super::*;
#[test]
fn command_tool_recognizes_canonical_command_aliases() {
    for name in ["bash", "shell", "execute", "terminal"] {
        assert!(is_command_tool(&format!("tool {name}\n{{}}")), "expected {name} to be a command");
    }

    assert!(!is_command_tool("tool read\n{}"));
    assert!(!is_command_tool("not a tool"));
}

#[test]
fn shell_and_edit_defaults_are_independent_and_allow_manual_toggles() {
    let mut app = crate::tools::view_fixture::TestApp::default();
    app.chat_explore_expanded.insert(1);
    app.chat_tool_file_expanded.insert("0:2:a.rs".into());

    for shell in [false, true] {
        for edits in [false, true] {
            let mut card = app.files().card;
            card.expand_shell_by_default = shell;
            card.expand_edits_by_default = edits;
            assert_eq!(card.command_group_expanded(0), shell);
            assert_eq!(card.command_group_expanded(1), !shell);
            assert_eq!(card.edit_diff_expanded("0:2:a.rs"), !edits);
            assert_eq!(card.edit_diff_expanded("0:2:b.rs"), edits);
        }
    }
}
