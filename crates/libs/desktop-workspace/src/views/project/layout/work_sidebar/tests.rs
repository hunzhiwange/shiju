use desktop_theme::ThemeChrome;
use desktop_ui_controls::glass::{
    ActiveThemeSkin, ChromeDensity, GlassStyle, VisualQualityMode, resolve_glass_tokens,
};
use iced::widget::{button, image};
use iced::{Background, Color, Shadow, Theme};

use super::*;
use crate::views::project::layout::work_sidebar;

fn srgb_channel(c: f32) -> f32 {
    if c <= 0.03928 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
}

fn wcag_luminance(color: Color) -> f32 {
    0.2126 * srgb_channel(color.r) + 0.7152 * srgb_channel(color.g) + 0.0722 * srgb_channel(color.b)
}

fn contrast_ratio(a: Color, b: Color) -> f32 {
    let l1 = wcag_luminance(a);
    let l2 = wcag_luminance(b);
    let (hi, lo) = if l1 >= l2 { (l1, l2) } else { (l2, l1) };
    (hi + 0.05) / (lo + 0.05)
}

fn obsidian_skin() -> ActiveThemeSkin {
    ActiveThemeSkin {
        theme_id: "obsidian-glass".to_string(),
        chrome: ThemeChrome {
            glass_style: Some(GlassStyle::Obsidian),
            hairline_alpha: Some(8),
            chrome_density: Some(ChromeDensity::Balanced),
            ..ThemeChrome::default()
        },
        ..ActiveThemeSkin::default()
    }
}

fn porcelain_skin() -> ActiveThemeSkin {
    ActiveThemeSkin {
        theme_id: "porcelain-glass".to_string(),
        chrome: ThemeChrome {
            glass_style: Some(GlassStyle::Frosted),
            hairline_alpha: Some(8),
            chrome_density: Some(ChromeDensity::Minimal),
            ..ThemeChrome::default()
        },
        ..ActiveThemeSkin::default()
    }
}

#[test]
fn work_sidebar_navigation_matches_reference_grouping_and_icons() {
    assert_eq!(
        work_sidebar::navigation_specs(),
        [
            ("新建任务", Icon::FileEarmarkPlus, None),
            ("智能体", Icon::Robot, None),
            ("项目", Icon::FolderOpen, None),
            ("专家 · 技能 · 连接器", Icon::GearWideConnected, None),
            ("定时任务", Icon::ArrowRepeat, None),
            ("更多", Icon::Grid1x2, Some("知识库 · 应用")),
        ]
    );
    assert_eq!(
        work_sidebar::header_icon_specs(false),
        [
            (Icon::LayoutSidebar, "收起侧边栏"),
            (Icon::ArrowRepeat, "刷新全部任务"),
            (Icon::Grid1x2, "任务池"),
            (Icon::Search, "搜索"),
            (Icon::Funnel, "过滤"),
        ]
    );
    assert_eq!(
        work_sidebar::header_icon_specs(true)[0],
        (Icon::LayoutSidebarReverse, "展开侧边栏")
    );
    assert_eq!(
        work_sidebar::more_menu_item_specs(),
        [
            ("添加网址", Icon::Link45Deg),
            ("知识库", Icon::Journals),
            ("工作流", Icon::GitBranch),
            ("应用中心", Icon::Grid1x2),
            ("数字员工", Icon::Person),
            ("识矩应用", Icon::Grid1x2),
            ("识矩技能", Icon::Star),
            ("识矩知识库", Icon::Journals),
        ]
    );
}

#[test]
fn work_sidebar_surface_is_pale_in_light_theme_and_dark_in_dark_theme() {
    let surface = |theme: &Theme| match work_sidebar::sidebar_style(theme).background {
        Some(Background::Color(color)) => color,
        _ => panic!("work sidebar should have a background"),
    };
    let luminance = |color: Color| 0.2126 * color.r + 0.7152 * color.g + 0.0722 * color.b;

    assert!(luminance(surface(&Theme::Light)) > 0.90);
    assert!(luminance(surface(&Theme::Dark)) < 0.50);
}

#[test]
fn sidebar_style_uses_low_alpha_hairline_without_outer_shadow_and_keeps_reduced_contrast() {
    let obsidian = obsidian_skin();
    let porcelain = porcelain_skin();
    let dark_tokens =
        resolve_glass_tokens(&Theme::Dark, Some(&obsidian), VisualQualityMode::Ultra, false, true);
    let light_tokens = resolve_glass_tokens(
        &Theme::Light,
        Some(&porcelain),
        VisualQualityMode::Ultra,
        false,
        true,
    );

    for tokens in [&dark_tokens, &light_tokens] {
        let style = sidebar_style_with_tokens(tokens);
        assert_eq!(style.border.width, 1.0);
        assert_eq!(style.border.radius.top_left, 0.0);
        assert!(
            style.border.color.a >= 0.05 && style.border.color.a <= 0.10,
            "sidebar hairline alpha should stay within 5%..10%, got {}",
            style.border.color.a
        );
        assert_eq!(style.shadow, Shadow::default());
    }

    for (theme, skin) in [(&Theme::Dark, &obsidian), (&Theme::Light, &porcelain)] {
        let reduced = resolve_glass_tokens(
            theme,
            Some(skin),
            VisualQualityMode::ReducedTransparency,
            true,
            true,
        );
        let style = sidebar_style_with_tokens(&reduced);
        let bg = match style.background {
            Some(Background::Color(color)) => color,
            other => panic!("expected solid color background, got {other:?}"),
        };
        assert_eq!(bg.a, 1.0);
        assert!(style.border.color.a >= 0.16);
        assert_eq!(style.shadow, Shadow::default());
        let ratio = contrast_ratio(reduced.text_primary, bg);
        assert!(
            ratio >= 4.5,
            "ReducedTransparency sidebar primary text contrast must meet AA (>= 4.5), got {ratio:.2}"
        );
    }
}

#[test]
fn sidebar_navigation_and_header_controls_use_transparent_idle_and_rounded_capsules() {
    let obsidian = obsidian_skin();
    let porcelain = porcelain_skin();
    for tokens in [
        resolve_glass_tokens(&Theme::Dark, Some(&obsidian), VisualQualityMode::Ultra, false, true),
        resolve_glass_tokens(
            &Theme::Light,
            Some(&porcelain),
            VisualQualityMode::Ultra,
            false,
            true,
        ),
        resolve_glass_tokens(
            &Theme::Dark,
            Some(&obsidian),
            VisualQualityMode::ReducedTransparency,
            false,
            false,
        ),
    ] {
        let nav_idle = navigation_button_style_with_tokens(&tokens, button::Status::Active);
        assert!(nav_idle.background.is_none());
        assert_eq!(nav_idle.border.width, 0.0);

        let nav_hover = navigation_button_style_with_tokens(&tokens, button::Status::Hovered);
        assert_eq!(nav_hover.background, Some(Background::Color(tokens.sidebar_hover_pill)));
        assert!((8.0..=10.0).contains(&nav_hover.border.radius.top_left));

        let nav_selected =
            navigation_selection_style_with_tokens(&tokens, button::Status::Active, true);
        assert_eq!(nav_selected.background, Some(Background::Color(tokens.sidebar_active_pill)));
        assert_eq!(nav_selected.border.width, 0.0);
        assert!((8.0..=10.0).contains(&nav_selected.border.radius.top_left));

        let hdr_idle = header_control_style_with_tokens(&tokens, false, button::Status::Active);
        assert!(hdr_idle.background.is_none());

        let hdr_hover = header_control_style_with_tokens(&tokens, false, button::Status::Hovered);
        assert_eq!(hdr_hover.background, Some(Background::Color(tokens.sidebar_hover_pill)));

        let hdr_active = header_control_style_with_tokens(&tokens, true, button::Status::Active);
        assert_eq!(hdr_active.background, Some(Background::Color(tokens.sidebar_active_pill)));

        let tab_selected = sidebar_tab_style_with_tokens(&tokens, true, button::Status::Active);
        assert_eq!(tab_selected.background, Some(Background::Color(tokens.sidebar_active_pill)));
        assert_eq!(tab_selected.border.width, 0.0);

        let space_selected = space_row_style_with_tokens(&tokens, true);
        assert_eq!(space_selected.background, Some(Background::Color(tokens.sidebar_active_pill)));
        assert_eq!(space_selected.border.width, 0.0);
    }
}

#[test]
fn effective_sidebar_fade_px_handles_presets_reduced_mode_and_invalid_values() {
    let balanced = resolve_glass_tokens(
        &Theme::Dark,
        Some(&obsidian_skin()),
        VisualQualityMode::Balanced,
        false,
        false,
    );
    assert_eq!(effective_sidebar_fade_px(&balanced), 36.0);

    let minimal = resolve_glass_tokens(
        &Theme::Light,
        Some(&porcelain_skin()),
        VisualQualityMode::Ultra,
        false,
        true,
    );
    assert_eq!(effective_sidebar_fade_px(&minimal), 42.0);

    let reduced = resolve_glass_tokens(
        &Theme::Dark,
        Some(&obsidian_skin()),
        VisualQualityMode::ReducedTransparency,
        true,
        false,
    );
    let reduced_fade = effective_sidebar_fade_px(&reduced);
    assert!(reduced_fade > 0.0 && reduced_fade <= 48.0);

    let mut invalid = balanced.clone();
    invalid.sidebar_fade_px = 0.0;
    assert_eq!(effective_sidebar_fade_px(&invalid), 0.0);
    invalid.sidebar_fade_px = -10.0;
    assert_eq!(effective_sidebar_fade_px(&invalid), 0.0);
    invalid.sidebar_fade_px = f32::NAN;
    assert_eq!(effective_sidebar_fade_px(&invalid), 0.0);
    invalid.sidebar_fade_px = 96.0;
    assert_eq!(effective_sidebar_fade_px(&invalid), 48.0);
}

#[test]
fn view_with_glass_builds_with_edge_fade_sidebar_bg_and_reduced_transparency() {
    let custom_sections = CustomSectionsCatalog::default();
    let loading = std::collections::HashSet::new();
    let empty_model = WorkSidebarModel {
        tasks: vec![],
        task_groups: vec![],
        task_hidden_count: 0,
        task_total: 0,
        spaces: vec![],
        space_groups: vec![],
        space_total: 0,
    };
    let make_input = |collapsed: bool| ViewInput {
        navigation_page: Some(NavigationPage::Home),
        desktop_locale: config_ui::DesktopLocale::SimplifiedChinese,
        recent_projects: &[],
        recent_projects_edits: &[],
        project_sessions_loading: &loading,
        work_sidebar_collapsed: collapsed,
        work_sidebar_more_open: false,
        work_sidebar_filter_open: false,
        work_sidebar_project_nav_hovered: false,
        work_sidebar_filter_scope: WorkSidebarFilterScope::All,
        work_sidebar_filter_status: WorkSidebarFilterStatus::All,
        work_sidebar_filter_time: WorkSidebarFilterTime::All,
        work_sidebar_tab: WorkSidebarTab::Tasks,
        work_sidebar_width: 280.0,
        new_session_creating: false,
        custom_sections: &custom_sections,
        custom_section_menu: None,
        custom_section_drag: None,
    };

    let bg_handle = image::Handle::from_rgba(1, 1, vec![18, 20, 26, 255]);
    let obsidian_ultra = resolve_glass_tokens(
        &Theme::Dark,
        Some(&obsidian_skin()),
        VisualQualityMode::Ultra,
        false,
        true,
    );
    let reduced = resolve_glass_tokens(
        &Theme::Dark,
        Some(&obsidian_skin()),
        VisualQualityMode::ReducedTransparency,
        true,
        false,
    );
    let porcelain_ultra = resolve_glass_tokens(
        &Theme::Light,
        Some(&porcelain_skin()),
        VisualQualityMode::Ultra,
        false,
        true,
    );

    let with_bg = view_with_glass(
        &make_input(false),
        &empty_model,
        None,
        &|_| unreachable!("empty task list"),
        &|_| unreachable!("empty space list"),
        SidebarGlassOptions {
            glass_tokens: Some(&obsidian_ultra),
            sidebar_bg: Some(bg_handle.clone()),
        },
        |msg| msg,
    );
    std::hint::black_box(with_bg);

    let reduced_view = view_with_glass(
        &make_input(false),
        &empty_model,
        None,
        &|_| unreachable!("empty task list"),
        &|_| unreachable!("empty space list"),
        SidebarGlassOptions { glass_tokens: Some(&reduced), sidebar_bg: Some(bg_handle) },
        |msg| msg,
    );
    std::hint::black_box(reduced_view);

    let collapsed_light = view_with_glass(
        &make_input(true),
        &empty_model,
        None,
        &|_| unreachable!("empty task list"),
        &|_| unreachable!("empty space list"),
        SidebarGlassOptions { glass_tokens: Some(&porcelain_ultra), sidebar_bg: None },
        |msg| msg,
    );
    std::hint::black_box(collapsed_light);
}
