use super::*;
use iced::Color;
use iced::advanced::Renderer as _;
use iced::advanced::renderer::Headless;

#[tokio::test]
async fn two_line_label_reserves_two_lines_and_ellipsizes_only_overflow() {
    let renderer =
        <Renderer as Headless>::new(Font::DEFAULT, Pixels(16.0), Some("tiny-skia")).await.unwrap();
    let limits = layout::Limits::new(Size::ZERO, Size::new(232.0, 100.0));
    let mut tree = widget::Tree::empty();
    for (value, truncated) in [
        ("简短说明".to_owned(), false),
        ("第一行\nSecond line".to_owned(), false),
        ("第一行\nSecond line\n第三行".to_owned(), true),
        ("技能描述 Mixed text ".repeat(12), true),
        ("long_identifier".repeat(12), true),
    ] {
        let mut label = TwoLineLabel::new(value.clone(), 12.0);
        tree.diff(&label as &dyn Widget<(), Theme, Renderer>);
        let node = <TwoLineLabel as Widget<(), Theme, Renderer>>::layout(
            &mut label, &mut tree, &renderer, &limits,
        );
        let paragraph = &tree.state.downcast_ref::<State>().paragraph;
        let buffer = paragraph.buffer();
        assert_eq!(
            node.size().height,
            2.0 * f32::from(text::LineHeight::default().to_absolute(label.size))
        );
        assert!(paragraph.min_width() <= node.size().width);
        assert!(buffer.layout_runs().count() <= 2);
        let visible = buffer.lines.iter().map(|line| line.text()).collect::<Vec<_>>().join("\n");
        if truncated {
            assert_eq!(buffer.layout_runs().count(), 2);
            assert!(visible.ends_with('…'));
            assert!(value.starts_with(visible.trim_end_matches('…')));
        } else {
            assert_eq!(visible, value);
        }
    }
}

#[tokio::test]
async fn sidebar_label_renders_multiline_titles_on_one_line_and_ellipsizes_to_fit() {
    let mut renderer =
        <Renderer as Headless>::new(Font::DEFAULT, Pixels(16.0), Some("tiny-skia")).await.unwrap();
    let mut label = SingleLineLabel::new("中文任务\r\nMixed title\u{2028}下一步".to_owned(), 13.0)
        .font(Font { weight: iced::font::Weight::Bold, ..Font::DEFAULT });
    let mut tree = widget::Tree::new(&label as &dyn Widget<(), Theme, Renderer>);

    for (width, theme) in [(240.0, Theme::Light), (72.0, Theme::Dark)] {
        let viewport = Rectangle::with_size(Size::new(width, 32.0));
        renderer.reset(viewport);
        let limits = layout::Limits::new(Size::ZERO, viewport.size());
        let node = <SingleLineLabel as Widget<(), Theme, Renderer>>::layout(
            &mut label, &mut tree, &renderer, &limits,
        );
        let paragraph = &tree.state.downcast_ref::<State>().paragraph;
        let lines = &paragraph.buffer().lines;
        assert_eq!(lines.len(), 1);
        assert!(paragraph.min_width() <= width);
        if theme == Theme::Light {
            assert_eq!(lines[0].text(), "中文任务 Mixed title 下一步");
        } else {
            assert!(lines[0].text().ends_with('…'));
        }
        assert_eq!(
            node.size().height,
            f32::from(text::LineHeight::default().to_absolute(label.size))
        );

        <SingleLineLabel as Widget<(), Theme, Renderer>>::draw(
            &label,
            &tree,
            &mut renderer,
            &theme,
            &renderer::Style { text_color: theme.palette().text },
            Layout::new(&node),
            mouse::Cursor::Unavailable,
            &viewport,
        );
        let background = if theme == Theme::Light { Color::WHITE } else { Color::BLACK };
        let pixels = renderer.screenshot(Size::new(width as u32, 32), 1.0, background);
        assert!(pixels.as_chunks::<4>().0.iter().any(|pixel| pixel != &pixels[..4]));
    }
}

#[tokio::test]
async fn overflow_tooltip_tracks_available_width_and_stays_above_label() {
    use iced::advanced::{Shell, clipboard};

    let renderer =
        <Renderer as Headless>::new(Font::DEFAULT, Pixels(16.0), Some("tiny-skia")).await.unwrap();
    let viewport = Rectangle::with_size(Size::new(640.0, 240.0));
    let mut label: Element<'_, ()> =
        SingleLineLabel::new("项目名称 example".into(), 16.0).overflow_tooltip(true).into();
    let mut tree = widget::Tree::new(&label);
    for (width, truncated) in [(300.0, false), (48.0, true), (300.0, false)] {
        let limits = layout::Limits::new(Size::ZERO, Size::new(width, 60.0));
        let node = label.as_widget_mut().layout(&mut tree, &renderer, &limits);
        let layout = Layout::with_offset(iced::Vector::new(0.0, 56.0), &node);
        let position = iced::Point::new(12.0, 60.0);
        label.as_widget_mut().update(
            &mut tree,
            &iced::Event::Mouse(mouse::Event::CursorMoved { position }),
            layout,
            mouse::Cursor::Available(position),
            &renderer,
            &mut clipboard::Null,
            &mut Shell::new(&mut Vec::new()),
            &viewport,
        );
        let overlay = label.as_widget_mut().overlay(
            &mut tree,
            layout,
            &renderer,
            &viewport,
            iced::Vector::ZERO,
        );
        assert_eq!(overlay.is_some(), truncated);
        if let Some(mut overlay) = overlay {
            let bounds = overlay.as_overlay_mut().layout(&renderer, viewport.size()).bounds();
            assert!(bounds.height > 0.0);
            assert!(bounds.y + bounds.height <= layout.bounds().y - 8.0);
        }
    }
}
