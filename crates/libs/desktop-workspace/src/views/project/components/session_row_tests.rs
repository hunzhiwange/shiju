use super::*;
use iced::advanced::{Layout, layout, renderer::Headless, widget::Tree};
use iced::{Font, Pixels, Size, Theme, mouse};
#[tokio::test]
async fn running_indicator_rotates_around_a_centered_breathing_dot() {
    use iced::Rectangle;
    use iced::advanced::renderer::{Renderer as _, Style};

    let mut renderer =
        iced::Renderer::new(Font::DEFAULT, Pixels(16.0), Some("tiny-skia")).await.unwrap();
    let size = Size::new(STATUS_SIZE, STATUS_SIZE);
    let viewport = Rectangle::with_size(size);
    let limits = layout::Limits::new(Size::ZERO, size);
    const SCALE: u32 = 4;
    let pixels = STATUS_SIZE as u32 * SCALE;

    for theme in [Theme::Light, Theme::Dark] {
        let mut render = |frame, breathe| {
            let mut indicator = running_indicator::<Message>(frame, breathe);
            let mut tree = Tree::new(indicator.as_widget());
            let node = indicator.as_widget_mut().layout(&mut tree, &renderer, &limits);
            assert_eq!(node.size(), size);
            renderer.reset(viewport);
            indicator.as_widget().draw(
                &tree,
                &mut renderer,
                &theme,
                &Style::default(),
                Layout::new(&node),
                mouse::Cursor::Unavailable,
                &viewport,
            );
            renderer.screenshot(Size::new(pixels, pixels), SCALE as f32, theme.palette().background)
        };
        let contracted = render(0, 0.0);
        let expanded = render(RUNNING_RING_FRAMES / 2, 1.0);
        let contrast = |image: &[u8], x, y| {
            let offset = ((y * pixels + x) * 4) as usize;
            let background = &image[..3];
            image[offset..offset + 3]
                .iter()
                .zip(background)
                .map(|(channel, background)| u32::from(channel.abs_diff(*background)))
                .sum::<u32>()
        };
        let center = pixels / 2;
        let ring_radius = 22;
        let top = |image: &[u8]| contrast(image, center, center - ring_radius);
        let bottom = |image: &[u8]| contrast(image, center, center + ring_radius);
        assert!(top(&contracted) < bottom(&contracted));
        assert!(top(&expanded) > bottom(&expanded));
        for image in [&contracted, &expanded] {
            assert!(contrast(image, center, center) > 0);
            assert_eq!(contrast(image, center - 16, center), 0);
        }
        assert_eq!(contrast(&contracted, center + 12, center), 0);
        assert!(contrast(&expanded, center + 12, center) > 0);
    }
}

#[test]
fn session_agent_description_distinguishes_native_and_acp_bindings() {
    let i18n = desktop_i18n::I18n::new(config_ui::DesktopLocale::SimplifiedChinese);
    assert_eq!(super::agent_description(i18n, None, None, None), "识矩原生");
    assert_eq!(
        super::agent_description(i18n, Some("reviewer"), Some("代码审查"), None),
        "代码审查 · 识矩原生"
    );
    assert_eq!(
        super::agent_description(i18n, Some("reviewer"), Some("代码审查"), Some("codex")),
        "代码审查 · ACP · codex"
    );
}

#[tokio::test]
async fn session_hover_details_shape_chinese_workspace_and_agents_in_both_themes() {
    let i18n = desktop_i18n::I18n::new(config_ui::DesktopLocale::SimplifiedChinese);
    let details = SessionRowDetails {
        title: "检查悬浮详情".into(),
        directory: "/项目/工作区".into(),
        updated: 0,
        project: "示例项目".into(),
        project_id: "project".into(),
        created: 0,
        changes: None,
        pending: false,
    };
    let size = Size::new(320.0, 360.0);
    let mut renderer =
        <iced::Renderer as Headless>::new(Font::DEFAULT, Pixels(16.0), Some("tiny-skia"))
            .await
            .unwrap();
    for theme in [Theme::Light, Theme::Dark] {
        for workspace in [Some(true), Some(false), None] {
            let mut element = super::details_card(
                i18n,
                workspace,
                "审查智能体 · ACP · codex".into(),
                details.title.clone(),
                &details,
                SessionRowStatus::Idle,
                "刚刚",
            );
            let mut tree = Tree::new(element.as_widget());
            let node = element.as_widget_mut().layout(
                &mut tree,
                &renderer,
                &layout::Limits::new(Size::ZERO, size),
            );
            element.as_widget().draw(
                &tree,
                &mut renderer,
                &theme,
                &iced::advanced::renderer::Style { text_color: theme.palette().text },
                Layout::new(&node),
                mouse::Cursor::Unavailable,
                &iced::Rectangle::with_size(size),
            );
            assert!(
                !renderer
                    .screenshot(Size::new(320, 360), 1.0, theme.palette().background)
                    .is_empty()
            );
        }
    }
}

#[tokio::test]
async fn needs_confirmation_takes_precedence_over_running_and_renders_indicator_and_details() {
    assert_eq!(
        SessionRowStatus::from_activity_with_confirmation(true, true, 3, true),
        SessionRowStatus::NeedsConfirmation
    );
    assert_eq!(
        SessionRowStatus::from_activity_with_confirmation(true, false, 0, false),
        SessionRowStatus::NeedsConfirmation
    );
    assert_eq!(
        SessionRowStatus::from_activity_with_confirmation(false, true, 0, false),
        SessionRowStatus::Running
    );

    let i18n = desktop_i18n::I18n::new(config_ui::DesktopLocale::SimplifiedChinese);
    let details = SessionRowDetails {
        title: "等待问答确认".into(),
        directory: "/项目/工作区".into(),
        updated: 0,
        project: "示例项目".into(),
        project_id: "project".into(),
        created: 0,
        changes: None,
        pending: false,
    };
    let size = Size::new(320.0, 360.0);
    let mut renderer =
        <iced::Renderer as Headless>::new(Font::DEFAULT, Pixels(16.0), Some("tiny-skia"))
            .await
            .unwrap();
    for theme in [Theme::Light, Theme::Dark] {
        let mut indicator = super::confirmation_indicator::<Message>(0.5);
        let mut ind_tree = Tree::new(indicator.as_widget());
        let ind_node = indicator.as_widget_mut().layout(
            &mut ind_tree,
            &renderer,
            &layout::Limits::new(Size::ZERO, Size::new(STATUS_SIZE, STATUS_SIZE)),
        );
        assert_eq!(ind_node.size(), Size::new(STATUS_SIZE, STATUS_SIZE));

        let mut card = super::details_card(
            i18n,
            Some(true),
            "识矩原生".into(),
            details.title.clone(),
            &details,
            SessionRowStatus::NeedsConfirmation,
            "刚刚",
        );
        let mut tree = Tree::new(card.as_widget());
        let node = card.as_widget_mut().layout(
            &mut tree,
            &renderer,
            &layout::Limits::new(Size::ZERO, size),
        );
        card.as_widget().draw(
            &tree,
            &mut renderer,
            &theme,
            &iced::advanced::renderer::Style { text_color: theme.palette().text },
            Layout::new(&node),
            mouse::Cursor::Unavailable,
            &iced::Rectangle::with_size(size),
        );
        assert!(
            !renderer.screenshot(Size::new(320, 360), 1.0, theme.palette().background).is_empty()
        );
    }
}

#[test]
fn session_row_button_style_with_tokens_uses_capsule_pills_without_border() {
    use desktop_theme::ThemeChrome;
    use desktop_ui_controls::glass::{
        ActiveThemeSkin, GlassStyle, VisualQualityMode, resolve_glass_tokens,
    };

    let skin = ActiveThemeSkin {
        theme_id: "obsidian-glass".to_string(),
        chrome: ThemeChrome { glass_style: Some(GlassStyle::Obsidian), ..ThemeChrome::default() },
        ..ActiveThemeSkin::default()
    };

    for (theme, quality) in [
        (Theme::Dark, VisualQualityMode::Ultra),
        (Theme::Light, VisualQualityMode::Balanced),
        (Theme::Dark, VisualQualityMode::ReducedTransparency),
        (Theme::Light, VisualQualityMode::ReducedTransparency),
    ] {
        let tokens = resolve_glass_tokens(&theme, Some(&skin), quality, false, false);
        let idle = session_row_button_style_with_tokens(&tokens, false, button::Status::Active);
        let hovered = session_row_button_style_with_tokens(&tokens, false, button::Status::Hovered);
        let selected = session_row_button_style_with_tokens(&tokens, true, button::Status::Active);
        let pressed = session_row_button_style_with_tokens(&tokens, false, button::Status::Pressed);

        assert_eq!(idle.background, Some(Background::Color(Color::TRANSPARENT)));
        assert_eq!(hovered.background, Some(Background::Color(tokens.sidebar_hover_pill)));
        assert_eq!(selected.background, Some(Background::Color(tokens.sidebar_active_pill)));
        assert_eq!(pressed.background, Some(Background::Color(tokens.sidebar_active_pill)));
        for style in [idle, hovered, selected, pressed] {
            assert_eq!(style.border.width, 0.0);
            assert!((8.0..=10.0).contains(&style.border.radius.top_left));
        }
    }
}

#[test]
fn session_row_with_tokens_builds_relative_timestamps_and_all_statuses() {
    use desktop_ui_controls::glass::{VisualQualityMode, resolve_glass_tokens};

    let details = SessionRowDetails {
        title: "玻璃侧边栏会话行".into(),
        directory: "/workspace/shiju".into(),
        updated: 1_790_000_000_000,
        project: "ShiJu".into(),
        project_id: "proj".into(),
        created: 1_789_000_000_000,
        changes: Some((8, 2)),
        pending: false,
    };

    for (theme, quality, relative) in [
        (Theme::Dark, VisualQualityMode::Ultra, "13d"),
        (Theme::Light, VisualQualityMode::Balanced, "5 分钟前"),
        (Theme::Dark, VisualQualityMode::ReducedTransparency, "刚刚"),
    ] {
        let tokens = resolve_glass_tokens(&theme, None, quality, false, false);
        let input = Input {
            desktop_locale: config_ui::DesktopLocale::SimplifiedChinese,
            active: relative == "13d",
            title: details.title.clone(),
            pinned: relative == "13d",
            status_animation_frame: 2,
            menu_open: false,
            workspace_kind: Some(true),
            agent: "识矩原生".into(),
            relative: relative.into(),
        };
        for status in [
            SessionRowStatus::Idle,
            SessionRowStatus::Running,
            SessionRowStatus::Queued(2),
            SessionRowStatus::Updated,
            SessionRowStatus::NeedsConfirmation,
        ] {
            let row = session_row_with_tokens(
                &input,
                "sess-1",
                &details,
                status,
                Message::Open,
                Some(&tokens),
            );
            std::hint::black_box(row);
        }
    }
}

#[tokio::test]
async fn wechat_centers_avatar_and_two_lines_in_the_session_button() {
    let renderer =
        iced::Renderer::new(Font::DEFAULT, Pixels(15.0), Some("tiny-skia")).await.unwrap();
    let details = SessionRowDetails {
        title: "投递任务".into(),
        directory: "/workspace".into(),
        updated: 1,
        project: "ShiJu".into(),
        project_id: "project".into(),
        created: 1,
        changes: None,
        pending: false,
    };
    let input = Input {
        desktop_locale: config_ui::DesktopLocale::SimplifiedChinese,
        active: true,
        title: details.title.clone(),
        pinned: false,
        status_animation_frame: 0,
        menu_open: true,
        workspace_kind: None,
        agent: String::new(),
        relative: "1h".into(),
    };
    let mut view = session_row_with_project_icon_and_tokens(
        &input,
        "session",
        &details,
        SessionRowStatus::Idle,
        Message::Open,
        None,
        None,
        true,
    );
    let limits = layout::Limits::new(Size::ZERO, Size::new(260.0, 100.0));
    let mut tree = Tree::new(view.as_widget());
    let node = view.as_widget_mut().layout(&mut tree, &renderer, &limits);
    let button = Layout::new(&node);
    let row = button.children().next().unwrap();
    assert_eq!(row.children().count(), 2);
    for child in row.children() {
        assert!((child.bounds().center_y() - button.bounds().center_y()).abs() <= 0.5);
    }
}
