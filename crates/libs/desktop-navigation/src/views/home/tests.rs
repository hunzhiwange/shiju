use iced::{Background, Color, Element, Theme};

fn render_home(app: &Fixture) {
    let element: Element<'_, super::Message> = super::view(
        &app.state(),
        iced::widget::Id::unique(),
        iced::widget::Space::new().into(),
        std::convert::identity,
    );
    std::hint::black_box(element);
}

#[test]
fn test_module_is_wired() {
    let module = std::hint::black_box(module_path!());

    assert!(module.ends_with("tests"));
}

#[test]
fn view_builds_empty_recent_projects_home() {
    let mut app = Fixture::default();
    app.recent_projects.clear();
    app.recent_projects_edits.clear();
    app.recent_projects_meta.clear();

    render_home(&app);
}

#[test]
fn view_builds_recent_projects_home() {
    let app = Fixture {
        recent_projects: vec!["/tmp/vibe-window".to_string()],
        recent_projects_edits: vec!["Vibe Window".to_string()],
        project_path: Some("/tmp/vibe-window".to_string()),
        ..Default::default()
    };

    render_home(&app);
}

#[test]
fn home_container_style_uses_light_background() {
    let style = super::home_container_style(&Theme::Light);

    assert_eq!(style.background, Some(Background::Color(Color::from_rgba8(246, 248, 252, 0.98))));
}

#[test]
fn home_container_style_uses_dark_theme_background() {
    let theme = Theme::Dark;
    let style = super::home_container_style(&theme);

    assert_eq!(
        style.background,
        Some(Background::Color(theme.extended_palette().background.base.color.scale_alpha(0.96)))
    );
}

#[test]
fn view_with_glass_uses_canvas_background_across_themes() {
    use desktop_ui_controls::glass::{VisualQualityMode, resolve_glass_tokens};

    let app = Fixture {
        recent_projects: vec!["/tmp/vibe-window".to_string()],
        recent_projects_edits: vec!["Vibe Window".to_string()],
        project_path: Some("/tmp/vibe-window".to_string()),
        ..Default::default()
    };

    for theme in [Theme::Dark, Theme::Light] {
        let tokens = resolve_glass_tokens(&theme, None, VisualQualityMode::Ultra, false, false);
        let style = super::home_container_glass_style(&tokens);
        assert_eq!(style.background, Some(Background::Color(tokens.canvas_bg)));
        assert_eq!(style.text_color, Some(tokens.text_primary));

        let element: Element<'_, super::Message> = super::view_with_glass(
            &app.state(),
            iced::widget::Id::unique(),
            iced::widget::Space::new().into(),
            Some(&tokens),
            std::convert::identity,
        );
        std::hint::black_box(element);
    }
}

#[derive(Default)]
pub(super) struct Fixture {
    pub recent_projects: Vec<String>,
    pub recent_projects_edits: Vec<String>,
    pub recent_projects_meta: Vec<desktop_workspace::project_message::edit_meta::RecentProjectMeta>,
    pub project_path: Option<String>,
}
impl Fixture {
    pub fn state(&self) -> super::recent::State<'_> {
        super::recent::State {
            desktop_locale: config_ui::DesktopLocale::SimplifiedChinese,
            window_width: 1024.0,
            recent_projects: &self.recent_projects,
            recent_projects_edits: &self.recent_projects_edits,
            recent_projects_meta: &self.recent_projects_meta,
            search_query: None,
            project_menu: None,
            project_path: self.project_path.as_deref(),
            project_order: None,
        }
    }
}
