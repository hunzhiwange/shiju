use super::{
    abbreviated_page_title, panel_style, resource_header_icons, work_resources_panel_style,
};
use desktop_assets::assets::Icon;
use iced::Theme;

#[test]
fn browser_title_keeps_five_characters_and_marks_truncation() {
    assert_eq!(abbreviated_page_title("网页标题"), "网页标题");
    assert_eq!(abbreviated_page_title("五字的标题"), "五字的标题");
    assert_eq!(abbreviated_page_title("订阅及自动续费协议"), "订阅及自动…");
}

#[test]
fn work_resource_surface_uses_hairline_border_in_both_themes() {
    for theme in [Theme::Dark, Theme::Light] {
        let style = panel_style(&theme);
        assert_eq!(style.border, work_resources_panel_style(&theme).border);
        assert_eq!(style.border.width, 1.0);
        assert!(style.border.color.a > 0.04 && style.border.color.a <= 0.12);
    }
}

#[test]
fn work_resource_header_uses_half_screen_fullscreen_and_collapse_icons() {
    assert_eq!(
        resource_header_icons(false),
        [Icon::LayoutTextWindow, Icon::Fullscreen, Icon::LayoutSidebarReverse]
    );
    assert_eq!(
        resource_header_icons(true),
        [Icon::LayoutTextWindow, Icon::FullscreenExit, Icon::LayoutSidebarReverse]
    );
}
