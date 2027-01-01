use super::*;
use crate::app::components::system_settings_search::SystemSettingsSearchTarget;
use crate::app::message::{SettingsMessage, ViewMessage};
use crate::app::state::ModelConfigTab;
use config_ui::DesktopLocale;
use iced::advanced::Layout;
use iced::keyboard::{Key, key::Named};
use iced::{Event, Point, Rectangle, mouse};

fn fixture() -> App {
    let mut app = None;
    crate::app::config::with_editor_settings_gateway(|fixture, _, _| app = Some(fixture));
    let mut app = app.expect("isolated settings fixture");
    app.navigation_panels.show_system_settings = true;
    app.navigation_panels.system_settings_tab = SystemTab::General;
    app.general_settings.general_settings_tab = crate::app::state::GeneralSettingsTab::Interface;
    app
}

const SIDEBAR: &[usize] = &[0, 0, 0];
const ACTIONS: &[usize] = &[0, 0, 2, 0, 0];
const PANEL: &[usize] = &[0, 0, 2, 1];
const HELP_CARD: &[usize] = &[1, 1, 0];

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn ui_refresh_04_layout_and_interaction() {
    let mut app = fixture();
    for (theme, theme_name) in [(Theme::Light, "light"), (Theme::Dark, "dark")] {
        for (locale, locale_name) in [
            (DesktopLocale::SimplifiedChinese, "zh"),
            (DesktopLocale::TraditionalChinese, "zh-hant"),
            (DesktopLocale::English, "en"),
        ] {
            app.general_settings.desktop_locale = locale;
            app.appearance.app_theme = theme.clone();
            for window_width in [420, 800, 950, 1270, 1720] {
                let mut scene = Scene::new(view(&app), window_width, 760).await;
                scene.snapshot(
                    &theme,
                    mouse::Cursor::Unavailable,
                    &format!("shell-{locale_name}-{theme_name}-{window_width}"),
                );
                let sidebar = scene.bounds(SIDEBAR, &[]);
                let panel = scene.bounds(PANEL, &[]);
                let body = scene.bounds(PANEL, &[0, 0, 0]);
                assert_eq!(sidebar.x, 0.0);
                assert_eq!(sidebar.y, 0.0);
                assert!((sidebar.width + 1.0 - panel.x).abs() < 0.5);
                assert_eq!(panel.x + panel.width, window_width as f32);
                assert!((body.center_x() - panel.center_x()).abs() < 0.5);
                let expected_width = (panel.width - 2.0 * f32::from(SETTINGS_SCROLL_GUTTER))
                    .min(SETTINGS_CONTENT_MAX_WIDTH);
                assert!((body.width - expected_width).abs() < 0.5, "{body:?}");
                let label = scene.bounds(PANEL, &[0, 0, 0, 0, 0, 1, 1, 0, 0, 0, 0]);
                assert!(label.width > 90.0, "settings row label is cramped: {label:?}");
            }
        }
    }

    app.general_settings.desktop_locale = DesktopLocale::English;
    let mut scene = Scene::new(view(&app), 950, 410).await;
    let first = scene.bounds(SIDEBAR, &[0, 2, 0, 0, 0, 1, 0]).center();
    let second = scene.bounds(SIDEBAR, &[0, 2, 0, 0, 0, 1, 1]).center();
    let idle = scene.snapshot(&Theme::Dark, mouse::Cursor::Unavailable, "");
    for (index, point) in [first, second].into_iter().enumerate() {
        let cursor = mouse::Cursor::Available(point);
        assert!(
            scene
                .dispatch(Event::Mouse(mouse::Event::CursorMoved { position: point }), cursor)
                .is_empty()
        );
        let hovered = scene.snapshot(&Theme::Dark, cursor, "");
        if index == 1 {
            assert_ne!(hovered, idle, "inactive entry must highlight on hover");
        }
    }
    assert!(
        scene
            .dispatch(Event::Mouse(mouse::Event::CursorLeft), mouse::Cursor::Unavailable)
            .is_empty()
    );
    assert_eq!(scene.snapshot(&Theme::Dark, mouse::Cursor::Unavailable, ""), idle);

    assert!(matches!(
        scene.click(first).as_slice(),
        [Message::Settings(__inner)]
     if matches!(__inner.as_ref(), SettingsMessage::SystemSearchTargetSelected(
            SystemSettingsSearchTarget::TopLevel(SystemTab::General)
        ))));
    assert!(
        scene
            .dispatch(
                Event::Mouse(mouse::Event::WheelScrolled {
                    delta: mouse::ScrollDelta::Pixels { x: 0.0, y: -180.0 },
                }),
                mouse::Cursor::Available(first)
            )
            .is_empty()
    );
    assert!(
        !matches!(
            scene.click(first).as_slice(),
            [Message::Settings(__inner)]
         if matches!(__inner.as_ref(), SettingsMessage::SystemSearchTargetSelected(
                SystemSettingsSearchTarget::TopLevel(SystemTab::General)
            ))),
        "wheel must move the result list under the pointer"
    );

    for action in [scene.bounds(SIDEBAR, &[0, 0, 0, 0]), scene.bounds(ACTIONS, &[1])] {
        assert!(matches!(
            scene.click(action.center()).as_slice(),
            [Message::View(__inner)]
         if matches!(__inner.as_ref(), ViewMessage::ToggleSystemSettings)));
    }
    let help = scene.bounds(ACTIONS, &[0]);
    assert!(matches!(
        scene.click(help.center()).as_slice(),
        [Message::Settings(__inner)]
     if matches!(__inner.as_ref(), SettingsMessage::SystemHelpOpen(SystemTab::General))));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn ui_refresh_04_preserves_values_and_disabled_states() {
    let mut app = fixture();
    app.general_settings.desktop_locale = DesktopLocale::English;
    app.general_settings.system_settings_query = "OC".into();
    let mut scene = Scene::new(view(&app), 950, 760).await;
    let input = scene.bounds(SIDEBAR, &[0, 1, 0, 0]);
    assert!(scene.click(Point::new(input.x + 45.0, input.center_y())).is_empty());
    assert!(scene.key(Key::Named(Named::End), None).is_empty());
    let typed = scene.key(Key::Character("R".into()), Some("R"));
    assert!(matches!(typed.as_slice(), [Message::Settings(__inner)] if matches!(__inner.as_ref(), SettingsMessage::SystemTabQueryChanged(value) if value == "OCR")));
    assert!(scene.key(Key::Named(Named::Enter), None).is_empty());
    assert!(scene.key(Key::Named(Named::Escape), None).is_empty());
    drop(scene);
    let Message::Settings(query) = typed.into_iter().next().unwrap() else { unreachable!() };
    let _ = message::settings::update(&mut app, *query);

    let mut scene = Scene::new(view(&app), 950, 760).await;
    scene.snapshot(&Theme::Light, mouse::Cursor::Unavailable, "search-ocr");
    let result = scene.bounds(SIDEBAR, &[0, 2, 0, 0, 0]);
    let selected = scene.click(result.center());
    assert!(matches!(
        selected.as_slice(),
        [Message::Settings(__inner)]
     if matches!(__inner.as_ref(), SettingsMessage::SystemSearchTargetSelected(
            SystemSettingsSearchTarget::Models(ModelConfigTab::Multimodal)
        ))));
    drop(scene);
    let Message::Settings(selected) = selected.into_iter().next().unwrap() else { unreachable!() };
    let _ = message::settings::update(&mut app, *selected);
    assert_eq!(app.navigation_panels.system_settings_tab, SystemTab::Models);
    assert_eq!(app.model_settings.active_tab, ModelConfigTab::Multimodal);

    let mut scene = Scene::new(view(&app), 950, 760).await;
    let clear = scene.bounds(SIDEBAR, &[0, 1, 0, 1, 2, 0]).center();
    let cleared = scene.click(clear);
    assert!(matches!(cleared.as_slice(), [
        Message::Settings(__inner)
    ] if matches!(__inner.as_ref(), SettingsMessage::SystemTabQueryChanged(query) if query.is_empty())));
    drop(scene);
    let Message::Settings(clear) = cleared.into_iter().next().unwrap() else { unreachable!() };
    let _ = message::settings::update(&mut app, *clear);
    assert!(app.general_settings.system_settings_query.is_empty());
    assert_eq!(app.model_settings.active_tab, ModelConfigTab::Multimodal);

    app.general_settings.system_settings_query = "unmatched-fixture-entry".into();
    let mut scene = Scene::new(view(&app), 950, 760).await;
    scene.snapshot(&Theme::Light, mouse::Cursor::Unavailable, "search-empty");
    assert!(scene.click(result.center()).is_empty());
    drop(scene);

    app.general_settings.system_settings_query.clear();
    app.navigation_panels.system_settings_tab = SystemTab::Apps;
    app.acp_settings.loading = true;
    let mut scene = Scene::new(view(&app), 950, 760).await;
    scene.snapshot(&Theme::Light, mouse::Cursor::Unavailable, "acp-loading");
    drop(scene);
    app.acp_settings.loading = false;
    let selected = app.apps_catalog.selected_acp.clone();
    let _ = message::settings::apps_catalog::update(
        &mut app,
        message::settings::AppsCatalogMessage::RefreshAcp,
    );
    assert!(app.acp_settings.loading);
    assert_eq!(app.apps_catalog.selected_acp, selected);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn ui_refresh_04_renders_each_page_and_preserves_help_close() {
    let mut app = fixture();
    let mut scene = Scene::new(view(&app), 1270, 980).await;
    for (group, (_, tabs)) in navigation::GROUPS.iter().enumerate() {
        for (index, tab) in tabs.iter().enumerate() {
            let entry = scene.bounds(SIDEBAR, &[0, 2, 0, 0, group, 1, index]);
            assert!(matches!(scene.click(entry.center()).as_slice(), [
                Message::Settings(__inner)
            ] if matches!(__inner.as_ref(), SettingsMessage::SystemSearchTargetSelected(
                    SystemSettingsSearchTarget::TopLevel(target)
                ) if target == tab)));
        }
    }
    drop(scene);

    let tabs = SystemTab::all().chain(SystemTab::TASK_TABS).chain([
        SystemTab::Themes,
        SystemTab::Editor,
        SystemTab::Channels,
        SystemTab::Proxy,
        SystemTab::Tunnel,
        SystemTab::HttpRequest,
        SystemTab::Browser,
    ]);
    for tab in tabs {
        app.navigation_panels.system_settings_tab = tab;
        Scene::new(view(&app), 1270, 760).await.snapshot(
            &Theme::Light,
            mouse::Cursor::Unavailable,
            "",
        );
    }

    app.navigation_panels.system_settings_tab = SystemTab::General;
    app.navigation_panels.system_settings_help_tab = Some(SystemTab::General);
    app.appearance.app_theme = Theme::Dark;
    for (locale, name) in [
        (DesktopLocale::SimplifiedChinese, "zh"),
        (DesktopLocale::TraditionalChinese, "zh-hant"),
        (DesktopLocale::English, "en"),
    ] {
        app.general_settings.desktop_locale = locale;
        let mut scene = Scene::new(view(&app), 420, 500).await;
        scene.snapshot(&Theme::Dark, mouse::Cursor::Unavailable, &format!("help-{name}-420"));
        let card = scene.bounds(HELP_CARD, &[]);
        let close = scene.bounds(HELP_CARD, &[0, 0, 1, 1]);
        assert!(card.x >= 0.0 && card.x + card.width <= 420.5);
        assert!(scene.key(Key::Named(Named::Escape), None).is_empty());
        assert!(matches!(
            scene.click(close.center()).as_slice(),
            [Message::Settings(__inner)]
         if matches!(__inner.as_ref(), SettingsMessage::SystemHelpClose)));
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn ui_refresh_04_keeps_general_select_overlay_interactive() {
    use crate::app::message::GeneralSettingsMessage;

    let mut app = fixture();
    app.general_settings.desktop_locale = DesktopLocale::SimplifiedChinese;
    let mut scene = Scene::new(view(&app), 950, 760).await;
    let trigger = scene.bounds(PANEL, &[0, 0, 0, 0, 0, 1, 1, 0, 4, 0, 1, 0, 0]).center();
    assert!(scene.click(trigger).is_empty());
    let menu = scene.overlay_bounds().expect("locale menu opens");
    assert!(menu.x >= 0.0 && menu.x + menu.width <= scene.viewport.width + 0.5);
    assert!(menu.y >= 0.0 && menu.y + menu.height <= scene.viewport.height + 0.5);
    scene.snapshot(&Theme::Light, mouse::Cursor::Unavailable, "locale-menu");
    assert!(scene.key(Key::Named(Named::Escape), None).is_empty());
    assert!(scene.overlay_bounds().is_none());

    assert!(scene.click(trigger).is_empty());
    assert!(scene.key(Key::Named(Named::End), None).is_empty());
    assert!(matches!(
        scene.key(Key::Named(Named::Enter), None).as_slice(),
        [Message::Settings(__inner)]
     if matches!(__inner.as_ref(), SettingsMessage::General(GeneralSettingsMessage::LocaleSelected(
            DesktopLocale::English
        )))));
    assert!(scene.overlay_bounds().is_none());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn ui_refresh_04_search_opens_the_language_control_row() {
    let mut app = fixture();
    app.general_settings.desktop_locale = DesktopLocale::SimplifiedChinese;
    app.general_settings.general_settings_tab = GeneralSettingsTab::Terminal;
    app.general_settings.system_settings_query = "语言".into();
    let mut scene = Scene::new(view(&app), 420, 400).await;
    scene.snapshot(&Theme::Dark, mouse::Cursor::Unavailable, "search-language-dark");
    let result = scene.bounds(SIDEBAR, &[0, 2, 0, 0, 0]);
    let messages = scene.click(result.center());
    assert!(matches!(
        messages.as_slice(),
        [Message::Settings(__inner)] if matches!(__inner.as_ref(), SettingsMessage::SystemSearchTargetSelected(
            SystemSettingsSearchTarget::GeneralField(field)
        ) if **field == general_fields::LANGUAGE)));
    drop(scene);
    let Message::Settings(selected) = messages.into_iter().next().unwrap() else { unreachable!() };
    let task = message::settings::update(&mut app, *selected);
    assert_eq!(app.general_settings.general_settings_tab, GeneralSettingsTab::Interface);

    let mut scene = Scene::new(view(&app), 420, 210).await;
    let row_path = &[0, 0, 0, 0, 0, 1, 1, 0, 4];
    let field = scene.bounds(PANEL, row_path);
    let trigger = scene.bounds(PANEL, &[0, 0, 0, 0, 0, 1, 1, 0, 4, 0, 1, 0, 0]).center();
    assert!(trigger.y > scene.viewport.height);

    scene.apply_scroll_task(task).await;

    scene.snapshot(&Theme::Light, mouse::Cursor::Unavailable, "search-language-positioned");
    let scroll_top = scene.bounds(PANEL, &[0]).y;
    let visible_trigger = Point::new(trigger.x, scroll_top + 12.0 + trigger.y - field.y);
    assert!(scene.click(visible_trigger).is_empty());
    assert!(scene.overlay_bounds().is_some(), "the revealed language picker opens");
}

#[tokio::test]
async fn help_rollout_27_quick_messages_renders_contextual_help() {
    use iced::advanced::widget::{Id, Operation};

    struct Heading {
        title: &'static str,
        description: &'static str,
        bounds: Option<Rectangle>,
    }

    impl Operation for Heading {
        fn traverse(&mut self, children: &mut dyn FnMut(&mut dyn Operation)) {
            children(self);
        }

        fn text(&mut self, _: Option<&Id>, bounds: Rectangle, value: &str) {
            assert_ne!(value, self.description, "optional copy is hidden while idle");
            if value == self.title {
                assert!(self.bounds.replace(bounds).is_none(), "duplicate page title");
            }
        }
    }

    let mut app = fixture();
    app.navigation_panels.system_settings_tab = SystemTab::Agents;
    app.agents_settings.active_config_tab = crate::app::state::AgentConfigTab::QuickMessages;
    app.general_settings.quick_messages.clear();
    for (locale, theme) in [
        (DesktopLocale::SimplifiedChinese, Theme::Dark),
        (DesktopLocale::TraditionalChinese, Theme::Light),
        (DesktopLocale::English, Theme::Dark),
    ] {
        app.general_settings.desktop_locale = locale;
        app.appearance.app_theme = theme.clone();
        let i18n = crate::app::i18n::I18n::new(locale);
        let mut scene = Scene::new(view(&app), 560, 480).await;
        let mut heading = Heading {
            title: i18n.__("快捷消息"),
            description: i18n.__("配置聊天输入框上方的常用消息、摘要接力与 Git 动作。"),
            bounds: None,
        };
        scene.element.as_widget_mut().operate(
            &mut scene.tree,
            Layout::new(&scene.node),
            &scene.renderer,
            &mut heading,
        );
        let bounds = heading.bounds.expect("quick messages tab");
        let trigger = Point::new(bounds.x + bounds.width + 15.0, bounds.center_y());
        let idle = scene.snapshot(
            &theme,
            mouse::Cursor::Unavailable,
            &format!("quick-messages-help-{locale:?}-idle"),
        );
        assert!(scene.click(trigger).is_empty());
        assert!(scene.overlay_bounds().is_some(), "click pins the help card");
        let pinned = scene.snapshot(
            &theme,
            mouse::Cursor::Unavailable,
            &format!("quick-messages-help-{locale:?}-pinned"),
        );
        assert!(pinned != idle);
        assert!(scene.key(Key::Named(Named::Escape), None).is_empty());
        assert!(scene.overlay_bounds().is_none());
    }
}

#[tokio::test]
async fn settings_help_gap_01_terminal_theme_moves_into_help() {
    use crate::app::TerminalTheme;
    use crate::app::i18n::I18n;
    use crate::app::message::TerminalMessage;

    let mut app = fixture();
    app.general_settings.general_settings_tab = GeneralSettingsTab::Terminal;
    app.terminal.font_size = 14.0;
    let last_shell = crate::app::Shell::all().last().copied().expect("local shell");
    for locale in [
        DesktopLocale::SimplifiedChinese,
        DesktopLocale::TraditionalChinese,
        DesktopLocale::English,
    ] {
        for (theme, width) in [(Theme::Light, 950), (Theme::Dark, 420)] {
            app.general_settings.desktop_locale = locale;
            app.appearance.app_theme = theme.clone();
            let i18n = I18n::new(locale);
            let mut scene = Scene::new(view(&app), width, 760).await;
            let field = general_fields::TERMINAL_THEME;
            let explanation = i18n.__("当前仅跟随系统主题。");
            let body = scene.field_contents(field).text;
            assert!(
                !body.iter().any(|text| text == explanation),
                "terminal explanation stays in the body"
            );
            assert!(body.iter().any(|text| text == "14 pt"));

            for (field, source) in [
                (general_fields::TERMINAL_THEME, "当前仅跟随系统主题。"),
                (general_fields::TERMINAL_SHELL, "新终端默认使用的 Shell。"),
                (general_fields::TERMINAL_FONT, "选择终端字体家族。"),
                (general_fields::TERMINAL_FONT_SIZE, "在 10pt 到 18pt 之间调整终端字号。"),
            ] {
                let point = scene.help_trigger(field);
                scene.help_content(
                    &theme,
                    point,
                    &format!("{}\n{}", i18n.__(field.label), i18n.__(source)),
                );
            }

            let trigger = scene.control(field).bounds().center();
            assert!(scene.click(trigger).is_empty());
            assert!(scene.overlay_bounds().is_some(), "system theme remains selectable");
            assert!(matches!(
                scene.key(Key::Named(Named::Enter), None).as_slice(),
                [Message::Terminal(__inner)]
             if matches!(__inner.as_ref(), TerminalMessage::ThemeSelected(TerminalTheme::System))));

            let shell = scene.control(general_fields::TERMINAL_SHELL).bounds().center();
            assert!(scene.click(shell).is_empty());
            assert!(scene.key(Key::Named(Named::End), None).is_empty());
            assert!(matches!(
                scene.key(Key::Named(Named::Enter), None).as_slice(),
                [Message::Terminal(__inner)] if matches!(__inner.as_ref(), TerminalMessage::ShellSelected(shell) if *shell == last_shell)));

            let font = scene.control(general_fields::TERMINAL_FONT).bounds().center();
            assert!(scene.click(font).is_empty());
            assert!(scene.key(Key::Named(Named::Home), None).is_empty());
            assert!(matches!(
                scene.key(Key::Named(Named::Enter), None).as_slice(),
                [Message::Terminal(__inner)] if matches!(__inner.as_ref(), TerminalMessage::FontSelected(family) if family == "JetBrains Mono")));

            let slider = scene
                .control(general_fields::TERMINAL_FONT_SIZE)
                .children()
                .next()
                .unwrap()
                .bounds();
            for (x, size) in [(slider.x + 0.1, 10.0), (slider.x + slider.width - 0.1, 18.0)] {
                let point = Point::new(x, slider.center_y());
                assert!(matches!(
                    scene.click(point).as_slice(),
                    [Message::Terminal(first), Message::Terminal(second)]
                        if matches!(first.as_ref(), TerminalMessage::FontSizePreview(value) if *value == size)
                            && matches!(second.as_ref(), TerminalMessage::FontSizePreviewCommit)
                ));
            }
        }
    }
}

#[tokio::test]
async fn settings_help_gap_01_editor_theme_and_lsp_keep_their_controls() {
    use crate::app::i18n::I18n;
    use crate::app::message::{EditorMessage, PreviewMessage};

    let mut app = fixture();
    app.general_settings.general_settings_tab = GeneralSettingsTab::Editor;
    app.appearance.editor_theme = Theme::Nord;
    app.preview_state.lsp_disabled = true;

    for locale in [
        DesktopLocale::SimplifiedChinese,
        DesktopLocale::TraditionalChinese,
        DesktopLocale::English,
    ] {
        for (tab, theme, width) in
            [(SystemTab::General, Theme::Dark, 420), (SystemTab::Editor, Theme::Light, 950)]
        {
            app.general_settings.desktop_locale = locale;
            app.appearance.app_theme = theme.clone();
            app.navigation_panels.system_settings_tab = tab;
            app.appearance.editor_follow_system_theme = true;
            let i18n = I18n::new(locale);
            let field = general_fields::EDITOR_THEME;
            let explanation = i18n.__("关闭跟随系统主题时使用的编辑器配色。");
            let mut scene = Scene::new(view(&app), width, 760).await;
            let body = scene.field_contents(field).text;
            assert!(
                !body.iter().any(|text| text == explanation),
                "editor theme explanation stays in the body"
            );
            let lsp = general_fields::EDITOR_LSP;
            assert!(
                !body
                    .iter()
                    .any(|text| text.contains(i18n.__("启用代码补全、悬停提示与跳转定义。")))
            );
            assert!(
                body.iter().any(|text| text == i18n.__("需要对应语言服务器可用。")),
                "the LSP prerequisite stays visible"
            );

            let picker = scene.control(field).bounds().center();
            assert!(scene.click(picker).is_empty());
            assert!(scene.overlay_bounds().is_none(), "following disables the theme picker");
            let follow = scene.control(general_fields::EDITOR_FOLLOW_THEME).bounds().center();
            let messages = scene.click(follow);
            assert!(matches!(
                messages.as_slice(),
                [Message::Editor(__inner)]
             if matches!(__inner.as_ref(), EditorMessage::ToggleFollowSystemTheme(false))));
            drop(scene);
            let Message::Editor(toggle) = messages.into_iter().next().unwrap() else {
                unreachable!()
            };
            let _ = message::editor::update(&mut app, *toggle);
            assert!(!app.appearance.editor_follow_system_theme);

            let mut scene = Scene::new(view(&app), width, 760).await;
            let picker = scene.control(field).bounds().center();
            let help = scene.help_trigger(field);
            scene.help_content(&theme, help, &format!("{}\n{explanation}", i18n.__(field.label)));

            assert!(scene.click(help).is_empty());
            assert!(scene.overlay_bounds().is_some());
            assert!(scene.click(picker).is_empty());
            assert!(scene.overlay_bounds().is_some(), "the picker opens and dismisses help");
            assert!(matches!(
                scene.key(Key::Named(Named::Enter), None).as_slice(),
                [Message::Editor(__inner)] if matches!(__inner.as_ref(), EditorMessage::ThemeChanged(value) if value == &app.appearance.editor_theme)));
            assert!(scene.overlay_bounds().is_none());

            assert!(scene.click(picker).is_empty());
            assert!(scene.overlay_bounds().is_some());
            assert!(scene.click(help).is_empty());
            assert!(scene.overlay_bounds().is_none(), "outside click dismisses the menu");
            assert!(scene.click(help).is_empty());
            assert!(scene.overlay_bounds().is_some(), "help can open after the menu closes");
            assert!(scene.key(Key::Named(Named::Escape), None).is_empty());
            assert!(scene.overlay_bounds().is_none());

            scene.apply_scroll_task(reveal_field(lsp.id)).await;
            let point = scene.help_trigger(lsp);
            scene.help_content(
                &theme,
                point,
                &format!(
                    "{}\n{}",
                    i18n.__(lsp.label),
                    i18n.__("启用代码补全、悬停提示与跳转定义。")
                ),
            );
            let translation = scene.field_contents(lsp).scroll_translation;
            let checkbox = scene
                .control(lsp)
                .children()
                .next()
                .unwrap()
                .children()
                .next()
                .unwrap()
                .bounds()
                .center()
                - translation;
            assert!(matches!(
                scene.click(checkbox).as_slice(),
                [Message::Preview(__inner)]
             if matches!(__inner.as_ref(), PreviewMessage::LspToggleDisabled(false))));
        }
    }
}

#[tokio::test]
async fn settings_help_gap_01_search_reveals_both_theme_rows() {
    let mut app = fixture();
    app.general_settings.desktop_locale = DesktopLocale::SimplifiedChinese;
    app.appearance.editor_follow_system_theme = false;

    for field in [general_fields::TERMINAL_THEME, general_fields::EDITOR_THEME] {
        app.general_settings.general_settings_tab = GeneralSettingsTab::Interface;
        app.general_settings.system_settings_query = field.label.into();
        let mut scene = Scene::new(view(&app), 420, 420).await;
        let result = scene.bounds(SIDEBAR, &[0, 2, 0, 0, 0]);
        let messages = scene.click(result.center());
        assert!(matches!(
            messages.as_slice(),
            [Message::Settings(__inner)] if matches!(__inner.as_ref(), SettingsMessage::SystemSearchTargetSelected(
                SystemSettingsSearchTarget::GeneralField(selected)
            ) if **selected == field)));
        drop(scene);
        let Message::Settings(selected) = messages.into_iter().next().unwrap() else {
            unreachable!()
        };
        let task = message::settings::update(&mut app, *selected);
        assert_eq!(app.general_settings.general_settings_tab, field.tab);

        let mut scene = Scene::new(view(&app), 420, 225).await;
        let trigger = scene.control(field).bounds().center();
        assert!(trigger.y > scene.viewport.height);
        scene.apply_scroll_task(task).await;
        let translation = scene.field_contents(field).scroll_translation;
        assert!(translation.y > 0.0);
        let visible_trigger = trigger - translation;
        scene.snapshot(&Theme::Light, mouse::Cursor::Unavailable, "");
        assert!(scene.click(visible_trigger).is_empty());
        assert!(scene.overlay_bounds().is_some(), "the revealed theme picker opens");
    }
}

#[path = "../../../../libs/desktop-settings-shell/src/host_module_30_tests/shell_scene.rs"]
mod shared_scene;
use shared_scene::Scene;
impl shared_scene::SceneMessage for Message {
    fn copied_text(&self) -> Option<&str> {
        if let Self::CopyCode(text) = self { Some(text) } else { None }
    }
}
