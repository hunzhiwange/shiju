use std::path::PathBuf;

use super::{App, Message};
use crate::app::message::TerminalMessage;
use crate::app::{Shell, TerminalState, TerminalTheme};
use iced::advanced::{clipboard, renderer::Headless};
use iced::{Event, Font, Pixels, Point, Renderer, Size, mouse};
use iced_runtime::user_interface::{Cache, UserInterface};

#[tokio::test(flavor = "multi_thread")]
async fn internal_and_native_drops_target_the_header_or_body() {
    let mut app = App::new().0;
    app.terminal = TerminalState::blank_with_settings(
        true,
        Shell::Bash,
        TerminalTheme::System,
        "monospace".into(),
        15.0,
        300.0,
    );
    app.terminal_project_override = None;
    app.navigation_tabs.project_path = None;
    let tab = app
        .terminal
        .add_terminal_with_command(
            "drop test".into(),
            Some(std::env::temp_dir()),
            "exec cat".into(),
        )
        .expect("PTY");
    let dragged_path = PathBuf::from("/tmp/from tree.txt");
    let native_path = PathBuf::from("/tmp/from file manager.txt");
    app.file_tree_interaction.dragging_file_paths = vec![dragged_path.to_str().unwrap().into()];
    let mut renderer =
        Renderer::new(Font::DEFAULT, Pixels(16.0), Some("tiny-skia")).await.expect("renderer");
    let mut ui = UserInterface::build(
        super::view(&app),
        Size::new(800.0, 300.0),
        Cache::new(),
        &mut renderer,
    );

    for (event, expected) in [
        (Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)), dragged_path),
        (Event::Window(iced::window::Event::FileDropped(native_path.clone())), native_path),
    ] {
        for (y, header) in [(16.0, true), (90.0, false)] {
            let mut messages = Vec::new();
            ui.update(
                std::slice::from_ref(&event),
                mouse::Cursor::Available(Point::new(400.0, y)),
                &mut renderer,
                &mut clipboard::Null,
                &mut messages,
            );
            let drops: Vec<_> = messages
                .into_iter()
                .filter_map(|message| match message {
                    Message::Terminal(terminal) => match *terminal {
                        TerminalMessage::OpenDroppedPaths(_, _, paths) => Some((true, paths)),
                        TerminalMessage::PasteDroppedPaths(id, paths) if id == tab => {
                            Some((false, paths))
                        }
                        _ => None,
                    },
                    _ => None,
                })
                .collect();
            assert_eq!(drops, vec![(header, vec![expected.clone()])]);
        }
    }
    drop(ui);
    app.terminal.close_terminal(tab);
    app.terminal.reap_retired();
}
