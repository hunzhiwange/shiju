use super::*;
use crate::menu_actions::NativeMenuAction;
#[test]
fn native_menu_action_ids_round_trip() {
    let action = NativeMenuAction::ViewWorkBrowser;
    assert_eq!(NativeMenuAction::from_id(action.id()), Some(action));
    assert!(NativeMenuAction::from_id("native.unknown").is_none());
}
#[test]
fn project_display_label_uses_basename_or_fallback() {
    assert_eq!(project_display_label(None), "未打开项目");
    assert_eq!(project_display_label(Some("")), "未打开项目");
    assert_eq!(project_display_label(Some("/Users/me/work/vibe-window")), "vibe-window");
}
#[test]
fn window_tab_menu_ids_round_trip() {
    let id = window_tab_menu_id("project_/repo/alpha");
    assert_eq!(parse_window_tab_menu_id(&id), Some("project_/repo/alpha"));
    assert!(parse_window_tab_menu_id("native.window.other").is_none());
    assert!(parse_window_tab_menu_id("native.window.tab.").is_none());
}
#[test]
fn window_tab_title_prefers_project_and_title() {
    assert_eq!(
        window_tab_title("README.md", Some("/Users/me/work/vibe-window")),
        "vibe-window — README.md"
    );
    assert_eq!(
        window_tab_title("vibe-window", Some("/Users/me/work/vibe-window")),
        "vibe-window"
    );
    assert_eq!(window_tab_title("首页", None), "首页");
}
#[test]
fn native_menu_action_ids_are_unique() {
    let ids = [
        NativeMenuAction::FileNewWindow.id(),
        NativeMenuAction::FileNewSession.id(),
        NativeMenuAction::FileNewProject.id(),
        NativeMenuAction::FileOpenFolder.id(),
        NativeMenuAction::FileSave.id(),
        NativeMenuAction::EditCopy.id(),
        NativeMenuAction::ViewWorkBrowser.id(),
        NativeMenuAction::HelpAbout.id(),
    ];
    for action in [
        NativeMenuAction::FileNewWindow,
        NativeMenuAction::FileNewProject,
        NativeMenuAction::FileOpenFolder,
    ] {
        assert_eq!(NativeMenuAction::from_id(action.id()), Some(action));
    }
    let mut sorted = ids.to_vec();
    sorted.sort_unstable();
    sorted.dedup();
    assert_eq!(sorted.len(), ids.len());
}

#[test]
fn parse_secondary_window_args_extracts_project_and_session_targets() {
    use crate::single_instance::{SecondaryWindowTarget, parse_secondary_window_args};

    assert_eq!(parse_secondary_window_args(&["/workspace/alpha".into()]), None);
    assert_eq!(
        parse_secondary_window_args(&["--new-window".into()]),
        Some(SecondaryWindowTarget { project: None, session: None })
    );
    assert_eq!(
        parse_secondary_window_args(&[
            "--new-window".into(),
            "--open-project".into(),
            "/workspace/shiju".into(),
            "--open-session".into(),
            "sess-42".into(),
        ]),
        Some(SecondaryWindowTarget {
            project: Some("/workspace/shiju".into()),
            session: Some("sess-42".into()),
        })
    );
}

#[test]
fn single_instance_queues_new_window_launch_requests() {
    use crate::single_instance::{
        SecondaryWindowTarget, receive_arguments, take_window_open_requests,
    };

    let _ = take_window_open_requests();

    let unsupported = receive_arguments(vec![
        "--new-window".into(),
        "--open-project".into(),
        "/workspace/shiju".into(),
        "--open-session".into(),
        "sess-1".into(),
    ])
    .expect("receive_arguments should succeed");
    assert!(!unsupported);

    let unsupported_plain =
        receive_arguments(vec!["--new-window".into()]).expect("plain --new-window should succeed");
    assert!(!unsupported_plain);

    assert_eq!(
        take_window_open_requests(),
        vec![
            SecondaryWindowTarget {
                project: Some("/workspace/shiju".into()),
                session: Some("sess-1".into()),
            },
            SecondaryWindowTarget { project: None, session: None },
        ]
    );
    assert!(take_window_open_requests().is_empty());
}
