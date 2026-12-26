#![cfg(not(target_arch = "wasm32"))]

use super::*;
use config_ui::{DesktopLocale, GatewayClientSystemSettingsConfig};
use desktop_i18n::I18n;
use iced::advanced::{
    clipboard,
    renderer::{Headless, Style},
};
use iced::keyboard::key::Named;
use iced::{Event, Font, Point, Rectangle, Renderer, Size, mouse};
use iced_runtime::user_interface::{Cache, UserInterface};

fn isolated(test: &str) -> bool {
    const CHILD: &str = "SHIJU_UI_REFRESH_27_CHILD";
    if std::env::var_os(CHILD).is_some() {
        return true;
    }
    let home = tempfile::tempdir().unwrap();
    let config = GatewayClientSystemSettingsConfig {
        host: "[".into(),
        servers: Vec::new(),
        ..Default::default()
    };
    std::fs::write(
        home.path().join("gateway-client-bootstrap.json"),
        serde_json::to_vec(&config).unwrap(),
    )
    .unwrap();
    let output = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", &format!("{}::{test}", module_path!().split_once("::").unwrap().1)])
        .env(CHILD, "1")
        .env("HOME", home.path())
        .env("VIBEWINDOW_CONFIG_DIR", home.path())
        .env("VIBEWINDOW_WORKSPACE", home.path())
        .current_dir(home.path())
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        output.status.success() && stdout.contains("1 passed; 0 failed"),
        "{stdout}\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
    false
}

async fn renderer() -> Renderer {
    {
        let mut fonts = iced::advanced::graphics::text::font_system().write().unwrap();
        for font in desktop_assets::fonts::load_all() {
            fonts.load_font(font);
        }
    }
    Renderer::new(Font::with_name("Noto Sans CJK SC"), 14.0.into(), Some("tiny-skia"))
        .await
        .unwrap()
}

type Ui<'a> = UserInterface<'a, Message, Theme, Renderer>;

fn scene<'a>(view: Element<'a, Message>, renderer: &mut Renderer, size: Size<u32>) -> Ui<'a> {
    UserInterface::build(
        view,
        Size::new(size.width as f32, size.height as f32),
        Cache::new(),
        renderer,
    )
}

fn send(
    ui: &mut Ui<'_>,
    renderer: &mut Renderer,
    cursor: mouse::Cursor,
    events: &[Event],
) -> Vec<Message> {
    let mut messages = Vec::new();
    ui.update(events, cursor, renderer, &mut clipboard::Null, &mut messages);
    messages.retain(|message| !matches!(message, Message::None));
    messages
}

fn capture(
    ui: &mut Ui<'_>,
    renderer: &mut Renderer,
    theme: &Theme,
    size: Size<u32>,
    name: &str,
    cursor: mouse::Cursor,
) -> Vec<u8> {
    assert!(
        send(
            ui,
            renderer,
            cursor,
            &[Event::Window(iced::window::Event::RedrawRequested(iced::time::Instant::now()))],
        )
        .is_empty()
    );
    ui.draw(renderer, theme, &Style { text_color: theme.palette().text }, cursor);
    let pixels = renderer.screenshot(size, 1.0, theme.palette().background);
    if let Some(directory) = std::env::var_os("SHIJU_UI_REFRESH_27_SCREENSHOTS") {
        ::image::save_buffer(
            std::path::PathBuf::from(directory).join(format!("{name}.png")),
            &pixels,
            size.width,
            size.height,
            ::image::ColorType::Rgba8,
        )
        .unwrap();
    }
    pixels
}

fn key(name: iced::keyboard::key::Named) -> Event {
    use iced::keyboard::{self, Key};
    let key = Key::Named(name);
    Event::Keyboard(keyboard::Event::KeyPressed {
        modified_key: key.clone(),
        key,
        physical_key: keyboard::key::Physical::Unidentified(
            keyboard::key::NativeCode::Unidentified,
        ),
        location: keyboard::Location::Standard,
        modifiers: keyboard::Modifiers::empty(),
        text: None,
        repeat: false,
    })
}

#[derive(Default)]
struct Geometry {
    labels: Vec<(String, iced::Rectangle)>,
    inputs: Vec<(String, iced::Rectangle)>,
    focusables: Vec<iced::Rectangle>,
    scroll: Option<(iced::Rectangle, iced::Vector)>,
    scrolls: Vec<iced::Rectangle>,
    editor_picker_scroll: Option<iced::Rectangle>,
    containers: Vec<iced::Rectangle>,
}

impl iced::advanced::widget::Operation for Geometry {
    fn traverse(&mut self, children: &mut dyn FnMut(&mut dyn iced::advanced::widget::Operation)) {
        children(self);
    }

    fn container(&mut self, _: Option<&iced::advanced::widget::Id>, bounds: Rectangle) {
        self.containers.push(bounds);
    }

    fn text(
        &mut self,
        _: Option<&iced::advanced::widget::Id>,
        bounds: iced::Rectangle,
        value: &str,
    ) {
        self.labels.push((value.into(), bounds));
    }

    fn text_input(
        &mut self,
        _: Option<&iced::advanced::widget::Id>,
        bounds: iced::Rectangle,
        state: &mut dyn iced::advanced::widget::operation::TextInput,
    ) {
        self.inputs.push((state.text().into(), bounds));
    }
    fn focusable(
        &mut self,
        _: Option<&iced::advanced::widget::Id>,
        bounds: iced::Rectangle,
        _: &mut dyn iced::advanced::widget::operation::Focusable,
    ) {
        self.focusables.push(bounds);
    }

    fn scrollable(
        &mut self,
        id: Option<&iced::advanced::widget::Id>,
        bounds: iced::Rectangle,
        _: iced::Rectangle,
        translation: iced::Vector,
        _: &mut dyn iced::advanced::widget::operation::Scrollable,
    ) {
        if id == Some(&iced::widget::Id::new(domain::EDITOR_PICKER_SCROLL_ID)) {
            self.editor_picker_scroll = Some(bounds);
        }
        self.scrolls.push(bounds);
        self.scroll = Some((bounds, translation));
    }
}

impl Geometry {
    fn label(&self, value: &str) -> iced::Rectangle {
        self.labels
            .iter()
            .find(|(label, _)| label == value)
            .unwrap_or_else(|| panic!("missing label {value}: {:?}", self.labels))
            .1
    }

    fn input(&self, value: &str) -> iced::Rectangle {
        self.inputs
            .iter()
            .find(|(input, _)| input == value)
            .unwrap_or_else(|| panic!("missing fixture input {value}"))
            .1
    }
}

fn geometry(ui: &mut Ui<'_>, renderer: &Renderer) -> Geometry {
    let mut geometry = Geometry::default();
    ui.operate(renderer, &mut geometry);
    geometry
}

fn click(ui: &mut Ui<'_>, renderer: &mut Renderer, point: iced::Point) -> Vec<Message> {
    send(
        ui,
        renderer,
        mouse::Cursor::Available(point),
        &[
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
        ],
    )
}

fn at(point: Point) -> mouse::Cursor {
    mouse::Cursor::Available(point)
}

fn key_at(ui: &mut Ui<'_>, renderer: &mut Renderer, name: Named) -> Vec<Message> {
    send(ui, renderer, mouse::Cursor::Unavailable, &[key(name)])
}

fn assert_fits(bounds: Rectangle, size: Size<u32>) {
    assert!(bounds.width > 0.0 && bounds.height > 0.0, "{bounds:?}");
    assert!(bounds.x >= 0.0 && bounds.y >= 0.0, "{bounds:?}");
    assert!(bounds.x + bounds.width <= size.width as f32 + 0.1, "{bounds:?}");
    assert!(bounds.y + bounds.height <= size.height as f32 + 0.1, "{bounds:?}");
}

fn frame(content: Element<'_, Message>) -> Element<'_, Message> {
    container(content).width(Length::Fill).height(Length::Fill).into()
}

fn wheel(ui: &mut Ui<'_>, renderer: &mut Renderer, point: Point) -> Vec<Message> {
    send(
        ui,
        renderer,
        at(point),
        &[Event::Mouse(mouse::Event::WheelScrolled {
            delta: mouse::ScrollDelta::Lines { x: 0.0, y: -8.0 },
        })],
    )
}

const PROJECT: &str = "/fixture/包含空格的项目/abcdefghijklmnopqrstuvwxyz/abcdefghijklmnopqrstuvwxyz/abcdefghijklmnopqrstuvwxyz";
const JOB_ID: &str = "fixture-job";

fn fixture() -> Fixture {
    super::fixture()
}

#[tokio::test(flavor = "multi_thread")]
async fn cron_project_selector_clears_selected_path() {
    if !isolated("cron_project_selector_clears_selected_path") {
        return;
    }
    let mut renderer = renderer().await;
    let mut app = fixture();
    app.desktop_locale = DesktopLocale::SimplifiedChinese;
    app.project_path = Some("/fixtures/project-current".into());
    app.recent_projects = vec!["/fixtures/project-recent".into()];
    app.cron_settings.show_add_modal = true;
    app.cron_settings.add_draft.project_path = PROJECT.into();
    app.cron_settings.add_draft.editor_picker = Some(CronEditorPicker::Project);
    let size = Size::new(640, 740);
    let mut ui = scene(gap_10_view(&app), &mut renderer, size);
    let positions = geometry(&mut ui, &renderer);
    assert_fits(positions.label("project-current"), size);
    assert_fits(positions.label("project-recent"), size);
    let clear = positions.label("默认工作区");
    for theme in [Theme::Light, Theme::Dark] {
        capture(
            &mut ui,
            &mut renderer,
            &theme,
            size,
            "cron-project-menu",
            mouse::Cursor::Unavailable,
        );
    }
    assert!(matches!(
        click(&mut ui, &mut renderer, clear.center()).as_slice(),
        [Message::Settings(SettingsMessage::CronEditorPickerChanged {
            editing: false, action: CronEditorPickerAction::ProjectSelected(path),
        })] if path.is_empty()
    ));
}

#[tokio::test(flavor = "multi_thread")]
async fn ui_refresh_27_layout_and_interaction() {
    if !isolated("ui_refresh_27_layout_and_interaction") {
        return;
    }
    let mut renderer = renderer().await;
    let mut app = gap_10_fixture(true);
    app.desktop_locale = DesktopLocale::TraditionalChinese;
    app.cron_settings.edit_draft.project_path = PROJECT.into();
    app.cron_settings.edit_draft.editor_tab = CronEditorTab::Basic;
    app.cron_settings.edit_draft.skills =
        (1..=8).map(|i| format!("fixture-skill-with-a-long-name-{i}")).collect();
    app.cron_settings.edit_draft.preview = Some(Ok(gateway_cron::CronPreviewResponse {
        normalized: Default::default(),
        timezone: "UTC".into(),
        candidates: vec!["2099-01-01T00:00:00Z".into()],
    }));
    let tr = I18n::new(app.desktop_locale);
    let size = Size::new(420, 560);
    let mut ui = scene(view_overlays(&app, frame(view(&app))), &mut renderer, size);
    let before = geometry(&mut ui, &renderer);
    let save = before.label(tr.__("保存"));
    let cancel = before.label(tr.__("取消"));
    assert_fits(save, size);
    assert_fits(cancel, size);
    let title = before.label(tr.__("编辑定时任务"));
    let scroll = before.scroll.unwrap().0;
    assert!(wheel(&mut ui, &mut renderer, scroll.center()).is_empty());
    let after = geometry(&mut ui, &renderer);
    assert_eq!(after.label(tr.__("保存")), save);
    assert_eq!(after.label(tr.__("编辑定时任务")), title);
    assert!(after.scroll.unwrap().1.y > before.scroll.unwrap().1.y);
    capture(
        &mut ui,
        &mut renderer,
        &Theme::Dark,
        size,
        "edit-fixed-actions",
        mouse::Cursor::Unavailable,
    );
    assert!(matches!(
        click(&mut ui, &mut renderer, cancel.center()).as_slice(),
        [Message::Settings(SettingsMessage::CronJobEditCanceled)]
    ));
    assert!(matches!(
        click(&mut ui, &mut renderer, save.center()).as_slice(),
        [Message::Settings(SettingsMessage::CronJobEditSave)]
    ));
}

#[tokio::test(flavor = "multi_thread")]
async fn ui_refresh_27_preserves_values_and_disabled_states() {
    if !isolated("ui_refresh_27_preserves_values_and_disabled_states") {
        return;
    }
    let mut renderer = renderer().await;
    let mut app = fixture();
    app.cron_settings.active_tab = CronSettingsTab::Add;
    app.cron_settings.show_add_modal = true;
    app.cron_settings.add_draft.project_path = PROJECT.into();
    app.cron_settings.add_draft.job_type = CronAddJobType::Shell;
    app.cron_settings.add_draft.editor_tab = CronEditorTab::Delivery;
    app.cron_settings.add_draft.delivery_enabled = true;
    app.scheduler_settings.enabled = false;
    for (locale, width, theme, tag) in [
        (DesktopLocale::English, 640, Theme::Light, "en-640-light"),
        (DesktopLocale::SimplifiedChinese, 960, Theme::Dark, "zh-cn-960-dark"),
        (DesktopLocale::TraditionalChinese, 640, Theme::Dark, "zh-tw-640-dark"),
    ] {
        app.desktop_locale = locale;
        let tr = I18n::new(locale);
        let size = Size::new(width, 2100);
        let mut ui = scene(frame(add_tab(&app)), &mut renderer, size);
        let positions = geometry(&mut ui, &renderer);
        assert_fits(positions.label(tr.__("本任务的群 Webhook")), size);
        assert!(positions.labels.iter().all(|(label, _)| label != tr.__("投递目标")));
        assert!(
            positions.inputs.iter().all(|(value, _)| value != PROJECT)
        );
        capture(
            &mut ui,
            &mut renderer,
            &theme,
            size,
            &format!("add-{tag}"),
            mouse::Cursor::Unavailable,
        );
        let size = Size::new(width, 660);
        let mut ui = scene(frame(scheduler::embedded_view(&app)), &mut renderer, size);
        let bounds = geometry(&mut ui, &renderer).label(tr.__("开启内置调度器"));
        assert_fits(bounds, size);
        let messages = click(&mut ui, &mut renderer, bounds.center());
        assert!(matches!(
            messages.as_slice(),
            [Message::Settings(SettingsMessage::SchedulerEnabledToggled(true))]
        ));
        capture(
            &mut ui,
            &mut renderer,
            &theme,
            size,
            &format!("scheduler-{tag}"),
            mouse::Cursor::Unavailable,
        );
    }

    let size = Size::new(420, 120);
    let mut ui = scene(
        frame(domain::pick_field(Vec::new(), None, |value| {
            LocalMessage::Settings(crate::message::SettingsMessage::CronAddModelChanged(value))
        }).map(map)),
        &mut renderer,
        size,
    );
    assert!(geometry(&mut ui, &renderer).focusables.is_empty());
    assert!(click(&mut ui, &mut renderer, Point::new(150.0, 19.0)).is_empty());
    assert!(key_at(&mut ui, &mut renderer, Named::Enter).is_empty());

    app.desktop_locale = DesktopLocale::English;
    app.cron_settings.active_tab = CronSettingsTab::Config;
    app.cron_settings.enabled = false;
    app.cron_settings.max_run_history = 500;
    app.scheduler_settings.show_help_modal = true;
    let tr = I18n::new(app.desktop_locale);
    let size = Size::new(640, 640);
    let mut ui = scene(frame(view(&app)), &mut renderer, size);
    let toggle = geometry(&mut ui, &renderer).label(tr.__("开启 Cron 子系统"));
    assert!(matches!(
        click(&mut ui, &mut renderer, toggle.center()).as_slice(),
        [Message::Settings(SettingsMessage::CronEnabledToggled(true))]
    ));
    capture(
        &mut ui,
        &mut renderer,
        &Theme::Dark,
        size,
        "cron-config-en-640",
        mouse::Cursor::Unavailable,
    );
    drop(ui);
    let mut ui = scene(frame(scheduler::embedded_view(&app)), &mut renderer, Size::new(640, 1080));
    assert!(geometry(&mut ui, &renderer).label(tr.__("Scheduler 配置帮助")).width > 0.0);
    capture(
        &mut ui,
        &mut renderer,
        &Theme::Light,
        Size::new(640, 1080),
        "scheduler-help-en-640",
        mouse::Cursor::Unavailable,
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ui_refresh_27_history_scroll_and_job_actions() {
    if !isolated("ui_refresh_27_history_scroll_and_job_actions") {
        return;
    }
    let mut renderer = renderer().await;
    let mut app = fixture();
    app.desktop_locale = DesktopLocale::English;
    let tr = I18n::new(app.desktop_locale);
    app.cron_settings.active_tab = CronSettingsTab::Jobs;
    app.cron_settings.jobs_loading = true;
    let size = Size::new(640, 700);
    let mut ui = scene(frame(view(&app)), &mut renderer, size);
    assert_fits(geometry(&mut ui, &renderer).label(tr.__("正在加载定时任务...")), size);
    capture(
        &mut ui,
        &mut renderer,
        &Theme::Light,
        size,
        "jobs-loading-en-640",
        mouse::Cursor::Unavailable,
    );
    drop(ui);
    app.cron_settings.jobs_loading = false;
    let mut ui = scene(frame(view(&app)), &mut renderer, size);
    assert_fits(geometry(&mut ui, &renderer).label(tr.__("当前没有定时任务。")), size);
    drop(ui);

    let mut job = super::views::job(JOB_ID);
    job.project_path = Some(PROJECT.into());
    job.enabled = false;
    app.cron_settings.jobs.push(job);
    app.cron_settings.list_menu = Some(crate::state::CronListMenu::Job(JOB_ID.into()));
    let mut ui = scene(frame(view(&app)), &mut renderer, size);
    let buttons = geometry(&mut ui, &renderer);
    for (label, expected) in [
        ("查看运行记录", SettingsMessage::CronList(crate::message::ListMessage::OpenHistory(JOB_ID.into()))),
        ("删除", SettingsMessage::CronJobDelete(JOB_ID.into())),
    ] {
        let messages = click(&mut ui, &mut renderer, buttons.label(tr.__(label)).center());
        assert_eq!(format!("{messages:?}"), format!("{:?}", vec![Message::Settings(expected)]));
    }
    capture(&mut ui, &mut renderer, &Theme::Light, size, "jobs-en-640", mouse::Cursor::Unavailable);
    drop(ui);

    app.cron_settings.list_menu = None;
    app.cron_settings.runs_modal_job_id = Some(JOB_ID.into());
    let size = Size::new(420, 500);
    for (loading, error, label, name) in [
        (true, None, "正在加载历史记录...", "loading"),
        (false, Some("Fixture failure"), "Fixture failure", "error"),
        (false, None, "暂无执行历史", "empty"),
    ] {
        app.cron_settings.runs_modal_loading = loading;
        app.cron_settings.runs_modal_error = error.map(str::to_owned);
        let mut ui = scene(view_overlays(&app, frame(view(&app))), &mut renderer, size);
        assert_fits(geometry(&mut ui, &renderer).label(tr.__(label)), size);
        capture(
            &mut ui,
            &mut renderer,
            &Theme::Light,
            size,
            &format!("history-{name}-en-420"),
            mouse::Cursor::Unavailable,
        );
    }
    let runs = (0..40)
        .map(|id| {
            let mut run = super::views::run("success");
            run.id = id;
            run.job_id = JOB_ID.into();
            run.output = Some(format!("Fixture output {id} / 巡檢完成"));
            run
        })
        .collect();
    drop(update(&mut app, SettingsMessage::CronJobRunsLoaded(JOB_ID.into(), Ok(runs))));

    let mut ui = scene(view_overlays(&app, frame(view(&app))), &mut renderer, size);
    let positions = geometry(&mut ui, &renderer);
    let header = positions.label(tr.__("执行历史"));
    let editor = positions.focusables[0];
    assert_fits(editor, size);
    let before = capture(
        &mut ui,
        &mut renderer,
        &Theme::Dark,
        size,
        "history-en-420",
        mouse::Cursor::Unavailable,
    );
    let messages = wheel(&mut ui, &mut renderer, editor.center());
    let [
        Message::Settings(SettingsMessage::CronJobRunsEditorAction(
            action @ text_editor::Action::Scroll { .. },
        )),
    ] = messages.as_slice()
    else {
        panic!("history wheel must reach the read-only editor");
    };
    let cache = ui.into_cache();
    drop(update(&mut app, SettingsMessage::CronJobRunsEditorAction(action.clone())));
    let mut ui = UserInterface::build(
        view_overlays(&app, frame(view(&app))),
        Size::new(size.width as f32, size.height as f32),
        cache,
        &mut renderer,
    );
    assert_eq!(geometry(&mut ui, &renderer).label(tr.__("执行历史")), header);
    let after = capture(
        &mut ui,
        &mut renderer,
        &Theme::Dark,
        size,
        "history-scrolled-en-420",
        mouse::Cursor::Unavailable,
    );
    assert_ne!(before, after);
}

fn assert_schedule_help(
    app: &Fixture,
    ui: &mut Ui<'_>,
    renderer: &mut Renderer,
    size: Size<u32>,
    entry: &str,
    keys: (&str, &str),
    opens_on_hover: bool,
) {
    let tr = I18n::new(app.desktop_locale);
    let (title, explanation) = (tr.__(keys.0), tr.__(keys.1));
    let positions = geometry(ui, renderer);
    assert!(
        positions.labels.iter().all(|(label, _)| label != explanation),
        "{entry}: {title} still shows its static explanation in the initial layout"
    );
    let bounds = positions.labels.iter().rfind(|(label, _)| label == title).unwrap().1;
    let icon = Point::new(bounds.x + bounds.width + 15.0, bounds.center_y());
    let icon = reveal_form_point(ui, renderer, icon);
    let prefix = format!("rollout-15-{entry}-{:?}-{title}", app.desktop_locale);
    let theme = &app.app_theme;
    let away = mouse::Cursor::Unavailable;
    let idle = capture(ui, renderer, theme, size, &format!("{prefix}-idle"), away);
    assert!(
        send(ui, renderer, at(icon), &[Event::Mouse(mouse::Event::CursorMoved { position: icon })])
            .is_empty()
    );
    let hover = capture(ui, renderer, theme, size, &format!("{prefix}-hover"), away);
    assert_eq!(idle != hover, opens_on_hover, "{entry}: {title} unexpected hover behavior");
    assert!(click(ui, renderer, icon).is_empty());
    let open = capture(ui, renderer, theme, size, &format!("{prefix}-open"), away);
    assert!(idle != open, "{entry}: {title} pinned help must render");

    assert!(key_at(ui, renderer, Named::Escape).is_empty(), "{entry}: Escape closed the parent");
    let closed = capture(ui, renderer, theme, size, &format!("{prefix}-closed"), away);
    assert!(idle == closed, "{entry}: {title} Escape must restore the initial frame");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn help_rollout_15_renders_contextual_help() {
    if !isolated("help_rollout_15_renders_contextual_help") {
        return;
    }
    let mut renderer = renderer().await;
    let mut app = fixture();
    let error = "fixture invalid Cron expression";
    let expression = "fixture invalid schedule";
    let mut job = super::views::job(JOB_ID);
    job.enabled = false;
    let next_run = chrono::DateTime::parse_from_rfc3339(&job.next_run)
        .unwrap()
        .with_timezone(&config_ui::DEFAULT_TIMEZONE.parse::<runtime_time::zones::NamedTimeZone>().unwrap())
        .format("%Y-%m-%d %H:%M:%S")
        .to_string();
    let current_expression = job.expression.clone();
    app.cron_settings.active_tab = CronSettingsTab::Jobs;
    app.cron_settings.jobs_loading = false;
    app.cron_settings.jobs = vec![job];
    app.cron_settings.save_error = Some(error.into());
    app.cron_settings.edit_draft.schedule = expression.into();
    app.cron_settings.edit_draft.frequency = crate::state::CronFrequency::Advanced;

    for (locale, theme) in [
        (DesktopLocale::SimplifiedChinese, Theme::Light),
        (DesktopLocale::English, Theme::Dark),
        (DesktopLocale::TraditionalChinese, Theme::Dark),
    ] {
        app.desktop_locale = locale;
        app.app_theme = theme;
        let tr = I18n::new(locale);
        let size = Size::new(480, 680);
        app.cron_settings.editing_job_id = None;
        app.cron_settings.open_job_id = Some(JOB_ID.into());
        let mut ui = scene(view_overlays(&app, frame(view(&app))), &mut renderer, size);
        let positions = geometry(&mut ui, &renderer);
        for label in [tr.__("下次运行"), tr.__("查看运行记录"), &next_run, &current_expression] {
            assert_fits(positions.label(label), size);
        }
        drop(ui);
        app.cron_settings.open_job_id = None;

        app.cron_settings.editing_job_id = Some(JOB_ID.into());
        app.cron_settings.edit_draft.editor_tab = CronEditorTab::Basic;
        let mut ui = scene(view_overlays(&app, frame(view(&app))), &mut renderer, size);
        let positions = geometry(&mut ui, &renderer);
        assert_fits(positions.label(error), size);
        assert!(positions.input(expression).width > 0.0);
        positions.label("5 字段：分 时 日 月 星期；6 字段在最前增加秒。");
        drop(ui);

        app.cron_settings.edit_draft.editor_tab = CronEditorTab::Advanced;
        let mut ui = scene(view_overlays(&app, frame(view(&app))), &mut renderer, size);
        assert_schedule_help(
            &app,
            &mut ui,
            &mut renderer,
            size,
            "cron-edit",
            ("任务类型", JOB_TYPE_HELP),
            true,
        );
        for (label, expected) in [
            ("保存", SettingsMessage::CronJobEditSave),
            ("取消", SettingsMessage::CronJobEditCanceled),
        ] {
            let bounds = geometry(&mut ui, &renderer).label(tr.__(label));
            let actions = click(&mut ui, &mut renderer, bounds.center());
            if label == "保存" {
                assert!(actions.is_empty());
            } else {
                assert!(
                    matches!(actions.as_slice(), [Message::Settings(action)] if std::mem::discriminant(action) == std::mem::discriminant(&expected))
                );
            }
        }
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn help_rollout_15_cron_add_config_and_scheduler_render_help() {
    if !isolated("help_rollout_15_cron_add_config_and_scheduler_render_help") {
        return;
    }
    let mut renderer = renderer().await;
    let mut app = fixture();
    app.cron_settings.add_draft.editor_tab = CronEditorTab::Advanced;
    app.scheduler_settings.enabled = false;
    app.scheduler_settings.max_tasks = 63;
    for (locale, theme) in [
        (DesktopLocale::SimplifiedChinese, Theme::Light),
        (DesktopLocale::English, Theme::Dark),
        (DesktopLocale::TraditionalChinese, Theme::Dark),
    ] {
        app.desktop_locale = locale;
        app.app_theme = theme;
        let size = Size::new(480, 940);
        let tr = I18n::new(locale);
        for (tab, entry, help) in [
            (CronSettingsTab::Add, "cron-add", ("任务类型", JOB_TYPE_HELP)),
            (
                CronSettingsTab::Config,
                "cron-config",
                ("基础行为", "控制 Cron 子系统是否运行与历史留存数量。"),
            ),
            (CronSettingsTab::Scheduler, "scheduler", ("最大任务", "单次轮询最多处理的任务数量。")),
        ] {
            app.cron_settings.active_tab = tab;
            let content = if tab == CronSettingsTab::Add { add_tab(&app) } else { view(&app) };
            let mut ui = scene(frame(content), &mut renderer, size);
            let positions = geometry(&mut ui, &renderer);
            if tab == CronSettingsTab::Scheduler {
                assert_fits(positions.label("63"), size);
            }
            assert_schedule_help(&app, &mut ui, &mut renderer, size, entry, help, true);
            if tab == CronSettingsTab::Scheduler {
                assert!(matches!(
                    click(
                        &mut ui,
                        &mut renderer,
                        positions.label(tr.__("开启内置调度器")).center()
                    )
                    .as_slice(),
                    [Message::Settings(SettingsMessage::SchedulerEnabledToggled(true))]
                ));
            }
        }
    }
}

const JOB_TYPE_HELP: &str = "Shell 执行命令，Agent 执行提示词任务。";
const WORKDAY_EXAMPLE: &str = "示例：0 9 * * MON-FRI 表示工作日 UTC 09:00 执行。";
const CRON_FORMAT_HELP: &str =
    "按 UTC 执行。5 字段依次为分、时、日、月、星期；6 字段在最前面增加秒。";

fn reveal_form_point(ui: &mut Ui<'_>, renderer: &mut Renderer, point: Point) -> Point {
    let Some((viewport, mut translation)) = geometry(ui, renderer).scroll else {
        return point;
    };
    if point.y < viewport.y {
        return point;
    }
    if !viewport.contains(point - translation) {
        let offset = point.y - translation.y - viewport.center_y();
        assert!(
            send(
                ui,
                renderer,
                at(viewport.center()),
                &[Event::Mouse(mouse::Event::WheelScrolled {
                    delta: mouse::ScrollDelta::Pixels { x: 0.0, y: -offset },
                })],
            )
            .is_empty()
        );
        translation = geometry(ui, renderer).scroll.unwrap().1;
    }
    let visible = point - translation;
    assert!(viewport.contains(visible), "{point:?} is clipped at {visible:?}");
    visible
}

fn help_menu_action(
    ui: &mut Ui<'_>,
    renderer: &mut Renderer,
    body: Point,
    size: Size<u32>,
    index: usize,
) -> Vec<Message> {
    assert!(
        send(
            ui,
            renderer,
            at(body),
            &[Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right))],
        )
        .is_empty()
    );
    let line_height = iced::advanced::text::LineHeight::default().to_absolute(12.0.into());
    let item_height = f32::from(line_height) + 10.0;
    let menu_height = 6.0 + 5.0 * item_height;
    let top = if body.y + menu_height > size.height as f32 {
        (body.y - menu_height).max(0.0)
    } else {
        body.y
    };
    let left = body.x.min(size.width as f32 - 140.0);
    let item = Point::new(left + 24.0, top + 3.0 + item_height * (index as f32 + 0.5));
    click(ui, renderer, item)
}

fn gap_10_fixture(editing: bool) -> Fixture {
    let mut app = fixture();
    app.cron_settings.jobs_loading = false;
    app.cron_settings.save_error = Some("Fixture schedule error".into());
    app.cron_settings.add_draft.editor_tab = CronEditorTab::Advanced;
    app.cron_settings.edit_draft.editor_tab = CronEditorTab::Advanced;
    if editing {
        app.cron_settings.active_tab = CronSettingsTab::Jobs;
        app.cron_settings.jobs = vec![super::views::job(JOB_ID)];
        app.cron_settings.editing_job_id = Some(JOB_ID.into());
    } else {
        app.cron_settings.active_tab = CronSettingsTab::Add;
        app.cron_settings.show_add_modal = true;
    }
    app
}

fn gap_10_view(app: &Fixture) -> Element<'_, Message> {
    view_overlays(app, frame(view(app)))
}

fn gap_10_draft(app: &mut Fixture, editing: bool) -> &mut crate::state::CronJobDraft {
    if editing { &mut app.cron_settings.edit_draft } else { &mut app.cron_settings.add_draft }
}

fn assert_body_hides(ui: &mut Ui<'_>, renderer: &Renderer, explanation: &str) {
    assert!(
        geometry(ui, renderer).labels.iter().all(|(label, _)| label != explanation),
        "static explanation is still shown in the form: {explanation}"
    );
}

fn assert_gap_10_help(
    app: &Fixture,
    ui: &mut Ui<'_>,
    renderer: &mut Renderer,
    size: Size<u32>,
    keys: (&str, &str),
) {
    let tr = I18n::new(app.desktop_locale);
    let (title, explanation) = (tr.__(keys.0), tr.__(keys.1));
    assert_body_hides(ui, renderer, explanation);
    let bounds = geometry(ui, renderer).labels.iter().rfind(|(label, _)| label == title).unwrap().1;
    let icon = reveal_form_point(
        ui,
        renderer,
        Point::new(bounds.x + bounds.width + 15.0, bounds.center_y()),
    );
    let tag = format!("gap-10-{:?}-{}-{title}", app.desktop_locale, size.width);
    let idle = capture(
        ui,
        renderer,
        &app.app_theme,
        size,
        &format!("{tag}-idle"),
        mouse::Cursor::Unavailable,
    );
    assert!(
        send(ui, renderer, at(icon), &[Event::Mouse(mouse::Event::CursorMoved { position: icon })])
            .is_empty()
    );
    let hover = capture(ui, renderer, &app.app_theme, size, &format!("{tag}-hover"), mouse::Cursor::Unavailable);
    assert!(idle != hover, "{title}: hovering opens help");
    assert!(click(ui, renderer, icon).is_empty());
    let pinned = capture(
        ui,
        renderer,
        &app.app_theme,
        size,
        &format!("{tag}-pinned"),
        mouse::Cursor::Unavailable,
    );
    assert!(idle != pinned, "{title}: the help card did not stay open");
    let side = if icon.x < size.width as f32 / 2.0 { 29.0 } else { -29.0 };
    let body = Point::new(icon.x + side, icon.y + 5.0);
    let expected = if keys.1 == WORKDAY_EXAMPLE {
        format!("{}\n{}", tr.__(CRON_FORMAT_HELP), explanation)
    } else {
        explanation.to_owned()
    };
    let messages = help_menu_action(ui, renderer, body, size, 0);
    assert!(
        matches!(messages.as_slice(), [Message::CopyCode(value)] if value == &expected),
        "{title}: the card did not expose its localized explanation: {messages:?}"
    );
    assert!(key_at(ui, renderer, Named::Escape).is_empty(), "{title}: Escape closed the parent");
    let closed = capture(
        ui,
        renderer,
        &app.app_theme,
        size,
        &format!("{tag}-closed"),
        mouse::Cursor::Unavailable,
    );
    assert!(idle == closed, "{title}: Escape did not dismiss the help card");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn settings_help_gap_10_add_shell_hides_task_type_explanation() {
    if !isolated("settings_help_gap_10_add_shell_hides_task_type_explanation") {
        return;
    }
    let mut renderer = renderer().await;
    let mut app = gap_10_fixture(false);
    app.desktop_locale = DesktopLocale::TraditionalChinese;
    app.app_theme = Theme::Dark;
    app.cron_settings.add_draft.job_type = CronAddJobType::Shell;
    app.cron_settings.add_draft.project_path = PROJECT.into();
    let tr = I18n::new(app.desktop_locale);
    let size = Size::new(420, 740);
    let mut ui = scene(gap_10_view(&app), &mut renderer, size);
    for help in [
        ("任务类型", JOB_TYPE_HELP),
        ("执行后删除", "适合指定时间的一次性任务。"),
    ] {
        assert_gap_10_help(&app, &mut ui, &mut renderer, size, help);
    }
    let positions = geometry(&mut ui, &renderer);
    for label in ["Fixture schedule error", tr.__("运行成功后删除任务")] {
        assert!(positions.label(label).width > 0.0);
    }

    assert!(positions.labels.iter().all(|(label, _)| label != tr.__("项目路径")));
    assert!(positions.inputs.iter().all(|(value, _)| value != PROJECT));
    let submit = positions.label(tr.__("保存"));
    assert_fits(submit, size);
    let submit = submit.center();
    assert!(click(&mut ui, &mut renderer, submit).is_empty(), "未预览的新增草稿不能保存");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn settings_help_gap_10_edit_agent_renders_wake_help_and_delivery() {
    if !isolated("settings_help_gap_10_edit_agent_renders_wake_help_and_delivery") {
        return;
    }
    let mut renderer = renderer().await;
    let mut app = gap_10_fixture(true);
    app.desktop_locale = DesktopLocale::English;
    app.app_theme = Theme::Light;
    app.cron_settings.edit_draft.job_type = CronAddJobType::Agent;
    let tr = I18n::new(app.desktop_locale);
    let size = Size::new(640, 700);
    let mut ui = scene(gap_10_view(&app), &mut renderer, size);
    assert_gap_10_help(
        &app,
        &mut ui,
        &mut renderer,
        size,
        ("唤醒", "保留唤醒标记，供桌面侧识别需要关注的任务。"),
    );
    let positions = geometry(&mut ui, &renderer);
    assert!(positions.label("Fixture schedule error").width > 0.0);
    assert!(positions.labels.iter().all(|(label, _)| label != tr.__("投递目标")));

    let delivery_tab = positions.label(tr.__("结果投递")).center();
    let messages = click(&mut ui, &mut renderer, delivery_tab);
    assert!(matches!(messages.as_slice(), [Message::Settings(SettingsMessage::CronEditorTabSelected {
        editing: true, tab: CronEditorTab::Delivery,
    })]));
    drop(ui);
    let [Message::Settings(event)] = messages.as_slice() else { unreachable!() };
    drop(update(&mut app, event.clone()));
    let mut ui = scene(gap_10_view(&app), &mut renderer, size);
    let positions = geometry(&mut ui, &renderer);
    let toggle =
        reveal_form_point(&mut ui, &mut renderer, positions.label(tr.__("启用")).center());
    assert!(matches!(
        click(&mut ui, &mut renderer, toggle).as_slice(),
        [Message::Settings(SettingsMessage::CronJobEditDeliveryEnabledToggled(true))]
    ));
    drop(ui);

    let draft = &mut app.cron_settings.edit_draft;
    draft.delivery_enabled = true;
    let mut ui = scene(gap_10_view(&app), &mut renderer, size);
    let positions = geometry(&mut ui, &renderer);
    assert!(positions.labels.iter().all(|(label, _)| label != tr.__("投递目标")));
    assert!(positions.label(tr.__("本任务的群 Webhook")).width > 0.0);
    let toggle = reveal_form_point(
        &mut ui,
        &mut renderer,
        positions.label(tr.__("投递失败不影响任务状态")).center(),
    );
    assert!(matches!(
        click(&mut ui, &mut renderer, toggle).as_slice(),
        [Message::Settings(SettingsMessage::CronJobEditDeliveryBestEffortToggled(false))]
    ));
    for (key, action) in
        [("保存", SettingsMessage::CronJobEditSave), ("取消", SettingsMessage::CronJobEditCanceled)]
    {
        let bounds = geometry(&mut ui, &renderer).label(tr.__(key));
        assert_fits(bounds, size);
        let messages = click(&mut ui, &mut renderer, bounds.center());
        if key == "保存" {
            assert!(messages.is_empty());
        } else {
            assert!(
                matches!(messages.as_slice(), [Message::Settings(actual)] if std::mem::discriminant(actual) == std::mem::discriminant(&action))
            );
        }
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn settings_help_gap_10_advanced_hides_workday_example() {
    if !isolated("settings_help_gap_10_advanced_hides_workday_example") {
        return;
    }
    let mut renderer = renderer().await;
    let size = Size::new(420, 740);
    for editing in [false, true] {
        let mut app = gap_10_fixture(editing);
        let draft = gap_10_draft(&mut app, editing);
        draft.editor_tab = CronEditorTab::Basic;
        draft.schedule_draft = Some(crate::state::CronScheduleDraft {
            rule: crate::state::CronScheduleRule::Advanced("0 9 * * MON-FRI".into()),
            ..Default::default()
        });
        let mut ui = scene(gap_10_view(&app), &mut renderer, size);
        let positions = geometry(&mut ui, &renderer);
        assert!(
            positions.label("5 字段：分 时 日 月 星期；6 字段在最前增加秒。").width
                > 0.0
        );
        let point =
            reveal_form_point(&mut ui, &mut renderer, positions.input("0 9 * * MON-FRI").center());
        assert!(click(&mut ui, &mut renderer, point).is_empty());
        assert!(key_at(&mut ui, &mut renderer, Named::End).is_empty());
        assert!(matches!(key_at(&mut ui, &mut renderer, Named::Backspace).as_slice(),
            [Message::Settings(SettingsMessage::CronScheduleDraftChanged { editing: actual, draft })]
            if *actual == editing && matches!(&draft.rule, crate::state::CronScheduleRule::Advanced(value) if value == "0 9 * * MON-FR")));
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn cron_agent_and_model_choices_share_composer() {
    if !isolated("cron_agent_and_model_choices_share_composer") {
        return;
    }
    let mut renderer = renderer().await;
    let mut app = fixture();
    app.desktop_locale = DesktopLocale::SimplifiedChinese;
    app.cron_settings.active_tab = CronSettingsTab::Add;
    app.cron_settings.show_add_modal = true;
    app.cron_settings.add_draft.project_path = PROJECT.into();
    app.cron_settings.add_draft.editor_picker = Some(CronEditorPicker::Model);
    app.acp_agents = vec!["main".into(), "codex".into()];
    use desktop_chat_input::input_panel::execution_model_picker::Action as ModelAction;
    use desktop_settings_providers::state::{ModelSummary, ProviderModelsSummary};
    use vw_api_acp_model::acp_model_source::{AcpModelSource, AcpModelSourceCapability};
    let providers = vec![ProviderModelsSummary {
        id: "deepseek".into(),
        name: "DeepSeek".into(),
        models: vec![ModelSummary {
            id: "deepseek-v4".into(), name: "deepseek-v4".into(), enabled: true,
            toolcall: true, attachment: false, context_limit: 128_000, detail: Default::default(),
        }],
    }];
    let size = Size::new(960, 740);
    for theme in [Theme::Light, Theme::Dark] {
        app.app_theme = theme.clone();
        app.cron_settings.execution_catalog = Some(Ok(CronExecutionCatalog {
            models: Some(providers.clone()),
            tools: Some(vec!["file_read".into()]),
            ..Default::default()
        }));
        let mut ui = scene(gap_10_view(&app), &mut renderer, size);
        let positions = geometry(&mut ui, &renderer);
        for label in ["默认模型", "DeepSeek", "deepseek-v4"] {
            assert_fits(positions.label(label), size);
        }
        assert!(matches!(
            click(&mut ui, &mut renderer, positions.label("deepseek-v4").center()).as_slice(),
            [Message::Settings(SettingsMessage::CronEditorPickerChanged {
                editing: false, action: CronEditorPickerAction::Model(ModelAction::Model {
                    provider_id, model,
                }),
            })] if provider_id == "deepseek" && model == "deepseek-v4"
        ));
        capture(&mut ui, &mut renderer, &theme, size, "cron-agent-choices", mouse::Cursor::Unavailable);
        drop(ui);

        app.cron_settings.add_draft.editor_picker = Some(CronEditorPicker::Tools);
        let mut ui = scene(gap_10_view(&app), &mut renderer, size);
        let tool = desktop_chat_tools::state::localized_tool_name(
            desktop_i18n::I18n::new(app.desktop_locale), "file_read",
        );
        let bounds = geometry(&mut ui, &renderer).label(&tool);
        assert_fits(bounds, size);
        assert!(matches!(
            click(&mut ui, &mut renderer, bounds.center()).as_slice(),
            [Message::Settings(SettingsMessage::CronEditorPickerChanged {
                editing: false, action: CronEditorPickerAction::ToggleTool(id),
            })] if id == "file_read"
        ));
        drop(ui);

        app.cron_settings.add_draft.editor_picker = Some(CronEditorPicker::Model);
        app.cron_settings.add_draft.acp_agent = "codex".into();
        app.cron_settings.execution_catalog = Some(Ok(CronExecutionCatalog {
            models: Some(providers.clone()),
            acp_backend: Some("codex".into()),
            acp_sources: Some(vec![
                AcpModelSourceCapability::Supported { source: AcpModelSource::CliLocal },
                AcpModelSourceCapability::Supported { source: AcpModelSource::SessionModel },
            ]),
            ..Default::default()
        }));
        let mut ui = scene(gap_10_view(&app), &mut renderer, size);
        let positions = geometry(&mut ui, &renderer);
        assert_fits(positions.label("客户端模型"), size);
        assert_fits(positions.label("deepseek-v4"), size);
        drop(ui);
        app.cron_settings.add_draft.acp_agent.clear();
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn cron_edit_form_omits_separate_acp_selector() {
    if !isolated("cron_edit_form_omits_separate_acp_selector") {
        return;
    }
    let mut renderer = renderer().await;
    let mut app = fixture();
    app.desktop_locale = DesktopLocale::SimplifiedChinese;
    app.acp_agents = vec!["codex".into(), "claude".into()];
    app.cron_settings.editing_job_id = Some(JOB_ID.into());
    app.cron_settings.edit_draft.job_type = CronAddJobType::Agent;
    app.cron_settings.edit_draft.editor_picker = Some(CronEditorPicker::Agent);
    let size = Size::new(960, 740);
    for theme in [Theme::Light, Theme::Dark] {
        let mut ui = scene(gap_10_view(&app), &mut renderer, size);
        let positions = geometry(&mut ui, &renderer);
        let picker = positions.editor_picker_scroll.expect("agent picker scroll area");
        assert_fits(picker, size);
        assert!(picker.height <= 224.0, "{picker:?}");
        assert!(!positions.labels.iter().any(|(label, _)| label == "ACP 智能体"));
        for label in ["智能体", "codex", "claude"] {
            assert_fits(positions.label(label), size);
        }
        assert!(matches!(
            click(&mut ui, &mut renderer, positions.label("claude").center()).as_slice(),
            [Message::Settings(SettingsMessage::CronEditorPickerChanged {
                editing: true,
                action: CronEditorPickerAction::AgentSelected { id, .. },
            })] if id == "claude"
        ));
        assert!(matches!(
            key_at(&mut ui, &mut renderer, Named::Escape).as_slice(),
            [Message::Settings(SettingsMessage::CronEditorPickerChanged {
                editing: true, action: CronEditorPickerAction::Close,
            })]
        ));
        capture(
            &mut ui,
            &mut renderer,
            &theme,
            size,
            "cron-edit-agent-choices",
            mouse::Cursor::Unavailable,
        );
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn cron_add_and_edit_share_skill_picker_and_summary() {
    if !isolated("cron_add_and_edit_share_skill_picker_and_summary") {
        return;
    }
    let mut renderer = renderer().await;
    let size = Size::new(960, 740);
    for editing in [false, true] {
        let mut app = gap_10_fixture(editing);
        app.cron_settings.skill_catalog = vec![domain::SkillChoice {
            id: "review".into(),
            label: "审阅报告".into(),
            description: "检查内容".into(),
        }];
        let draft = gap_10_draft(&mut app, editing);
        draft.editor_tab = CronEditorTab::Basic;
        draft.job_type = CronAddJobType::Agent;
        draft.load_prompt(if editing { "$legacy-skill\n\n检查报告" } else { "检查报告" });
        let picker = |action| SettingsMessage::CronEditorPickerChanged { editing, action };
        drop(update(&mut app, picker(CronEditorPickerAction::Open(
            CronEditorPicker::References(Some(CronEditorReference::Skill)),
        ))));
        let mut ui = scene(gap_10_view(&app), &mut renderer, size);
        let skill = geometry(&mut ui, &renderer).label("审阅报告");
        let messages = click(&mut ui, &mut renderer, skill.center());
        let [Message::Settings(toggle @ SettingsMessage::CronEditorSkillToggled {
            editing: target,
            id,
        })] = messages.as_slice() else {
            panic!("expected skill selection: {messages:?}");
        };
        assert_eq!((*target, id.as_str()), (editing, "review"));
        drop(ui);
        drop(update(&mut app, toggle.clone()));
        drop(update(&mut app, picker(CronEditorPickerAction::Close)));

        let mut ui = scene(gap_10_view(&app), &mut renderer, size);
        let card = geometry(&mut ui, &renderer).label("已选工具与技能");
        assert!(matches!(
            click(&mut ui, &mut renderer, card.center()).as_slice(),
            [Message::Settings(SettingsMessage::CronEditorPickerChanged {
                editing: target,
                action: CronEditorPickerAction::Open(CronEditorPicker::Skills),
            })] if *target == editing
        ));
        drop(ui);
        let draft = gap_10_draft(&mut app, editing);
        assert!(draft.prompt_for_gateway().contains("$review\n\n检查报告"));
        if editing {
            assert!(draft.prompt_for_gateway().starts_with("$legacy-skill\n"));
        }
        drop(update(&mut app, picker(CronEditorPickerAction::ClearReferences)));
        assert_eq!(gap_10_draft(&mut app, editing).prompt_for_gateway(), "检查报告");
    }
}


#[tokio::test(flavor = "multi_thread")]
async fn cron_modal_renders_add_and_edit() {
    if !isolated("cron_modal_renders_add_and_edit") {
        return;
    }
    let mut renderer = renderer().await;
    let mut app = fixture();
    app.desktop_locale = DesktopLocale::SimplifiedChinese;
    let size = Size::new(900, 700);
    app.cron_settings.add_draft.editor_tab = CronEditorTab::Advanced;
    app.cron_settings.edit_draft.editor_tab = CronEditorTab::Advanced;
    for editing in [false, true] {
        app.cron_settings.show_add_modal = !editing;
        app.cron_settings.editing_job_id = editing.then(|| "job".into());
        for theme in [Theme::Light, Theme::Dark] {
            let mut ui = scene(view_overlays(&app, frame(view(&app))), &mut renderer, size);
            let positions = geometry(&mut ui, &renderer);
            assert_fits(
                positions.label(if editing { "编辑定时任务" } else { "新建定时任务" }),
                size,
            );
            assert!(positions.label("Shell").x > positions.label("任务类型").x);
            for removed in ["项目路径", "ACP 代理", "回退模型", "时区（IANA）"] {
                assert!(positions.labels.iter().all(|(label, _)| label != removed));
            }
            capture(&mut ui, &mut renderer, &theme, size, "cron-modal", mouse::Cursor::Unavailable);
            let before = geometry(&mut ui, &renderer);
            let title =
                before.label(if editing { "编辑定时任务" } else { "新建定时任务" });
            let scroll = before.scroll.unwrap().0;
            assert!(wheel(&mut ui, &mut renderer, scroll.center()).is_empty());
            let after = geometry(&mut ui, &renderer);
            assert_eq!(after.label(if editing { "编辑定时任务" } else { "新建定时任务" }), title);
            let messages = send(
                &mut ui,
                &mut renderer,
                mouse::Cursor::Unavailable,
                &[key(iced::keyboard::key::Named::Escape)],
            );
            assert!(messages.iter().any(|m| matches!(
                m,
                Message::Settings(SettingsMessage::CronJobEditCanceled)
            )));
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn cron_time_popover_keeps_form_fixed_and_opens_nested_menu() {
    if !isolated("cron_time_popover_keeps_form_fixed_and_opens_nested_menu") {
        return;
    }
    let mut renderer = renderer().await;
    let mut app = fixture();
    app.cron_settings.show_add_modal = true;
    app.cron_settings.add_draft.schedule_draft = Some(CronScheduleDraft {
        rule: CronScheduleRule::Daily { time: "09:15:00".parse().unwrap() },
        ..Default::default()
    });
    let size = Size::new(900, 700);
    let mut ui = scene(gap_10_view(&app), &mut renderer, size);
    let base = geometry(&mut ui, &renderer);
    let time = base.label("时间：09:15");
    assert!(matches!(
        click(&mut ui, &mut renderer, time.center()).as_slice(),
        [Message::Settings(SettingsMessage::CronPickerOpen { editing: false })]
    ));
    drop(ui);
    drop(update(&mut app, SettingsMessage::CronPickerOpen { editing: false }));

    let mut ui = scene(gap_10_view(&app), &mut renderer, size);
    let popup = geometry(&mut ui, &renderer);
    assert_eq!(popup.label("时间：09:15"), time);
    assert_eq!(popup.label("保存"), base.label("保存"));
    let hour = popup
        .focusables
        .iter()
        .filter(|bounds| bounds.width == 80.0)
        .min_by(|a, b| a.x.total_cmp(&b.x))
        .expect("hour select in popover");
    assert!(click(&mut ui, &mut renderer, hour.center()).is_empty());
    let menu = geometry(&mut ui, &renderer);
    assert!(menu.scrolls.len() > popup.scrolls.len());
    assert!(menu.scrolls.last().unwrap().height > 220.0);
    assert!(key_at(&mut ui, &mut renderer, Named::ArrowDown).is_empty());
    assert!(matches!(
        key_at(&mut ui, &mut renderer, Named::Enter).as_slice(),
        [Message::Settings(SettingsMessage::CronPickerTime { hour: 10, minute: 15 })]
    ));
    assert!(matches!(
        click(&mut ui, &mut renderer, base.label("高级设置").center()).as_slice(),
        [Message::Settings(SettingsMessage::CronPickerCancel)]
    ));
}

#[tokio::test(flavor = "multi_thread")]
async fn cron_repeat_popover_keeps_weekday_choices_beside_the_rules() {
    if !isolated("cron_repeat_popover_keeps_weekday_choices_beside_the_rules") {
        return;
    }
    let mut renderer = renderer().await;
    let mut app = fixture();
    app.cron_settings.show_add_modal = true;
    app.cron_settings.add_draft.job_type = CronAddJobType::Shell;
    app.cron_settings.add_draft.schedule_draft = Some(CronScheduleDraft {
        rule: CronScheduleRule::Weekly { weekdays: vec![1], time: "09:15:00".parse().unwrap() },
        ..Default::default()
    });
    let size = Size::new(900, 700);
    let mut ui = scene(gap_10_view(&app), &mut renderer, size);
    let base = geometry(&mut ui, &renderer);
    assert!(base.labels.iter().all(|(label, _)| label != "周五"));
    drop(ui);
    drop(update(
        &mut app,
        SettingsMessage::CronEditorPickerChanged {
            editing: false,
            action: CronEditorPickerAction::ToggleRepeat,
        },
    ));

    let mut ui = scene(gap_10_view(&app), &mut renderer, size);
    let popup = geometry(&mut ui, &renderer);
    let friday = popup.label("周五");
    assert!(friday.x > popup.label("每周").x);
    assert_eq!(popup.label("时间：09:15"), base.label("时间：09:15"));
    assert_eq!(popup.label("保存"), base.label("保存"));
    assert!(matches!(
        key_at(&mut ui, &mut renderer, Named::ArrowDown).as_slice(),
        [Message::Settings(SettingsMessage::CronEditorPickerChanged {
            editing: false,
            action: CronEditorPickerAction::RepeatFocused(4),
        })]
    ));
    assert!(matches!(
        click(&mut ui, &mut renderer, friday.center()).as_slice(),
        [Message::Settings(SettingsMessage::CronScheduleDraftChanged { editing: false, draft })]
            if matches!(&draft.rule, CronScheduleRule::Weekly { weekdays, .. } if weekdays.as_slice() == [1, 5])
    ));
    assert!(matches!(
        key_at(&mut ui, &mut renderer, Named::Escape).as_slice(),
        [Message::Settings(SettingsMessage::CronEditorPickerChanged {
            editing: false,
            action: CronEditorPickerAction::Close,
        })]
    ));
}

#[tokio::test(flavor = "multi_thread")]
async fn cron_validity_popover_shows_consecutive_months_and_confirms_boundaries() {
    if !isolated("cron_validity_popover_shows_consecutive_months_and_confirms_boundaries") {
        return;
    }
    let mut renderer = renderer().await;
    let mut app = fixture();
    app.cron_settings.show_add_modal = true;
    let start = chrono::NaiveDate::from_ymd_opt(2099, 12, 23).unwrap();
    let end = chrono::NaiveDate::from_ymd_opt(2100, 1, 4).unwrap();
    let original = CronScheduleDraft { start_date: Some(Some(start)), ..Default::default() };
    app.cron_settings.add_draft.schedule_draft = Some(original.clone());
    let action = |event| SettingsMessage::CronEditorPickerChanged {
        editing: false,
        action: CronEditorPickerAction::Validity(event),
    };
    drop(update(&mut app, action(ValidityAction::Toggle)));
    let mut ui = scene(gap_10_view(&app), &mut renderer, Size::new(900, 700));
    let popup = geometry(&mut ui, &renderer);
    assert!(popup.label("2099年12月").x < popup.label("2100年1月").x);
    assert_eq!(popup.label("2099年12月").y, popup.label("2100年1月").y);
    assert!(matches!(
        key_at(&mut ui, &mut renderer, Named::Escape).as_slice(),
        [Message::Settings(SettingsMessage::CronEditorPickerChanged {
            editing: false,
            action: CronEditorPickerAction::Close,
        })]
    ));
    drop(ui);
    drop(update(&mut app, action(ValidityAction::Focus(ValidityEndpoint::End))));
    drop(update(&mut app, action(ValidityAction::Pick(end))));
    assert_eq!(app.cron_settings.add_draft.effective_schedule(), original);
    drop(update(&mut app, action(ValidityAction::Confirm)));
    let draft = &app.cron_settings.add_draft;
    assert_eq!(draft.effective_schedule().end_date, Some(Some(end)));
    assert_eq!(draft.schedule_revision, 1);
    assert!(draft.editor_picker.is_none());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn cron_template_acceptance_modal_sizes_and_cancel() {
    if !isolated("cron_template_acceptance_modal_sizes_and_cancel") {
        return;
    }
    let mut renderer = renderer().await;
    let mut app = fixture();
    app.desktop_locale = DesktopLocale::SimplifiedChinese;
    for size in [Size::new(1440, 900), Size::new(900, 700), Size::new(640, 600)] {
        for theme in [Theme::Light, Theme::Dark] {
            app.app_theme = theme;
            for editing in [false, true] {
                app.cron_settings.show_add_modal = !editing;
                app.cron_settings.editing_job_id = editing.then(|| "fixture-job".into());
                let draft = if editing {
                    &mut app.cron_settings.edit_draft
                } else {
                    &mut app.cron_settings.add_draft
                };
                draft.editor_tab = CronEditorTab::Basic;
                draft.name = "中文动态任务名称 🧭".into();
                draft.prompt = "请整理今日工作并保留所有重要信息。".repeat(100);
                draft.prompt_editor = iced::widget::text_editor::Content::with_text(&draft.prompt);
                draft.skills =
                    (1..=14).map(|i| format!("fixture-skill-with-a-long-name-{i}")).collect();
                let mut ui = scene(view_overlays(&app, frame(view(&app))), &mut renderer, size);
                let before = geometry(&mut ui, &renderer);
                let title = if editing { "编辑定时任务" } else { "新建定时任务" };
                assert_fits(before.label(title), size);
                assert_fits(before.label("保存"), size);
                let scroll = before.scroll.unwrap().0;
                assert!(wheel(&mut ui, &mut renderer, scroll.center()).is_empty());
                let after = geometry(&mut ui, &renderer);
                assert_eq!(before.label(title), after.label(title));
                assert_eq!(before.label("保存"), after.label("保存"));
                assert!(after.scroll.unwrap().1.y > 0.0);
                assert!(matches!(
                    key_at(&mut ui, &mut renderer, Named::Escape).as_slice(),
                    [Message::Settings(SettingsMessage::CronJobEditCanceled)]
                ));
            }
        }
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn cron_template_acceptance_card_columns_and_selection() {
    if !isolated("cron_template_acceptance_card_columns_and_selection") {
        return;
    }
    let mut renderer = renderer().await;
    for (width, columns) in [(1416, 3), (876, 2), (536, 1)] {
        let size = Size::new(width, 1800);
        for _theme in [Theme::Light, Theme::Dark] {
            let mut ui = scene(frame(templates::view()), &mut renderer, size);
            let positions = geometry(&mut ui, &renderer);
            let catalog = crate::state::CRON_TEMPLATES;
            let first = positions.label(catalog[0].title);
            for (index, template) in catalog.iter().enumerate() {
                let bounds = positions.label(template.title);
                assert_fits(bounds, size);
                assert_fits(positions.label(template.summary), size);
                if index < columns {
                    assert!((bounds.y - first.y).abs() < 1.0);
                } else {
                    assert!(bounds.y > first.y);
                }
                assert!(matches!(
                    click(&mut ui, &mut renderer, bounds.center()).as_slice(),
                    [Message::Settings(SettingsMessage::CronTemplateSelected(id))] if *id == template.id
                ));
            }
        }
    }
}

mod list_tests;

#[tokio::test(flavor = "multi_thread")]
async fn acp_native_20_native_refresh_without_provider_directory() {
    if !isolated("acp_native_20_native_refresh_without_provider_directory") {
        return;
    }
    use desktop_chat_input::input_panel::execution_model_picker::{Action, NativeAction};
    use vw_api_acp_model::acp_model_source::{AcpModelSource, AcpModelSourceCapability};
    let mut renderer = renderer().await;
    let mut app = fixture();
    app.desktop_locale = DesktopLocale::SimplifiedChinese;
    app.cron_settings.show_add_modal = true;
    app.cron_settings.active_tab = CronSettingsTab::Add;
    let draft = &mut app.cron_settings.add_draft;
    draft.project_path = PROJECT.into();
    draft.editor_picker = Some(CronEditorPicker::Model);
    draft.acp_agent = "codex".into();
    draft.acp_model_source = Some(AcpModelSource::CliLocal);
    app.cron_settings.execution_catalog = Some(Ok(CronExecutionCatalog {
        acp_backend: Some("codex".into()),
        acp_sources: Some(vec![AcpModelSourceCapability::Supported {
            source: AcpModelSource::CliLocal,
        }]),
        ..Default::default()
    }));
    for theme in [Theme::Light, Theme::Dark] {
        app.app_theme = theme;
        let size = Size::new(960, 740);
        let mut ui = scene(gap_10_view(&app), &mut renderer, size);
        let bounds = geometry(&mut ui, &renderer).label("刷新");
        assert_fits(bounds, size);
        assert!(matches!(
            click(&mut ui, &mut renderer, bounds.center()).as_slice(),
            [Message::Settings(SettingsMessage::CronEditorPickerChanged {
                editing: false, action: CronEditorPickerAction::Model(Action::Native(NativeAction::Retry)),
            })]
        ));
    }
}
