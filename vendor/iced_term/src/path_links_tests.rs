use super::path_in_line;
use crate::actions::{Action, ResolvedLink};
use crate::backend::{Backend, Command, LinkAction};
use alacritty_terminal::index::{Column, Line, Point};
use iced_core::Size;
use tokio::sync::mpsc;

#[test]
fn recognizes_packaging_and_compiler_paths() {
    for (line, hit, expected) in [
        (
            "--prepared:/tmp/ShiJu Computer Use.app",
            "Computer",
            "/tmp/ShiJu Computer Use.app",
        ),
        (
            "target-dir/osx/ShiJu Computer Use.app: valid on disk",
            "Use.app",
            "target-dir/osx/ShiJu Computer Use.app",
        ),
        (
            "Done! App bundle is ready at: target-dir/osx/ShiJu.app",
            "bundle is",
            "",
        ),
        (
            "Done! App bundle is ready at: target-dir/osx/ShiJu.app",
            "ShiJu",
            "target-dir/osx/ShiJu.app",
        ),
        (
            "You can run it with: open \"target-dir/中文 目录/ShiJu.app\"",
            "目录",
            "target-dir/中文 目录/ShiJu.app",
        ),
        (
            "  --> crates/ui/src/main.rs:155:15",
            "main.rs",
            "crates/ui/src/main.rs",
        ),
        (
            "See ~/Documents/notes.md, next",
            "notes",
            "~/Documents/notes.md",
        ),
        ("choose a / b", "/", ""),
        ("read 配置.yaml", "配置", "配置.yaml"),
        ("open \"Data 接口.csv\"", "接口", "Data 接口.csv"),
        ("error main.go:20:5", "main", "main.go"),
        ("version 1.23.4", "23", ""),
        ("email user@example.org", "user", ""),
    ] {
        let range = path_in_line(line, line.find(hit).unwrap());
        assert_eq!(range.map_or("", |range| &line[range]), expected, "{line}");
    }
}

#[test]
fn resolves_wrapped_grid_paths_and_rechecks_the_click_position() {
    let (sender, _receiver) = mpsc::channel(16);
    let mut backend = Backend::attach(sender, None, Size::new(1.0, 1.0));
    backend.handle(Command::Resize(Some(Size::new(18.0, 8.0)), None));
    backend.feed_output(
        b"--validated:/tmp/ShiJu Computer Use.app\r\nplain",
        false,
    );

    backend.sync();
    let path_cell = Point::new(Line(1), Column(8));
    backend.handle(Command::ProcessLink(LinkAction::Hover, path_cell));
    let range = backend
        .renderable_content()
        .hovered_hyperlink
        .as_ref()
        .unwrap();
    assert_eq!(*range.start(), Point::new(Line(0), Column(12)));
    assert_eq!(range.end().line, Line(2));
    assert_eq!(
        backend.handle(Command::ProcessLink(
            LinkAction::Open,
            Point::new(Line(3), Column(0))
        )),
        Action::Ignore,
    );
    assert_eq!(
        backend.handle(Command::ProcessLink(LinkAction::Open, path_cell)),
        Action::OpenPath("/tmp/ShiJu Computer Use.app".to_owned()),
    );
}

#[test]
fn stops_hovered_urls_before_cjk_remarks_and_unclosed_parentheses() {
    for line in [
        "仓库：https://github.com/openclaw/openclaw（直接拿里面的 apps/ios 和 apps/android 两个目录）",
        "仓库：https://github.com/openclaw/openclaw(直接拿里面的 apps/ios 和 apps/android 两个目录)",
    ] {
        let (sender, _receiver) = mpsc::channel(16);
        let mut backend = Backend::attach(sender, None, Size::new(1.0, 1.0));
        backend.handle(Command::Resize(Some(Size::new(120.0, 8.0)), None));
        backend.feed_output(line.as_bytes(), false);
        backend.sync();

        backend.handle(Command::ProcessLink(
            LinkAction::Hover,
            Point::new(Line(0), Column(10)),
        ));
        assert_eq!(
            backend.renderable_content().hovered_hyperlink,
            Some(Point::new(Line(0), Column(6))..=Point::new(Line(0), Column(41))),
            "{line}",
        );

        backend.handle(Command::ProcessLink(
            LinkAction::Hover,
            Point::new(Line(0), Column(44)),
        ));
        assert_eq!(
            backend.renderable_content().hovered_hyperlink,
            None,
            "{line}",
        );
    }
}

#[test]
fn resolves_tui_underlined_wrapped_paths_and_osc8_hyperlinks() {
    let (sender, _receiver) = mpsc::channel(16);
    let mut backend = Backend::attach(sender, None, Size::new(1.0, 1.0));
    backend.handle(Command::Resize(Some(Size::new(96.0, 10.0)), None));
    let output = concat!(
        "  有声成片：\x1b[34;4mtarget/movies/peppa_ep3_dinosaur_puddle/film.mp4\x1b[0m、",
        "\x1b[34;4mtarget/movies/peppa_ep3_dinosa\x1b[0m\r\n",
        "  \x1b[34;4mur_puddle/dialogue.srt\x1b[0m、",
        "\x1b]8;;file:///repo/examples/peppa_dinosaur_puddle.json#L12\x07\x1b[34;4mpeppa.json\x1b[0m\x1b]8;;\x07\r\n",
        "  --> crates/ui/src/main.rs:155:15",
    );
    backend.feed_output(output.as_bytes(), false);
    backend.sync();

    assert_eq!(
        backend.link_at_position(16.5, 0.5),
        Some(ResolvedLink::Path(
            "target/movies/peppa_ep3_dinosaur_puddle/film.mp4".into()
        )),
    );
    for (x, y) in [(70.5, 0.5), (6.5, 1.5)] {
        assert_eq!(
            backend.link_at_position(x, y),
            Some(ResolvedLink::Path(
                "target/movies/peppa_ep3_dinosaur_puddle/dialogue.srt".into()
            )),
        );
    }
    assert_eq!(
        backend.link_at_position(28.5, 1.5),
        Some(ResolvedLink::Path(
            "file:///repo/examples/peppa_dinosaur_puddle.json#L12".into()
        )),
    );
    for x in [12.5, 29.5] {
        assert_eq!(
            backend.link_at_position(x, 2.5),
            Some(ResolvedLink::Path(
                "crates/ui/src/main.rs:155:15".into()
            )),
        );
    }
}
