use iced::Theme;
use desktop_assets::assets::Icon;
use super::{abbreviated_page_title, content_panel_style, panel_style, resource_header_icons};

#[test]
fn browser_title_keeps_five_characters_and_marks_truncation() {
    assert_eq!(abbreviated_page_title("网页标题"), "网页标题");
    assert_eq!(abbreviated_page_title("五字的标题"), "五字的标题");
    assert_eq!(abbreviated_page_title("订阅及自动续费协议"), "订阅及自动…");
}

#[test]
fn work_resource_surface_uses_the_shared_panel_border_in_both_themes() {
    for theme in [Theme::Dark, Theme::Light] {
        assert_eq!(panel_style(&theme).border, content_panel_style(&theme).border);
    }
}

#[test]
fn work_resource_header_uses_fullscreen_half_screen_and_collapse_icons() {
    assert_eq!(
        resource_header_icons(false),
        [Icon::Fullscreen, Icon::LayoutTextWindow, Icon::LayoutSidebarReverse]
    );
    assert_eq!(
        resource_header_icons(true),
        [Icon::FullscreenExit, Icon::LayoutTextWindow, Icon::LayoutSidebarReverse]
    );
}
