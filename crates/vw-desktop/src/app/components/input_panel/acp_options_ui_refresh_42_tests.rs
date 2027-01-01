use super::with_modal;
use crate::app::components::input_panel::model_popover;
use crate::app::components::overlays::AboveOverlay;
use crate::app::i18n::I18n;
use crate::app::message::{SettingsMessage, ViewMessage, chat};
use crate::app::state::{ModelSummary, ProviderModelsSummary};
use crate::app::{App, Message, message::ChatMessage};
use iced::advanced::widget::{Id, Operation, operation};
use iced::advanced::{clipboard, renderer::Headless};
use iced::keyboard::{self, Key, key::Named};
use iced::widget::{Space, button as action, column, container, row, text};
use iced::{Element, Length};
use iced::{Event, Font, Point, Rectangle, Renderer, Size, Theme, Vector, mouse};
use iced_runtime::futures::futures::StreamExt;
use iced_runtime::user_interface::{Cache, UserInterface};
use config_ui::GatewayClientSystemSettingsConfig;
use vw_api_acp_model::acp_model_source::{
    AcpModelSource, AcpModelSourceCapability, AcpModelSourceRejectionReason,
};
use vw_api_acp_model::acp_session::{
    AcpChoice, AcpOptionKind, AcpSessionOption,
    AcpSessionSelection,
};

type Ui<'a> = UserInterface<'a, Message, Theme, Renderer>;
const MODEL_SCROLL: &str = "input_panel_model_popover_scroll";
const CONFIG_ID: &str = "fixture/backend-option";
const NEXT_VALUE: &str = "fixture/backend-value-2";

fn isolated(test: &str) -> bool {
    isolated_exact(&format!("{}::{test}", module_path!()))
}

fn isolated_exact(test: &str) -> bool {
    const CHILD: &str = "SHIJU_UI_REFRESH_42_CHILD";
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
    let (_, test) = test.split_once("::").unwrap();
    let output = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", test])
        .env(CHILD, "1")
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

fn fixture() -> App {
    assert_eq!(crate::app::config::gateway_client_endpoint().normalized_host(), "[");
    let mut app = App::new().0;
    app.session_state.active_session_id = Some("fixture-a".into());
    let runtime = app.current_session_runtime_mut();
    runtime.draft = Some(crate::app::state::SessionDraft {
        collaboration: Default::default(),
        project_path: "/workspace".into(),
        directory: "/workspace".into(),
        history_len: 0,
    });
    runtime.acp_agent = Some("codex".into());
    runtime.acp_model_source = AcpModelSource::SessionModel;
    runtime.acp_options_state.options.connected = true;
    runtime.acp_options_state.options.model_source_capabilities = vec![
        AcpModelSourceCapability::Supported { source: AcpModelSource::SessionModel },
        AcpModelSourceCapability::Unsupported {
            source: AcpModelSource::CliLocal,
            reason: AcpModelSourceRejectionReason::MissingCredentials,
        },
    ];
    runtime.model = format!("fixture/{}", "long-path/".repeat(12));
    runtime.acp_options_state.options.options = vec![AcpSessionOption {
        kind: AcpOptionKind::Config { id: CONFIG_ID.into() },
        name: "動態配置項目與較長的後端顯示名稱".into(),
        current: "fixture/backend-value-1".into(),
        choices: vec![
            AcpChoice { id: "fixture/backend-value-1".into(), name: "當前選項".into() },
            AcpChoice { id: NEXT_VALUE.into(), name: "待選選項".into() },
        ],
    }];
    app.model_settings.providers = vec![ProviderModelsSummary {
        id: "fixture".into(),
        name: "測試供應商".into(),
        models: (0..15)
            .map(|index| ModelSummary {
                id: format!("model-{index:02}"),
                name: if index == 13 {
                    "測試長名稱".repeat(10)
                } else {
                    format!("測試模型 {index:02}")
                },
                enabled: true,
                toolcall: true,
                attachment: false,
                context_limit: 4096,
                detail: serde_json::json!({}),
            })
            .collect(),
    }];
    app
}

async fn renderer() -> Renderer {
    {
        let mut fonts = iced::advanced::graphics::text::font_system().write().unwrap();
        for font in crate::fonts::load_all() {
            fonts.load_font(font);
        }
    }
    Renderer::new(Font::with_name("Noto Sans CJK SC"), 14.0.into(), Some("tiny-skia"))
        .await
        .unwrap()
}

fn scene<'a>(view: Element<'a, Message>, renderer: &mut Renderer, size: Size<u32>) -> Ui<'a> {
    UserInterface::build(view, viewport(size).size(), Cache::new(), renderer)
}

fn viewport(size: Size<u32>) -> Rectangle {
    Rectangle::with_size(Size::new(size.width as f32, size.height as f32))
}

fn send(ui: &mut Ui<'_>, renderer: &mut Renderer, point: Point, events: &[Event]) -> Vec<Message> {
    let mut messages = Vec::new();
    ui.update(
        events,
        mouse::Cursor::Available(point),
        renderer,
        &mut clipboard::Null,
        &mut messages,
    );
    messages
}

fn click(ui: &mut Ui<'_>, renderer: &mut Renderer, point: Point) -> Vec<Message> {
    send(
        ui,
        renderer,
        point,
        &[
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
        ],
    )
}

fn key(
    ui: &mut Ui<'_>,
    renderer: &mut Renderer,
    point: Point,
    key: Key,
    text: Option<&str>,
) -> Vec<Message> {
    send(
        ui,
        renderer,
        point,
        &[Event::Keyboard(keyboard::Event::KeyPressed {
            modified_key: key.clone(),
            key,
            physical_key: keyboard::key::Physical::Unidentified(
                keyboard::key::NativeCode::Unidentified,
            ),
            location: keyboard::Location::Standard,
            modifiers: keyboard::Modifiers::empty(),
            text: text.map(Into::into),
            repeat: false,
        })],
    )
}



fn scroll(ui: &mut Ui<'_>, renderer: &mut Renderer, point: Point, y: f32) {
    let messages = send(
        ui,
        renderer,
        point,
        &[Event::Mouse(mouse::Event::WheelScrolled {
            delta: mouse::ScrollDelta::Pixels { x: 0.0, y },
        })],
    );
    assert!(messages.is_empty(), "{messages:?}");
}

fn capture(
    ui: &mut Ui<'_>,
    renderer: &mut Renderer,
    theme: &Theme,
    size: Size<u32>,
    name: &str,
    point: Point,
) -> Vec<u8> {
    let messages = send(
        ui,
        renderer,
        point,
        &[Event::Window(iced::window::Event::RedrawRequested(iced::time::Instant::now()))],
    );
    assert!(messages.is_empty(), "{messages:?}");
    ui.draw(
        renderer,
        theme,
        &iced::advanced::renderer::Style { text_color: theme.palette().text },
        mouse::Cursor::Available(point),
    );
    let pixels = renderer.screenshot(size, 1.0, theme.palette().background);
    if let Some(directory) = std::env::var_os("SHIJU_UI_REFRESH_42_SCREENSHOTS") {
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

#[derive(Default)]
struct Bounds {
    labels: Vec<(String, Rectangle)>,
    inputs: Vec<(String, Rectangle)>,
    scrolls: Vec<(Option<Id>, Rectangle, Vector)>,
    focusable: Vec<Rectangle>,
}

impl Operation for Bounds {
    fn traverse(&mut self, children: &mut dyn FnMut(&mut dyn Operation)) {
        children(self);
    }

    fn text(&mut self, _: Option<&Id>, bounds: Rectangle, value: &str) {
        self.labels.push((value.into(), bounds));
    }

    fn text_input(
        &mut self,
        _: Option<&Id>,
        bounds: Rectangle,
        input: &mut dyn operation::TextInput,
    ) {
        self.inputs.push((input.text().into(), bounds));
    }

    fn scrollable(
        &mut self,
        id: Option<&Id>,
        bounds: Rectangle,
        _: Rectangle,
        offset: Vector,
        _: &mut dyn operation::Scrollable,
    ) {
        self.scrolls.push((id.cloned(), bounds, offset));
    }

    fn focusable(&mut self, _: Option<&Id>, bounds: Rectangle, _: &mut dyn operation::Focusable) {
        self.focusable.push(bounds);
    }
}

fn bounds(ui: &mut Ui<'_>, renderer: &Renderer) -> Bounds {
    let mut result = Bounds::default();
    ui.operate(renderer, &mut result);
    result
}

fn model_scroll(layout: &Bounds) -> &(Option<Id>, Rectangle, Vector) {
    layout
        .scrolls
        .iter()
        .find(|(id, _, _)| id.as_ref() == Some(&Id::from(MODEL_SCROLL)))
        .expect("scrollable model results")
}

fn label(layout: &Bounds, name: &str) -> Rectangle {
    layout
        .labels
        .iter()
        .find(|(text, _)| text == name)
        .unwrap_or_else(|| panic!("missing {name:?} in {:?}", layout.labels))
        .1
}

fn inside(inner: Rectangle, outer: Rectangle) {
    assert!(
        inner.width > 0.0
            && inner.height > 0.0
            && inner.x >= outer.x
            && inner.y >= outer.y
            && inner.x + inner.width <= outer.x + outer.width
            && inner.y + inner.height <= outer.y + outer.height,
        "{inner:?} outside {outer:?}",
    );
}

fn model_overlay(app: &App) -> Element<'_, Message> {
    let overlay = AboveOverlay::new(
        model_popover::model_toggle_button(app, "fixture/model-00", true),
        model_popover::model_popover_content(app, "fixture/model-00"),
    )
    .show(true)
    .block_background_events(true)
    .gap(6.0)
    .on_close(Message::View(Box::new(ViewMessage::CloseModelPopover)));
    column![
        row![
            Space::new().width(Length::Fill),
            action(text("fixture send")).on_press(Message::Chat(Box::new(ChatMessage::SendPressed)))
        ],
        Space::new().height(Length::Fill),
        overlay,
    ]
    .padding(10)
    .into()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn ui_refresh_42_model_search_stays_visible_in_short_overlay() {
    if !isolated("ui_refresh_42_model_search_stays_visible_in_short_overlay") {
        return;
    }
    let mut app = fixture();
    app.popover_visibility.model = true;
    let mut renderer = renderer().await;
    let size = Size::new(420, 300);
    let mut ui = scene(model_overlay(&app), &mut renderer, size);
    capture(&mut ui, &mut renderer, &Theme::Dark, size, "model-compact", Point::ORIGIN);
    let layout = bounds(&mut ui, &renderer);
    let search = layout
        .inputs
        .iter()
        .find(|(value, _)| value == I18n::new(app.general_settings.desktop_locale).__("搜索模型…"))
        .expect("search input is reachable above the composer")
        .1;
    let body = model_scroll(&layout).1;
    inside(search, viewport(size));
    assert!(body.height >= 72.0, "only {}px for results", body.height);
    scroll(&mut ui, &mut renderer, body.center(), -1500.0);
    assert!(model_scroll(&bounds(&mut ui, &renderer)).2.y > 0.0);
    assert!(click(&mut ui, &mut renderer, search.center()).is_empty());
    let messages =
        key(&mut ui, &mut renderer, search.center(), Key::Character("m".into()), Some("m"));
    let [Message::Settings(settings)] = messages.as_slice() else {
        panic!("expected a model query, got {messages:?}");
    };
    let SettingsMessage::ModelQueryChanged(query) = settings.as_ref() else {
        panic!("expected a model query, got {messages:?}");
    };
    assert_eq!(query, "m");
    assert!(
        key(&mut ui, &mut renderer, search.center(), Key::Named(Named::Enter), None).is_empty()
    );
    let cache = ui.into_cache();
    let task = crate::app::message::settings::update(
        &mut app,
        SettingsMessage::ModelQueryChanged(query.clone()),
    );
    let mut ui =
        UserInterface::build(model_overlay(&app), viewport(size).size(), cache, &mut renderer);
    let mut actions = iced_runtime::task::into_stream(task).expect("query scrolls to the results");
    let Some(iced_runtime::Action::Widget(mut operation)) = actions.next().await else {
        panic!("query should reset the model scroll position");
    };
    ui.operate(&renderer, operation.as_mut());
    let filtered = bounds(&mut ui, &renderer);
    let body = model_scroll(&filtered);
    assert_eq!(body.2.y, 0.0);
    inside(label(&filtered, "測試供應商"), body.1);
    capture(&mut ui, &mut renderer, &Theme::Dark, size, "model-compact-filtered", Point::ORIGIN);
    let send = label(&filtered, "fixture send").center();
    assert!(matches!(
        click(&mut ui, &mut renderer, send).as_slice(),
        [Message::View(__inner)]
     if matches!(__inner.as_ref(), ViewMessage::CloseModelPopover)));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn ui_refresh_42_close_modal_is_scoped_to_current_session() {
    if !isolated("ui_refresh_42_close_modal_is_scoped_to_current_session") { return; }
    let mut app = fixture();
    app.current_session_runtime_mut().acp_options_state.open = true;
    app.current_session_runtime_mut().acp_options_state.pending = true;
    app.session_state.active_session_id = Some("fixture-b".into());
    app.current_session_runtime_mut().acp_options_state.open = true;
    let _ = chat::update(&mut app, ChatMessage::AcpOptionsClose);
    assert!(!app.current_session_runtime().acp_options_state.open);
    app.session_state.active_session_id = Some("fixture-a".into());
    let runtime = app.current_session_runtime();
    assert!(runtime.acp_options_state.open && runtime.acp_options_state.pending);
    assert_eq!(runtime.acp_options_state.options.options[0].current, "fixture/backend-value-1");
}



#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn ui_refresh_42_acp_effort_is_editable_between_turns() {
    if !isolated("ui_refresh_42_acp_effort_is_editable_between_turns") {
        return;
    }
    let mut app = fixture();
    let runtime = app.current_session_runtime_mut();
    runtime.acp_options_state.open = true;
    runtime.acp_options_state.options.connected = false;
    runtime.acp_options_state.options.options[0].kind = AcpOptionKind::Config { id: "reasoning_effort".into() };

    let mut renderer = renderer().await;
    let base = container(Space::new()).width(Length::Fill).height(Length::Fill).into();
    let mut ui = scene(with_modal(&app, base), &mut renderer, Size::new(520, 560));
    let body = bounds(&mut ui, &renderer).scrolls[0].1;
    scroll(&mut ui, &mut renderer, body.center(), -1500.0);
    let layout = bounds(&mut ui, &renderer);
    let choice = label(&layout, "待選選項").center() - layout.scrolls[0].2;
    assert!(body.contains(choice));
    let mut messages = click(&mut ui, &mut renderer, choice);
    assert_eq!(messages.len(), 1);
    let Message::Chat(chat) = messages.remove(0) else {
        panic!("expected an ACP option selection");
    };
    let message @ ChatMessage::AcpOptionSelected(_) = *chat else {
        panic!("expected an ACP option selection");
    };
    drop(ui);
    let _ = chat::update(&mut app, message);
    assert!(app.current_session_runtime().acp_options_state.pending);
}



pub(in crate::app::components::input_panel) async fn verify_effort_entry(test: &str) {
    if !isolated_exact(test) {
        return;
    }
    let mut app = fixture();
    app.general_settings.desktop_locale = config_ui::DesktopLocale::SimplifiedChinese;
    let runtime = app.current_session_runtime_mut();
    runtime.draft = None;
    runtime.acp_agent = Some("copilot".into());
    let kind = AcpOptionKind::Config { id: "reasoning_effort".into() };
    runtime.acp_options_state.options.options[0].kind = kind.clone();
    let mut renderer = renderer().await;
    let size = Size::new(1120, 700);
    let panel = || container(Space::new()).width(Length::Fill).height(Length::Fill).into();
    {
        let mut ui = scene(super::super::view(&app), &mut renderer, size);
        let layout = bounds(&mut ui, &renderer);
        assert!(!layout.labels.iter().any(|(text, _)| text == "ACP 选项"));
    }
    {
        let picker = model_popover::model_popover_content(&app, "fixture/model-00");
        let mut ui = scene(picker, &mut renderer, size);
        let choice = label(&bounds(&mut ui, &renderer), "待選選項").center();
        assert!(matches!(
            click(&mut ui, &mut renderer, choice).as_slice(),
            [Message::Chat(__inner)]
                if matches!(__inner.as_ref(), ChatMessage::AcpOptionSelected(selection) if selection.kind == kind && selection.value == NEXT_VALUE)));
    }
    let _ = chat::update(&mut app, ChatMessage::AcpOptionsOpen);
    assert!(app.current_session_runtime().acp_options_state.open);

    let selection = |value: &str| {
        ChatMessage::AcpOptionSelected(AcpSessionSelection {
            kind: kind.clone(),
            value: value.into(),
        })
    };
    let options = app.current_session_runtime().acp_options_state.options;
    let _ = chat::update(
        &mut app,
        ChatMessage::AcpOptionsLoaded { session_id: "fixture-a".into(), result: Ok(options) },
    );
    let _ = chat::update(&mut app, selection("not-advertised"));
    assert!(!app.current_session_runtime().acp_options_state.pending);
    app.current_session_runtime_mut().request_lifecycle.is_requesting = true;
    let _ = chat::update(&mut app, selection(NEXT_VALUE));
    assert!(!app.current_session_runtime().acp_options_state.pending);
    app.current_session_runtime_mut().request_lifecycle.is_requesting = false;
    {
        let mut ui = scene(with_modal(&app, panel()), &mut renderer, size);
        let body = bounds(&mut ui, &renderer).scrolls[0].1;
        scroll(&mut ui, &mut renderer, body.center(), -1500.0);
        let layout = bounds(&mut ui, &renderer);
        let offset = layout.scrolls[0].2;
        for (name, value) in [("✓ 當前選項", "fixture/backend-value-1"), ("待選選項", NEXT_VALUE)]
        {
            let choice = label(&layout, name).center() - offset;
            assert!(matches!(
                click(&mut ui, &mut renderer, choice).as_slice(),
                [Message::Chat(__inner)] if matches!(__inner.as_ref(), ChatMessage::AcpOptionSelected(selection) if selection.value == value)));
        }
    }
    let _ = chat::update(&mut app, selection(NEXT_VALUE));
    assert!(app.current_session_runtime().acp_options_state.pending);
    {
        let mut ui = scene(with_modal(&app, panel()), &mut renderer, size);
        let body = bounds(&mut ui, &renderer).scrolls[0].1;
        scroll(&mut ui, &mut renderer, body.center(), -1500.0);
        let layout = bounds(&mut ui, &renderer);
        let choice = label(&layout, "待選選項").center() - layout.scrolls[0].2;
        assert!(click(&mut ui, &mut renderer, choice).is_empty());
    }
    let _ = chat::update(
        &mut app,
        ChatMessage::AcpOptionsLoaded {
            session_id: "fixture-a".into(),
            result: Err("fixture rejection".into()),
        },
    );
    assert!(!app.current_session_runtime().acp_options_state.pending);
    assert_eq!(
        app.current_session_runtime().acp_options_state.options.options[0].current,
        "fixture/backend-value-1"
    );
    assert_eq!(app.toast_state.active_toast.as_ref().unwrap().message, "fixture rejection");
    let mut ui = scene(with_modal(&app, panel()), &mut renderer, size);
    assert!(matches!(
        key(&mut ui, &mut renderer, Point::ORIGIN, Key::Named(Named::Escape), None).as_slice(),
        [Message::Chat(__inner)]
     if matches!(__inner.as_ref(), ChatMessage::AcpOptionsClose)));
}

#[tokio::test]
async fn windows_acp_options_refresh_preserves_session_model_and_replaces_permission_evidence() {
    use vw_api_acp_model::acp_model_source::AcpSessionModelSelection;
    use vw_api_acp_model::acp_session::{AcpAccessStatus, AcpAccessSupport};

    if !isolated("windows_acp_options_refresh_preserves_session_model_and_replaces_permission_evidence") {
        return;
    }
    let mut app = fixture();
    app.general_settings.desktop_locale = config_ui::DesktopLocale::English;
    let runtime = app.current_session_runtime_mut();
    runtime.draft = None;
    let mut options = runtime.acp_options_state.options.clone();
    options.acp_model_source = AcpModelSource::SessionModel;
    options.selected_model = Some(AcpSessionModelSelection {
        source: AcpModelSource::SessionModel,
        provider_id: Some("fixture".into()),
        model: Some("model-03".into()),
    });
    options.access_status = Some(AcpAccessStatus {
        requested: true,
        backend: "codex".into(),
        version: None,
        support: AcpAccessSupport::Native,
        explanation: "当前原生权限控制已确认；仍受后端与组织策略约束".into(),
    });
    let refresh = |app: &mut App, result| {
        let _ = chat::update(app, ChatMessage::AcpOptionsOpen);
        let _ = chat::update(app, ChatMessage::AcpOptionsLoaded {
            session_id: "fixture-a".into(),
            result,
        });
    };
    refresh(&mut app, Ok(options.clone()));
    assert_eq!(app.current_session_runtime().model, "fixture/model-03");
    refresh(&mut app, Err("gateway unavailable".into()));
    let failed = app.current_session_runtime();
    assert_eq!(failed.model, "fixture/model-03");
    assert_eq!(failed.acp_options_state.options.access_status.unwrap().support, AcpAccessSupport::Failed);

    options.selected_model = None;
    options.access_status = Some(AcpAccessStatus {
        requested: false,
        backend: "codex".into(),
        version: None,
        support: AcpAccessSupport::Unavailable,
        explanation: "按工作区安全边界审批；后端原生工具可能有额外限制".into(),
    });
    refresh(&mut app, Ok(options));
    let confirmed = app.current_session_runtime();
    assert_eq!(confirmed.acp_model_source, AcpModelSource::SessionModel);
    assert_eq!(confirmed.model, "fixture/model-03");
    assert!(!confirmed.acp_options_state.options.access_status.unwrap().requested);
    assert!(!confirmed.acp_options_state.pending);

    let mut renderer = renderer().await;
    let base = container(Space::new()).width(Length::Fill).height(Length::Fill).into();
    let mut ui = scene(with_modal(&app, base), &mut renderer, Size::new(1120, 700));
    let layout = bounds(&mut ui, &renderer);
    label(&layout, "Approvals follow workspace safety boundaries. Native tools may have additional restrictions.");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn native_model_permissions_follow_the_session_grant() {
    use desktop_session::message::chat::native::NativeAction;
    use vw_api_acp_model::native_options::*;

    if !isolated("native_model_permissions_follow_the_session_grant") {
        return;
    }
    let mut app = fixture();
    app.general_settings.desktop_locale = config_ui::DesktopLocale::SimplifiedChinese;
    app.navigation_tabs.project_path = Some("/workspace".into());
    app.popover_visibility.model = true;
    let runtime = app.current_session_runtime_mut();
    runtime.acp_model_source = AcpModelSource::CliLocal;
    runtime.full_access_initialized = true;
    runtime.acp_options_state.options.model_source_capabilities =
        vec![AcpModelSourceCapability::Supported { source: AcpModelSource::CliLocal }];
    let native = &mut runtime.acp_options_state.native;
    native.bind("codex");
    native.start(NativeAction::Load);
    let generation = native.take_native_request().unwrap().generation;
    let catalog = AcpNativeCatalog {
        backend: "codex".into(),
        options: vec![
            AcpNativeOption {
                address: AcpNativeAddress::Config("mode".into()),
                name: "Private".into(),
                category: None,
                description: None,
                current: None,
                state: AcpNativeState::Default,
                kind: AcpNativeKind::Unsupported("private".into()),
                read_only: Some(AcpNativeReadOnly::Permission),
            },
            AcpNativeOption {
                address: AcpNativeAddress::Config("collaboration_mode".into()),
                name: "Collaboration mode".into(),
                category: Some("collaboration_mode".into()),
                description: None,
                current: Some(AcpNativeValue::Select("default".into())),
                state: AcpNativeState::Confirmed,
                kind: AcpNativeKind::Select(vec![AcpNativeChoice {
                    id: "default".into(),
                    name: "Default".into(),
                    description: None,
                    group: None,
                    unavailable: false,
                }]),
                read_only: Some(AcpNativeReadOnly::UnknownSemantics),
            },
        ],
    };
    assert!(native.apply_native_response(generation, AcpNativeResponse::Catalog(catalog)));
    let mut renderer = renderer().await;
    for (full, saving) in [(false, false), (true, false), (true, true)] {
        let runtime = app.current_session_runtime_mut();
        runtime.full_access_enabled = full;
        runtime.full_access_saving = saving;
        let mut ui = scene(model_overlay(&app), &mut renderer, Size::new(640, 700));
        let layout = bounds(&mut ui, &renderer);
        assert!(!layout.labels.iter().any(|(name, _)| {
            name.starts_with("Private") || name.starts_with("Collaboration mode")
        }));
        let (selected, other) = if full {
            ("✓ 完全访问权限", "审批模式")
        } else {
            ("✓ 审批模式", "完全访问权限")
        };
        assert!(click(&mut ui, &mut renderer, label(&layout, selected).center()).is_empty());
        let messages = click(&mut ui, &mut renderer, label(&layout, other).center());
        if saving {
            assert!(messages.is_empty());
        } else {
            assert!(matches!(
                messages.as_slice(),
                [Message::Chat(__inner)]
             if matches!(__inner.as_ref(), ChatMessage::ToggleFullAccessPermission)));
        }
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn acp_native_17_draft_click_confirm_and_first_send_without_providers() {
    use desktop_session::message::chat::native::{NativeAction, NativeReply};
    use vw_api_acp_model::native_options::*;
    if !isolated("acp_native_17_draft_click_confirm_and_first_send_without_providers") {
        return;
    }
    let mut app = fixture();
    app.model_settings.providers.clear();
    app.session_state.active_session_id = None;
    app.navigation_tabs.project_path = Some("/workspace".into());
    app.workspace_state.project_id = Some("workspace".into());
    app.popover_visibility.model = true;
    let runtime = app.current_session_runtime_mut();
    runtime.agent = Some("writer".into());
    runtime.acp_agent = Some("codex".into());
    runtime.acp_model_source = AcpModelSource::CliLocal;
    runtime.acp_options_state.options.model_source_capabilities = vec![
        AcpModelSourceCapability::Supported { source: AcpModelSource::CliLocal },
    ];
    runtime.input_editor = iced::widget::text_editor::Content::with_text("keep this draft");
    let _ = chat::update(&mut app, ChatMessage::AcpNative(NativeAction::Load));
    let respond = |app: &mut App, id: &str| {
        let options = &app.current_session_runtime_ref().unwrap().acp_options_state;
        let reply = NativeReply {
            scope: options.native_scope.clone().unwrap(),
            generation: options.native.generation(),
            response: AcpNativeResponse::Catalog(AcpNativeCatalog {
                backend: "codex".into(),
                options: vec![AcpNativeOption {
                    address: AcpNativeAddress::Model, category: Some("model".into()),
                    name: "Model".into(), description: None, read_only: None,
                    current: Some(AcpNativeValue::Select(id.into())),
                    state: AcpNativeState::Confirmed,
                    kind: AcpNativeKind::Select(["A", "组织/B 2"].into_iter().map(|value| {
                        AcpNativeChoice { id: value.into(), name: value.into(), group: None, description: None, unavailable: false }
                    }).collect()),
                }],
            }),
        };
        assert_eq!(reply.scope.agent, "writer");
        assert!(reply.scope.session.is_none());
        let _ = chat::update(app, ChatMessage::AcpNativeLoaded(reply));
    };
    respond(&mut app, "A");
    let mut renderer = renderer().await;
    let message = {
        let mut ui = scene(model_overlay(&app), &mut renderer, Size::new(640, 700));
        let point = label(&bounds(&mut ui, &renderer), "组织/B 2").center();
        let mut messages = click(&mut ui, &mut renderer, point);
        let Message::Chat(chat) = messages.remove(0) else {
            panic!("expected typed model selection")
        };
        let message @ ChatMessage::AcpNative(NativeAction::Select(_)) = *chat else {
            panic!("expected typed model selection")
        };
        message
    };
    let _ = chat::update(&mut app, message);
    assert!(app.current_session_runtime().native_blocked());
    respond(&mut app, "组织/B 2");
    assert_eq!(app.current_session_runtime().input_editor.text(), "keep this draft");
    assert_eq!(model_popover::native_picker(&app.current_session_runtime())
        .native_summary(I18n::new(app.general_settings.desktop_locale)).0, "组织/B 2");
    let _ = chat::update(&mut app, ChatMessage::AgentInstallationChecked {
        session_id: None, agent: Some("writer".into()), backend: "codex".into(),
        query: Some("keep this draft".into()), result: Ok([("codex".into(), true)].into()),
    });
    let runtime = app.current_session_runtime();
    let request = runtime.request_lifecycle.active_agent_request.unwrap();
    assert!(request.model.is_none() && request.reasoning_effort.is_none());
    assert_eq!(request.acp_native_selection.as_ref().unwrap().values[0].value,
        AcpNativeValue::Select("组织/B 2".into()));
    let _ = chat::update(&mut app, ChatMessage::AcpNative(NativeAction::Reset));
    assert!(!app.current_session_runtime().acp_options_state.native.native_pending());
}

#[test]
fn acp_native_17_live_change_reopen_and_rejection_keep_input() {
    use desktop_session::message::chat::native::{NativeAction, NativeReply};
    use vw_api_acp_model::native_options::*;
    if !isolated("acp_native_17_live_change_reopen_and_rejection_keep_input") {
        return;
    }
    let mut app = fixture();
    app.navigation_tabs.project_path = Some("/workspace".into());
    let runtime = app.current_session_runtime_mut();
    runtime.draft = None;
    runtime.agent = Some("writer".into());
    runtime.acp_model_source = AcpModelSource::CliLocal;
    runtime.acp_options_state.options.model_source_capabilities = vec![
        AcpModelSourceCapability::Supported { source: AcpModelSource::CliLocal },
    ];
    runtime.input_editor = iced::widget::text_editor::Content::with_text("next");
    let address = AcpNativeAddress::Config("fast".into());
    let apply = |app: &mut App, value| {
        let options = &app.current_session_runtime_ref().unwrap().acp_options_state;
        let scope = options.native_scope.clone().unwrap();
        assert_eq!(scope.session.as_deref(), Some("fixture-a"));
        let reply = NativeReply {
            scope, generation: options.native.generation(),
            response: AcpNativeResponse::Catalog(AcpNativeCatalog {
                backend: "codex".into(),
                options: vec![AcpNativeOption {
                    address: address.clone(), category: Some("speed".into()), name: "Fast".into(),
                    description: None, read_only: None, state: AcpNativeState::Confirmed,
                    kind: AcpNativeKind::Boolean, current: Some(AcpNativeValue::Boolean(value)),
                }],
            }),
        };
        let _ = chat::update(app, ChatMessage::AcpNativeLoaded(reply));
    };
    let select = |value| ChatMessage::AcpNative(NativeAction::Select(AcpNativeEntry {
        address: address.clone(), value: AcpNativeValue::Boolean(value),
    }));
    let _ = chat::update(&mut app, ChatMessage::AcpNative(NativeAction::Load));
    apply(&mut app, false);
    let _ = chat::update(&mut app, select(true));
    assert!(app.current_session_runtime().native_blocked());
    apply(&mut app, true);
    assert!(!app.current_session_runtime().native_blocked());
    app.current_session_runtime_mut().acp_options_state.clear_native();
    let _ = chat::update(&mut app, ChatMessage::AcpNative(NativeAction::Load));
    apply(&mut app, true);
    let runtime = app.current_session_runtime();
    assert_eq!(runtime.acp_options_state.native.acp_native_selection().unwrap().values[0].value,
        AcpNativeValue::Boolean(true));
    let _ = chat::update(&mut app, select(false));
    let options = &app.current_session_runtime_ref().unwrap().acp_options_state;
    let rejection = NativeReply {
        scope: options.native_scope.clone().unwrap(), generation: options.native.generation(),
        response: AcpNativeResponse::Failed(AcpNativeError::Rejected),
    };
    let _ = chat::update(&mut app, ChatMessage::AcpNativeLoaded(rejection));
    assert!(app.current_session_runtime().native_blocked());
    assert_eq!(app.current_session_runtime().input_editor.text(), "next");
}
