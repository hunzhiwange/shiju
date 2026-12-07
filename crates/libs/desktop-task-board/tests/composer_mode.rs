use desktop_task_board::{
    composer_mode::{ComposerEntry, ComposerMode},
    state::State,
};
use serde_json::json;
use vw_api_transport::id::{TenantScope, UserId};

#[test]
fn task_composer_mode_legacy_and_invalid_preferences_default_to_simple() {
    let mut board = State::new(
        &json!({
            "task_board_create_composer_mode": "advanced",
            "task_board_reply_composer_mode": "advanced",
        }),
        0,
    );
    for entry in ComposerEntry::ALL {
        assert_eq!(board.composer_modes.get(entry), ComposerMode::Advanced);
    }
    board.apply_preferences(&json!({"task_board_reply_composer_mode": true}));
    for entry in ComposerEntry::ALL {
        assert_eq!(board.composer_modes.get(entry), ComposerMode::Simple);
    }
}

#[test]
fn task_composer_mode_remembers_each_gateway_account_independently() {
    let first =
        ("http://gateway".to_owned(), TenantScope::default(), UserId::new("first").unwrap());
    let second =
        ("http://gateway".to_owned(), TenantScope::default(), UserId::new("second").unwrap());
    let other_gateway = ("http://other-gateway".to_owned(), first.1.clone(), first.2.clone());
    let mut board = State::new(&json!({}), 0);
    let modes = &mut board.composer_modes;

    modes.select_scope(first.clone());
    assert!(modes.set(ComposerEntry::Create, ComposerMode::Advanced));
    assert!(!modes.set(ComposerEntry::Create, ComposerMode::Advanced));
    modes.select_scope(second.clone());
    assert_eq!(modes.get(ComposerEntry::Create), ComposerMode::Simple);
    board.apply_preferences(&json!({"task_board_reply_composer_mode": "advanced"}));
    let modes = &mut board.composer_modes;
    modes.select_scope(other_gateway);
    assert_eq!(modes.get(ComposerEntry::Create), ComposerMode::Simple);
    assert_eq!(modes.get(ComposerEntry::Reply), ComposerMode::Simple);

    modes.select_scope(first);
    assert_eq!(modes.get(ComposerEntry::Create), ComposerMode::Advanced);
    assert_eq!(modes.get(ComposerEntry::Reply), ComposerMode::Simple);
    modes.select_scope(second);
    assert_eq!(modes.get(ComposerEntry::Create), ComposerMode::Simple);
    assert_eq!(modes.get(ComposerEntry::Reply), ComposerMode::Advanced);
}
