use crate::message_git::messages as message;
use crate::page::Message;
use desktop_assets::assets::Icon;

#[test]
fn build_diff_header_covers_stats_close_and_fullscreen_combinations() {
    let close = Message::Git(message::GitMessage::CloseDiffFileMenu);
    let fullscreen = Message::Git(message::GitMessage::ToggleFullscreen);

    let _with_all_controls = super::header::build_diff_header(
        "src/lib.rs (+2 -1)".to_string(),
        2,
        1,
        Some(close.clone()),
        Some(fullscreen.clone()),
        Some("全屏".to_string()),
        Some(Icon::ArrowsFullscreen),
    );

    let _without_stats_or_close =
        super::header::build_diff_header("src/lib.rs".to_string(), 0, 0, None, None, None, None);

    let _partial_fullscreen_args_are_ignored = super::header::build_diff_header(
        "src/lib.rs （+3）".to_string(),
        3,
        0,
        None,
        Some(fullscreen),
        None,
        Some(Icon::ArrowsFullscreen),
    );
}

#[test]
fn build_diff_header_without_close_accepts_complete_fullscreen_control() {
    let fullscreen = Message::Git(message::GitMessage::ToggleFullscreen);

    let _header = super::header::build_diff_header(
        "src/lib.rs".to_string(),
        0,
        0,
        None,
        Some(fullscreen),
        Some("全屏".to_string()),
        Some(Icon::ArrowsFullscreen),
    );
}
