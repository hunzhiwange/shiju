use super::parse_shortcut;
use muda::accelerator::{Code, Modifiers};

#[test]
fn native_menu_callback_routes_tabs_actions_and_quit() {
    use super::{Event, NativeMenuAction, QUIT_MENU_ID, menu_event, window_tab_menu_id};

    assert!(matches!(menu_event(QUIT_MENU_ID), Some(Event::Quit)));
    assert!(matches!(
        menu_event(&window_tab_menu_id("chat.1")),
        Some(Event::TabSelected(id)) if id == "chat.1"
    ));
    let action = NativeMenuAction::FileNewWindow;
    assert!(matches!(menu_event(action.id()), Some(Event::Action(actual)) if actual == action));
    assert!(menu_event("unknown").is_none());
}

#[test]
fn mini_companion_menu_subscription_allows_runtime_shutdown() {
    use iced::futures::StreamExt;
    use std::time::{Duration, Instant};
    let runtime =
        tokio::runtime::Builder::new_multi_thread().worker_threads(1).enable_all().build().unwrap();
    runtime.block_on(async {
        let events = super::native_menu_events();
        iced::futures::pin_mut!(events);
        let _ = tokio::time::timeout(Duration::from_millis(20), events.next()).await;
    });
    let start = Instant::now();
    drop(runtime);
    assert!(start.elapsed() < Duration::from_secs(2));
}

#[test]
fn parse_shortcut_maps_command_and_shift_combinations() {
    let redo = parse_shortcut("⇧⌘Z").expect("redo");
    assert_eq!(redo.key(), Code::KeyZ);
    assert!(redo.modifiers().contains(Modifiers::SUPER));
    assert!(redo.modifiers().contains(Modifiers::SHIFT));

    let save_all = parse_shortcut("⌥⌘S").expect("save all");
    assert_eq!(save_all.key(), Code::KeyS);
    assert!(save_all.modifiers().contains(Modifiers::SUPER));
    assert!(save_all.modifiers().contains(Modifiers::ALT));

    let new_window = parse_shortcut("⇧⌘N").expect("new window");
    assert_eq!(new_window.key(), Code::KeyN);
    assert!(new_window.modifiers().contains(Modifiers::SUPER));
    assert!(new_window.modifiers().contains(Modifiers::SHIFT));

    let open_folder = parse_shortcut("⌘O").expect("open folder");
    assert_eq!(open_folder.key(), Code::KeyO);
    assert_eq!(open_folder.modifiers(), Modifiers::SUPER);

    let reload = parse_shortcut("⌘R").expect("reload");
    assert_eq!(reload.key(), Code::KeyR);
    assert!(reload.modifiers().contains(Modifiers::SUPER));

    for (shortcut, code) in [("⌘[", Code::BracketLeft), ("⌘]", Code::BracketRight)] {
        let accelerator = parse_shortcut(shortcut).expect("history shortcut");
        assert_eq!(accelerator.key(), code);
        assert_eq!(accelerator.modifiers(), Modifiers::SUPER);
    }
}

#[test]
fn parse_shortcut_rejects_unknown_keys() {
    assert!(parse_shortcut("⌘Q").is_none());
    assert!(parse_shortcut("").is_none());
}

#[test]
fn clipboard_edit_actions_skip_native_accelerators() {
    let src = include_str!("macos.rs");
    assert!(src.contains("NativeMenuAction::EditCut"));
    assert!(src.contains("NativeMenuAction::EditCopy"));
    assert!(src.contains("NativeMenuAction::EditPaste"));
    assert!(src.contains("| NativeMenuAction::EditPaste => None"));
}

#[test]
fn window_menu_registers_as_system_windows_menu() {
    let src = include_str!("macos.rs");
    assert!(src.contains("set_as_windows_menu_for_nsapp"));
    assert!(src.contains("set_as_help_menu_for_nsapp"));
    assert!(src.contains("bring_all_to_front"));
}
