use super::header_tabs::*;
use iced::widget::button;
use iced::{Background, Color, Point, Theme};
fn style_background(style: &button::Style) -> Option<Color> {
    match &style.background {
        Some(Background::Color(color)) => Some(*color),
        None => None,
        _ => panic!("expected a solid color background"),
    }
}

#[test]
fn overflow_reserves_room_for_the_active_tab_and_controls() {
    let widths = [100.0, 100.0, 100.0];
    assert_eq!(visible_tab_widths(&widths, Some(2), 340.0, true), (vec![Some(100.0); 3], true),);
    assert_eq!(
        visible_tab_widths(&widths, Some(2), 268.0, true),
        (vec![Some(100.0), None, Some(100.0)], true),
    );
    assert_eq!(
        visible_tab_widths(&widths, Some(2), 130.0, true),
        (vec![None, None, Some(66.0)], true),
    );
    assert_eq!(visible_tab_widths(&widths, Some(2), 50.0, true), (vec![None, None, None], false),);
    assert_eq!(
        visible_tab_widths(&widths, Some(2), 240.0, false),
        (vec![Some(100.0), None, Some(100.0)], false),
    );
}

#[test]
fn a_single_long_tab_uses_the_remaining_width() {
    assert_eq!(visible_tab_widths(&[200.0], Some(0), 120.0, true), (vec![Some(88.0)], true));
    assert_eq!(visible_tab_widths(&[], None, 10.0, true), (vec![], true));
}

#[tokio::test]
async fn overflow_closes_the_target_file_without_selecting_it() {
    use iced::advanced::{clipboard, renderer::Headless};
    use iced::{Event, Font, Pixels, Renderer, Size, mouse};
    use iced_runtime::UserInterface;

    let mut renderer =
        <Renderer as Headless>::new(Font::DEFAULT, Pixels(16.0), Some("tiny-skia")).await.unwrap();
    let paths = ["a/shared-document.rs", "b/shared-document.rs", "c/shared-document.rs"];
    // Only the active file fits. The two hidden files have the same display name.
    for (x, expected) in [(90.0, ("select", 1)), (263.0, ("close", 1))] {
        let tabs = paths
            .iter()
            .enumerate()
            .map(|(key, &path)| FileTab {
                key,
                title: "shared-document.rs",
                path,
                selected: key == 2,
                select: ("select", key),
                close: ("close", key),
            })
            .collect();
        let i18n = desktop_i18n::I18n::new(config_ui::DesktopLocale::SimplifiedChinese);
        let strip = file_tab_strip(tabs, Some(("open", 0)), i18n, |_, tab| tab);
        let mut ui = UserInterface::build(
            strip,
            Size::new(300.0, 240.0),
            Default::default(),
            &mut renderer,
        );
        let mut messages = Vec::new();
        // This y-coordinate checks that the second row is reachable at the compact spacing.
        for point in [Point::new(286.0, 15.0), Point::new(x, 78.0)] {
            ui.update(
                &[
                    Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
                    Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
                ],
                mouse::Cursor::Available(point),
                &mut renderer,
                &mut clipboard::Null,
                &mut messages,
            );
        }
        assert_eq!(messages, [expected]);
    }
}

#[test]
fn tab_selection_matches_only_the_active_path() {
    assert!(tab_is_selected(Some("/tmp/a.rs"), "/tmp/a.rs"));
    assert!(!tab_is_selected(Some("/tmp/b.rs"), "/tmp/a.rs"));
    assert!(!tab_is_selected(None, "/tmp/a.rs"));
}
#[test]
fn tab_context_menu_matches_only_the_target_path() {
    assert!(tab_context_menu_matches(Some("/tmp/a.rs"), "/tmp/a.rs"));
    assert!(!tab_context_menu_matches(Some("/tmp/b.rs"), "/tmp/a.rs"));
    assert!(!tab_context_menu_matches(None, "/tmp/a.rs"));
}
#[test]
fn tab_menu_anchor_defaults_to_origin_and_preserves_position() {
    assert_eq!(tab_menu_anchor(None), Point::ORIGIN);
    assert_eq!(tab_menu_anchor(Some(Point::new(12.0, 24.0))), Point::new(12.0, 24.0));
}
#[test]
fn close_button_style_changes_background_by_status() {
    let theme = Theme::Light;
    let active = close_button_style(&theme, button::Status::Active);
    let hovered = close_button_style(&theme, button::Status::Hovered);
    let pressed = close_button_style(&theme, button::Status::Pressed);

    assert_eq!(style_background(&active), None);
    assert_eq!(style_background(&hovered).map(|color| color.a), Some(0.10));
    assert_eq!(style_background(&pressed).map(|color| color.a), Some(0.18));
    assert_eq!(active.text_color, theme.palette().text);
    assert_eq!(active.border.width, 0.0);
    assert_eq!(active.border.color, Color::TRANSPARENT);
}
#[test]
fn tab_button_style_handles_light_theme_selection_and_pointer_states() {
    let theme = Theme::Light;
    let unselected = tab_button_style(&theme, button::Status::Active, false);
    let selected = tab_button_style(&theme, button::Status::Active, true);
    let hovered = tab_button_style(&theme, button::Status::Hovered, false);
    let pressed = tab_button_style(&theme, button::Status::Pressed, false);

    assert_eq!(style_background(&unselected), None);
    assert_eq!(style_background(&selected).map(|color| color.a), Some(0.18));
    assert_eq!(style_background(&hovered).map(|color| color.a), Some(0.10));
    assert_eq!(style_background(&pressed), style_background(&selected));
    assert_eq!(selected.text_color, theme.palette().text);
    assert_eq!(selected.border.color, Color::TRANSPARENT);
}
#[test]
fn tab_button_style_uses_dark_theme_surface_tones() {
    let theme = Theme::Dark;
    let palette = theme.extended_palette();
    let selected = tab_button_style(&theme, button::Status::Active, true);
    let hovered = tab_button_style(&theme, button::Status::Hovered, false);

    assert_eq!(
        style_background(&selected),
        Some(palette.background.strong.color.scale_alpha(0.95))
    );
    assert_eq!(style_background(&hovered), Some(palette.background.strong.color.scale_alpha(0.8)));
    assert_ne!(style_background(&selected), style_background(&hovered));
}
