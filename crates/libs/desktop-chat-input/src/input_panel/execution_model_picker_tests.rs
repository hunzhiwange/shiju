use super::execution_model_picker::{Action, Agent, Catalog, Context, NativeAction, Picker};
use desktop_settings_providers::state::{ModelSummary, ProviderModelsSummary};
use vw_api_acp_model::acp_model_source::{
    AcpModelSource::{CliLocal, SessionModel},
    AcpModelSourceCapability::{Supported, Unsupported},
    AcpModelSourceRejectionReason, AcpSessionModelSelection,
};
use vw_api_acp_model::native_options::*;
use vw_api_chat_identity::ReasoningEffortDto::{High, Low, Max, Xhigh};

const ID: &str = "test-execution-picker";
const BOTH: &[vw_api_acp_model::acp_model_source::AcpModelSourceCapability] =
    &[Supported { source: CliLocal }, Supported { source: SessionModel }];

fn provider() -> ProviderModelsSummary {
    ProviderModelsSummary {
        id: "shiju".into(),
        name: "ShiJu".into(),
        models: [
            ("team/reasoning", true, true, true),
            ("basic", false, true, true),
            ("disabled", true, false, true),
            ("no-tools", true, true, false),
        ]
        .into_iter()
        .map(|(id, reasoning, enabled, toolcall)| ModelSummary {
            id: id.into(),
            name: id.into(),
            enabled,
            toolcall,
            attachment: false,
            context_limit: 8192,
            detail: serde_json::json!({
                "api": { "id": "o3", "adapter": "openai-compatible" },
                "capabilities": {
                    "reasoning": reasoning,
                    "reasoning_options": [{"type": "effort", "values": ["low", "high", "max"]}]
                }
            }),
        })
        .collect(),
    }
}

fn shiju(catalog: Catalog<'_>) -> Context<'_> {
    Context { agent: Agent::ShiJu { default_model: Some("shiju/team/reasoning") }, catalog }
}

fn codex(catalog: Catalog<'_>) -> Context<'_> {
    Context { agent: Agent::Acp { backend: "codex", sources: Some(BOTH) }, catalog }
}

fn select(picker: &mut Picker, context: Context<'_>, model: &str) {
    apply(picker, context, Action::Model { provider_id: "shiju".into(), model: model.into() });
}

fn apply(picker: &mut Picker, context: Context<'_>, action: Action) {
    drop(picker.update::<()>(context, ID, action));
}

#[test]
fn execution_model_picker_clears_stale_effort() {
    let providers = [provider()];
    let context = shiju(Catalog::Ready(&providers));
    let mut picker = Picker::default();
    assert!(picker.can_submit(context));
    apply(&mut picker, context, Action::Reasoning(Some(High)));
    assert_eq!(picker.reasoning_effort, Some(High));
    select(&mut picker, context, "team/reasoning");
    assert_eq!(picker.reasoning_effort, Some(High));
    select(&mut picker, context, "basic");
    assert_eq!(picker.reasoning_effort, None);
    apply(&mut picker, context, Action::Reasoning(Some(High)));
    assert_eq!(picker.reasoning_effort, None);
    apply(&mut picker, context, Action::DefaultModel);
    assert_eq!(picker.model, None);
    apply(&mut picker, context, Action::Reasoning(Some(Low)));
    assert_eq!(picker.reasoning_effort, Some(Low));
}

#[test]
fn execution_model_picker_switches_acp_sources_and_intersects_efforts() {
    let providers = [provider()];
    let context = codex(Catalog::Ready(&providers));
    let mut picker = Picker::new(None, Some(Max));
    picker.reconcile(context);
    assert_eq!(picker.model, None);
    assert_eq!(picker.reasoning_effort, None);
    assert!(!picker.can_submit(context));
    select(&mut picker, context, "disabled");
    select(&mut picker, context, "no-tools");
    assert!(!picker.can_submit(context));

    select(&mut picker, context, "team/reasoning");
    let selection = picker.model.as_ref().unwrap();
    assert_eq!(selection.source, SessionModel);
    assert_eq!(selection.provider_id.as_deref(), Some("shiju"));
    assert_eq!(selection.model.as_deref(), Some("shiju/team/reasoning"));
    assert!(picker.can_submit(context));
    apply(&mut picker, context, Action::Reasoning(Some(Max)));
    assert_eq!(picker.reasoning_effort, None);
    apply(&mut picker, context, Action::Reasoning(Some(High)));
    apply(&mut picker, context, Action::Source(CliLocal));
    assert_eq!(picker.reasoning_effort, None);
    assert_eq!(
        picker.model,
        Some(AcpSessionModelSelection { source: CliLocal, ..Default::default() }),
    );
    apply(&mut picker, context, Action::Reasoning(Some(Xhigh)));
    assert_eq!(picker.reasoning_effort, None);
    apply(&mut picker, context, Action::Source(SessionModel));
    assert_eq!(picker.reasoning_effort, None);
    assert!(!picker.can_submit(context));
}

#[test]
fn execution_model_picker_ignores_undeclared_native_efforts() {
    let mut picker = Picker::default();
    let catalog = Catalog::Ready(&[]);
    let context = Context { agent: Agent::Acp { backend: "codex", sources: None }, catalog };
    picker.reconcile(context);
    assert_eq!(picker.model, None);
    assert!(!picker.can_submit(context));

    let capabilities = [
        Supported { source: CliLocal },
        Unsupported { source: SessionModel, reason: AcpModelSourceRejectionReason::UnsupportedCli },
    ];
    let context =
        Context { agent: Agent::Acp { backend: "codex", sources: Some(&capabilities) }, catalog };
    apply(&mut picker, context, Action::Source(SessionModel));
    assert_eq!(picker.model, None);
    assert!(!picker.can_submit(context));
    apply(&mut picker, context, Action::Source(CliLocal));
    assert_eq!(picker.model.as_ref().unwrap().source, CliLocal);
    apply(&mut picker, context, Action::Reasoning(Some(Xhigh)));
    assert_eq!(picker.reasoning_effort, None);
    apply(&mut picker, context, Action::Reasoning(Some(High)));
    assert_eq!(picker.reasoning_effort, None);

    picker.reconcile(Context {
        agent: Agent::Acp { backend: "codex", sources: Some(&[]) },
        ..context
    });
    assert_eq!(picker.model, None);
    assert_eq!(picker.reasoning_effort, None);
}

#[test]
fn execution_model_picker_cleans_invalid_models_only_after_catalog_loads() {
    let saved = AcpSessionModelSelection {
        model: Some("shiju/team/reasoning".into()),
        ..Default::default()
    };
    let mut picker = Picker::new(Some(saved), Some(High));
    for catalog in [Catalog::Loading, Catalog::Unavailable] {
        let context = shiju(catalog);
        picker.reconcile(context);
        assert_eq!(picker.model.as_ref().unwrap().model.as_deref(), Some("shiju/team/reasoning"));
        assert_eq!(picker.reasoning_effort, Some(High));
        assert!(!picker.can_submit(context));
    }
    let providers = [provider()];
    picker.reconcile(shiju(Catalog::Ready(&providers)));
    assert_eq!(picker.model.as_ref().unwrap().provider_id.as_deref(), Some("shiju"));
    picker.reconcile(shiju(Catalog::Ready(&[])));
    assert_eq!(picker.model, None);
    assert_eq!(picker.reasoning_effort, None);
    assert!(picker.can_submit(shiju(Catalog::Ready(&[]))));
}

use iced::advanced::clipboard;
use iced::advanced::widget::{Id, Operation, operation::Focusable};
use iced::keyboard::{self, Key, key::Named};
use iced::widget::{Space, button, column, container, text};
use iced::{Event, Point, Rectangle, Size, mouse};
use iced_runtime::user_interface::{Cache, UserInterface};

#[derive(Debug, Clone, PartialEq)]
enum Form {
    Picker(Action),
    Agent(String),
    SearchAgents(String),
    Confirm,
    Cancel,
}

fn view(picker: &Picker, context: Context<'_>) -> iced::Element<'static, Form> {
    let i18n = desktop_i18n::I18n::new(config_ui::DesktopLocale::English);
    desktop_ui_controls::system_settings_common::settings_modal_overlay_with_escape(
        Space::new().into(),
        Form::Cancel,
        container(column![
            picker.view(context, i18n, ID).map(Form::Picker),
            Space::new().height(255),
            button(text("Confirm")).on_press(Form::Confirm),
        ])
        .width(360),
    )
}

#[derive(Default)]
struct LayoutProbe {
    focus: Option<Id>,
    controls: Vec<(Id, Rectangle)>,
    text: Vec<String>,
    labels: Vec<(String, Rectangle)>,
}

impl Operation for LayoutProbe {
    fn focusable(&mut self, id: Option<&Id>, bounds: Rectangle, state: &mut dyn Focusable) {
        if let Some(id) = id {
            self.controls.push((id.clone(), bounds));
            if state.is_focused() {
                self.focus = Some(id.clone());
            }
        }
    }

    fn text(&mut self, _: Option<&Id>, bounds: Rectangle, value: &str) {
        self.labels.push((value.to_owned(), bounds));
        self.text.push(value.to_owned());
    }

    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
        operate(self);
    }
}

fn id(target: &str) -> Id {
    Id::from(format!("{ID}:execution-model:{target}"))
}

fn key(named: Named) -> Event {
    Event::Keyboard(keyboard::Event::KeyPressed {
        key: Key::Named(named),
        modified_key: Key::Named(named),
        physical_key: keyboard::key::Physical::Unidentified(
            keyboard::key::NativeCode::Unidentified,
        ),
        location: keyboard::Location::Standard,
        modifiers: keyboard::Modifiers::empty(),
        text: None,
        repeat: false,
    })
}

fn deliver(
    ui: &mut UserInterface<'_, Form, iced::Theme, iced::Renderer>,
    renderer: &mut iced::Renderer,
    event: Event,
    point: Point,
) -> Vec<Form> {
    let mut messages = Vec::new();
    let (_, statuses) = ui.update(
        &[event],
        mouse::Cursor::Available(point),
        renderer,
        &mut clipboard::Null,
        &mut messages,
    );
    assert_eq!(statuses, [iced::event::Status::Captured]);
    messages
}

async fn focus_task(
    ui: &mut UserInterface<'_, Form, iced::Theme, iced::Renderer>,
    renderer: &iced::Renderer,
    action: iced::Task<Form>,
) {
    use iced::futures::StreamExt;
    let mut stream = iced_runtime::task::into_stream(action).expect("focus action");
    let Some(iced_runtime::Action::Widget(mut operation)) = stream.next().await else {
        panic!("expected Iced focus operation");
    };
    ui.operate(renderer, operation.as_mut());
}

#[tokio::test]
async fn acp_native_08_execution_model_picker_focus_order_and_modal_event_capture() {
    let providers = [provider()];
    let context = codex(Catalog::Ready(&providers));
    let mut picker = Picker::default();
    apply(&mut picker, context, Action::Source(CliLocal));
    let mut renderer = renderer().await;
    let size = Size::new(680.0, 540.0);

    let task = picker.update(context, ID, Action::Open);
    let mut ui = UserInterface::build(view(&picker, context), size, Cache::new(), &mut renderer);
    focus_task(&mut ui, &renderer, task).await;

    let mut probe = LayoutProbe::default();
    ui.operate(&renderer, &mut probe);
    assert_eq!(probe.focus, Some(id("search")));
    assert!(probe.controls.iter().all(|(control, _)| *control != id("reasoning")));
    let outside = Point::new(size.width - 8.0, size.height - 8.0);
    assert!(probe.controls.iter().all(|(_, bounds)| !bounds.contains(outside)));
    assert!(deliver(&mut ui, &mut renderer, key(Named::Tab), outside).is_empty());
    assert_eq!(
        deliver(&mut ui, &mut renderer, key(Named::Enter), outside),
        [Form::Picker(Action::Source(SessionModel))]
    );
    let task = picker.update(context, ID, Action::Source(SessionModel));
    let mut ui = UserInterface::build(view(&picker, context), size, ui.into_cache(), &mut renderer);
    focus_task(&mut ui, &renderer, task).await;
    let mut client = LayoutProbe::default();
    ui.operate(&renderer, &mut client);
    assert_eq!(client.focus, Some(id("search")));
    assert!(client.text.iter().any(|label| label == "Client model"));
    let (_, source) = client.controls.iter().find(|(control, _)| *control == id("source")).unwrap();
    let point = source.center();
    assert!(
        deliver(
            &mut ui,
            &mut renderer,
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
            point,
        )
        .is_empty()
    );
    assert_eq!(
        deliver(
            &mut ui,
            &mut renderer,
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
            point,
        ),
        [Form::Picker(Action::Source(CliLocal))]
    );

    assert!(
        deliver(
            &mut ui,
            &mut renderer,
            Event::Mouse(mouse::Event::WheelScrolled {
                delta: mouse::ScrollDelta::Lines { x: 0.0, y: -1.0 },
            }),
            outside
        )
        .is_empty()
    );
    assert_eq!(
        deliver(
            &mut ui,
            &mut renderer,
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
            outside
        ),
        [Form::Picker(Action::Close)]
    );
    assert_eq!(
        deliver(&mut ui, &mut renderer, key(Named::Escape), outside),
        [Form::Picker(Action::Close)]
    );

    let task = picker.update(context, ID, Action::Close);
    let mut ui = UserInterface::build(view(&picker, context), size, ui.into_cache(), &mut renderer);
    focus_task(&mut ui, &renderer, task).await;
    let mut closed = LayoutProbe::default();
    ui.operate(&renderer, &mut closed);
    assert_eq!(closed.focus, None);
    let mut messages = Vec::new();
    ui.update(
        &[key(Named::Enter)],
        mouse::Cursor::Available(outside),
        &mut renderer,
        &mut clipboard::Null,
        &mut messages,
    );
    assert!(messages.is_empty());
}

async fn renderer() -> iced::Renderer {
    use iced::advanced::renderer::Headless;
    iced::Renderer::new(iced::Font::DEFAULT, 14.0.into(), Some("tiny-skia")).await.unwrap()
}

#[tokio::test]
async fn split_picker_keeps_agent_search_and_model_selection_independent() {
    use super::agent_models::Agents;
    use desktop_chat_tools::tool_selector::AgentChoice;
    let providers = [provider()];
    let context = codex(Catalog::Ready(&providers));
    let mut picker = Picker::default();
    apply(&mut picker, context, Action::Open);
    apply(&mut picker, context, Action::Search("basic".into()));
    let mut renderer = renderer().await;
    let i18n = desktop_i18n::I18n::new(config_ui::DesktopLocale::English);
    for (width, locked) in [(420.0, false), (680.0, false), (680.0, true)] {
        let agents = Agents::new(["current", "reviewer", "writer"].map(|key| AgentChoice {
            key: key.into(),
            label: key.into(),
            presentation: Default::default(),
            selected: key == "current",
            on_pick: Some(Form::Agent(key.into())),
        }))
        .search("review", Form::SearchAgents)
        .locked(locked);
        let view = picker.view_with_agents(context, i18n, ID, Some(agents), Form::Picker);
        let mut ui =
            UserInterface::build(view, Size::new(width, 600.0), Cache::new(), &mut renderer);
        let mut probe = LayoutProbe::default();
        ui.operate(&renderer, &mut probe);
        let bounds =
            |key| probe.controls.iter().find(|(name, _)| *name == id(key)).map(|(_, b)| *b);
        let model = bounds("model:shiju/basic").unwrap();
        assert!(bounds("model:shiju/team/reasoning").is_none());
        assert!(bounds("agent:writer").is_none());
        assert!(model.x + model.width <= width);
        if locked {
            assert!(bounds("agent:reviewer").is_none());
            continue;
        }
        let agent = bounds("agent:reviewer").unwrap();
        assert!(agent.x + agent.width < model.x);
        let point = agent.center();
        let press = Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left));
        let release = Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left));
        assert!(deliver(&mut ui, &mut renderer, press, point).is_empty());
        assert_eq!(
            deliver(&mut ui, &mut renderer, release, point),
            [Form::Agent("reviewer".into())]
        );
        assert_eq!(
            deliver(&mut ui, &mut renderer, key(Named::Escape), point),
            [Form::Picker(Action::Close)]
        );
    }
}

#[tokio::test]
async fn execution_model_picker_catalog_feedback_and_model_press() {
    let providers = [provider()];
    let mut renderer = renderer().await;
    let size = Size::new(680.0, 540.0);
    let mut picker = Picker::default();
    for (catalog, feedback) in [
        (Catalog::Loading, "Loading…"),
        (Catalog::Unavailable, "Could not load the ShiJu model catalog"),
        (Catalog::Ready(&[]), "No models available (enable a model in system settings first)"),
    ] {
        let context = shiju(catalog);
        drop(picker.update::<Form>(context, ID, Action::Open));
        let mut ui =
            UserInterface::build(view(&picker, context), size, Cache::new(), &mut renderer);
        let mut probe = LayoutProbe::default();
        ui.operate(&renderer, &mut probe);
        assert!(probe.text.iter().any(|value| value == feedback), "{:?}", probe.text);
    }

    let context = shiju(Catalog::Ready(&providers));
    apply(&mut picker, context, Action::ToggleProvider("shiju".into()));
    let mut ui = UserInterface::build(view(&picker, context), size, Cache::new(), &mut renderer);
    let mut collapsed = LayoutProbe::default();
    ui.operate(&renderer, &mut collapsed);
    assert!(collapsed.controls.iter().any(|(control, _)| *control == id("provider:shiju")));
    assert!(!collapsed.controls.iter().any(|(control, _)| *control == id("model:shiju/basic")));
    drop(ui);
    apply(&mut picker, context, Action::Search("basic".into()));
    let mut ui = UserInterface::build(view(&picker, context), size, Cache::new(), &mut renderer);
    let mut filtered = LayoutProbe::default();
    ui.operate(&renderer, &mut filtered);
    assert!(filtered.controls.iter().any(|(control, _)| *control == id("model:shiju/basic")));
    assert!(
        !filtered.controls.iter().any(|(control, _)| *control == id("model:shiju/team/reasoning"))
    );
    drop(ui);
    apply(&mut picker, context, Action::Search(String::new()));
    apply(&mut picker, context, Action::ToggleProvider("shiju".into()));
    let mut ui = UserInterface::build(view(&picker, context), size, Cache::new(), &mut renderer);
    let mut probe = LayoutProbe::default();
    ui.operate(&renderer, &mut probe);
    let (_, target) = probe
        .controls
        .iter()
        .find(|(control, _)| *control == id("model:shiju/team/reasoning"))
        .unwrap();
    let point = target.center();
    assert!(
        deliver(
            &mut ui,
            &mut renderer,
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
            point
        )
        .is_empty()
    );
    assert_eq!(
        deliver(
            &mut ui,
            &mut renderer,
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
            point
        ),
        [Form::Picker(Action::Model {
            provider_id: "shiju".into(),
            model: "team/reasoning".into()
        })],
    );
}

fn native_catalog() -> AcpNativeCatalog {
    let option = |address, category: &str, name: &str, kind, current| AcpNativeOption {
        address,
        category: Some(category.into()),
        name: name.into(),
        description: None,
        kind,
        current: Some(current),
        state: AcpNativeState::Confirmed,
        read_only: None,
    };
    let choice = |id: &str, name: &str| AcpNativeChoice {
        unavailable: false,
        id: id.into(),
        name: name.into(),
        description: None,
        group: Some(AcpNativeGroup { id: "g".into(), name: "本地模型".into() }),
    };
    AcpNativeCatalog {
        backend: "codex".into(),
        options: vec![
            option(
                AcpNativeAddress::Model,
                "model",
                "模型",
                AcpNativeKind::Select(vec![choice("原生/模型 a", "模型甲")]),
                AcpNativeValue::Select("原生/模型 a".into()),
            ),
            option(
                AcpNativeAddress::Config("level".into()),
                "thought_level",
                "强度",
                AcpNativeKind::Select(vec![choice("low", "低"), choice("high", "高")]),
                AcpNativeValue::Select("low".into()),
            ),
            option(
                AcpNativeAddress::Config("fast".into()),
                "speed",
                "快速模式",
                AcpNativeKind::Boolean,
                AcpNativeValue::Boolean(true),
            ),
        ],
    }
}

fn open_native(context: Context<'_>, catalog: AcpNativeCatalog) -> Picker {
    let mut picker = Picker::default();
    apply(&mut picker, context, Action::Source(CliLocal));
    apply(&mut picker, context, Action::Open);
    let load = picker.take_native_request().unwrap();
    assert_eq!(load.action, NativeAction::Load);
    assert!(!picker.can_submit(context));
    assert!(picker.apply_native_response(load.generation, AcpNativeResponse::Catalog(catalog)));
    assert!(picker.can_submit(context));
    picker
}

#[test]
fn acp_native_08_boolean_confirmation_reset_and_stale_response() {
    let context = codex(Catalog::Unavailable);
    let mut catalog = native_catalog();
    let mut picker = open_native(context, catalog.clone());
    let entry = AcpNativeEntry {
        address: catalog.options[2].address.clone(),
        value: AcpNativeValue::Boolean(false),
    };
    apply(&mut picker, context, Action::Native(NativeAction::Select(entry.clone())));
    let request = picker.take_native_request().unwrap();
    assert_eq!(request.acp_native_selection.unwrap().values, [entry.clone()]);
    assert!(!picker.can_submit(context));
    catalog.options[2].current = Some(entry.value);
    catalog.options[2].state = AcpNativeState::Acknowledged;
    assert!(
        picker
            .apply_native_response(request.generation, AcpNativeResponse::Catalog(catalog.clone()))
    );
    assert!(!picker.can_submit(context));
    apply(&mut picker, context, Action::Native(NativeAction::Retry));
    let retry = picker.take_native_request().unwrap();
    catalog.options[2].state = AcpNativeState::Confirmed;
    assert!(picker.apply_native_response(retry.generation, AcpNativeResponse::Catalog(catalog)));
    assert!(picker.can_submit(context));
    apply(&mut picker, context, Action::Native(NativeAction::Reset));
    let clear = picker.take_native_request().unwrap();
    assert!(clear.acp_native_selection.is_none());
    assert!(!picker.can_submit(context));
    assert!(picker.apply_native_response(
        clear.generation,
        AcpNativeResponse::Failed(AcpNativeError::Timeout)
    ));
    assert!(!picker.can_submit(context));
    apply(&mut picker, context, Action::Native(NativeAction::Retry));
    let clear = picker.take_native_request().unwrap();
    assert_eq!(clear.action, NativeAction::Reset);
    assert!(clear.acp_native_selection.is_none());
    assert!(picker.apply_native_response(clear.generation, AcpNativeResponse::NoCapability));
    assert!(picker.acp_native_selection().is_none());
    assert!(picker.can_submit(context));
    apply(&mut picker, context, Action::Native(NativeAction::Retry));
    let late = picker.take_native_request().unwrap();
    apply(&mut picker, context, Action::Source(SessionModel));
    assert!(
        !picker
            .apply_native_response(late.generation, AcpNativeResponse::Catalog(native_catalog()))
    );
    assert!(picker.native_catalog().is_none());
    assert!(!picker.can_submit(context));
}

#[test]
fn acp_native_08_read_only_and_relinked_choices() {
    let context = codex(Catalog::Ready(&[]));
    let mut catalog = native_catalog();
    catalog.options[2].read_only = Some(AcpNativeReadOnly::Policy);
    let mut picker = open_native(context, catalog.clone());
    for index in [2, 1, 0] {
        let option = &catalog.options[index];
        let entry = AcpNativeEntry {
            address: option.address.clone(),
            value: option.current.clone().unwrap(),
        };
        apply(&mut picker, context, Action::Native(NativeAction::Select(entry)));
        if index == 2 {
            assert!(picker.take_native_request().is_none());
            continue;
        }
        let request = picker.take_native_request().unwrap();
        if index == 0 {
            catalog.options.remove(1);
        }
        picker
            .apply_native_response(request.generation, AcpNativeResponse::Catalog(catalog.clone()));
    }
    assert!(picker.can_submit(context));
    assert_eq!(picker.acp_native_selection().unwrap().values.len(), 1);
    assert_eq!(picker.acp_native_selection().unwrap().values[0].address, AcpNativeAddress::Model);
    picker.invalidate_native();
    assert!(!picker.can_submit(context));
}

#[tokio::test]
async fn native_picker_shows_unavailable_presets_without_a_focus_target() {
    let context = codex(Catalog::Ready(&[]));
    let mut catalog = native_catalog();
    let AcpNativeKind::Select(choices) = &mut catalog.options[0].kind else { panic!() };
    choices.push(AcpNativeChoice {
        id: "unavailable".into(),
        name: "Unavailable model".into(),
        unavailable: true,
        description: None,
        group: None,
    });
    let mut picker = open_native(context, catalog);
    let mut renderer = renderer().await;
    let mut ui = UserInterface::build(
        view(&picker, context),
        Size::new(680.0, 720.0),
        Cache::new(),
        &mut renderer,
    );
    let mut probe = LayoutProbe::default();
    ui.operate(&renderer, &mut probe);
    assert!(probe.text.iter().any(|label| label == "Unavailable model"));
    assert!(probe.controls.iter().any(|(control, _)| *control == id("native:0:0")));
    assert!(!probe.controls.iter().any(|(control, _)| *control == id("native:0:1")));
    drop(ui);
    let entry = AcpNativeEntry {
        address: AcpNativeAddress::Model,
        value: AcpNativeValue::Select("unavailable".into()),
    };
    apply(&mut picker, context, Action::Native(NativeAction::Select(entry)));
    assert!(picker.take_native_request().is_none());
}

#[tokio::test]
async fn acp_native_08_click_search_keyboard_refresh_and_scroll() {
    let context = codex(Catalog::Ready(&[]));
    let mut catalog = native_catalog();
    let long = "长中文名称".repeat(20);
    catalog.options[2].name = long.clone();
    for i in 0..20 {
        let mut extra = catalog.options[2].clone();
        extra.address = AcpNativeAddress::Config(format!("extra-{i}"));
        extra.category = None;
        catalog.options.push(extra);
    }
    let mut picker = open_native(context, catalog.clone());
    let mut renderer = renderer().await;
    let size = Size::new(680.0, 720.0);
    let mut ui = UserInterface::build(view(&picker, context), size, Cache::new(), &mut renderer);
    let mut probe = LayoutProbe::default();
    ui.operate(&renderer, &mut probe);
    assert!(probe.text.iter().any(|t| t.contains(&long)));
    assert!(probe.text.iter().any(|t| t == "本地模型"));
    let point =
        probe.controls.iter().find(|(control, _)| *control == id("native:0:0")).unwrap().1.center();
    let click = |pressed| {
        Event::Mouse(if pressed {
            mouse::Event::ButtonPressed(mouse::Button::Left)
        } else {
            mouse::Event::ButtonReleased(mouse::Button::Left)
        })
    };
    assert!(deliver(&mut ui, &mut renderer, click(true), point).is_empty());
    let selected = deliver(&mut ui, &mut renderer, click(false), point);
    let [Form::Picker(action @ Action::Native(NativeAction::Select(entry)))] = selected.as_slice()
    else {
        panic!("{selected:?}");
    };
    assert_eq!(entry.value, AcpNativeValue::Select("原生/模型 a".into()));
    apply(&mut picker, context, action.clone());
    let preview = picker.take_native_request().unwrap();
    assert!(!picker.can_submit(context));
    picker.apply_native_response(preview.generation, AcpNativeResponse::Catalog(catalog));
    assert!(
        deliver(
            &mut ui,
            &mut renderer,
            Event::Mouse(mouse::Event::WheelScrolled {
                delta: mouse::ScrollDelta::Lines { x: 0.0, y: -3.0 },
            }),
            point
        )
        .is_empty()
    );
    assert_eq!(
        deliver(&mut ui, &mut renderer, key(Named::Escape), point),
        [Form::Picker(Action::Close)]
    );
    apply(&mut picker, context, Action::Search("high".into()));
    let mut ui = UserInterface::build(view(&picker, context), size, Cache::new(), &mut renderer);
    let mut filtered = LayoutProbe::default();
    ui.operate(&renderer, &mut filtered);
    assert!(!filtered.controls.iter().any(|(control, _)| *control == id("native:0:0")));
    assert!(!filtered.controls.iter().any(|(control, _)| *control == id("native:1:1")));
    focus_task(&mut ui, &renderer, iced::widget::operation::focus(id("reasoning"))).await;
    assert_eq!(
        deliver(&mut ui, &mut renderer, key(Named::ArrowRight), point),
        [Form::Picker(Action::Native(NativeAction::Select(AcpNativeEntry {
            address: AcpNativeAddress::Config("level".into()),
            value: AcpNativeValue::Select("high".into()),
        })))]
    );
    focus_task(&mut ui, &renderer, iced::widget::operation::focus(id("native-refresh"))).await;
    assert_eq!(
        deliver(&mut ui, &mut renderer, key(Named::Enter), point),
        [Form::Picker(Action::Native(NativeAction::Retry))]
    );
}

#[tokio::test]
async fn native_effort_uses_the_shared_slider_and_preserves_wire_ids() {
    let context = codex(Catalog::Ready(&[]));
    let mut renderer = renderer().await;
    let mut catalog = native_catalog();
    let effort = &mut catalog.options[1];
    effort.current = Some(AcpNativeValue::Select("high".into()));
    effort.kind = AcpNativeKind::Select(
        ["Ultra", "high", "low", "max"]
            .into_iter()
            .map(|id| AcpNativeChoice {
                id: id.into(),
                name: id.into(),
                description: None,
                group: None,
                unavailable: id == "max",
            })
            .collect(),
    );
    for locked in [false, true] {
        catalog.options[1].read_only = locked.then_some(AcpNativeReadOnly::Policy);
        let picker = open_native(context, catalog.clone());
        let mut ui = UserInterface::build(
            view(&picker, context),
            Size::new(680.0, 720.0),
            Cache::new(),
            &mut renderer,
        );
        let mut probe = LayoutProbe::default();
        ui.operate(&renderer, &mut probe);
        assert!(probe.text.iter().any(|label| label == "Reasoning effort"));
        assert!(!probe.text.iter().any(|label| label == "Ultra"));
        let target = id("reasoning");
        let bounds = probe.controls.iter().find(|(control, _)| *control == target);
        if locked {
            assert!(bounds.is_none());
            continue;
        }
        let bounds = bounds.unwrap().1;
        let search = probe.controls.iter().find(|(control, _)| *control == id("search")).unwrap().1;
        assert!(bounds.y + bounds.height <= search.y);
        focus_task(&mut ui, &renderer, iced::widget::operation::focus(target)).await;
        let select = |value: &str| {
            [Form::Picker(Action::Native(NativeAction::Select(AcpNativeEntry {
                address: AcpNativeAddress::Config("level".into()),
                value: AcpNativeValue::Select(value.into()),
            })))]
        };
        assert_eq!(
            deliver(&mut ui, &mut renderer, key(Named::ArrowRight), bounds.center()),
            select("Ultra")
        );
        let reset = Point::new(bounds.x + bounds.width - 22.0, bounds.y + 20.0);
        let mut click = |event| deliver(&mut ui, &mut renderer, Event::Mouse(event), reset);
        assert!(click(mouse::Event::ButtonPressed(mouse::Button::Left)).is_empty());
        assert_eq!(click(mouse::Event::ButtonReleased(mouse::Button::Left)), select("low"));
    }
}

#[tokio::test]
async fn native_effort_keeps_unordered_modes_in_the_option_list() {
    let context = codex(Catalog::Ready(&[]));
    let mut catalog = native_catalog();
    let AcpNativeKind::Select(levels) = &mut catalog.options[1].kind else { panic!() };
    levels[1].id = "auto".into();
    levels[1].name = "Adaptive".into();
    let picker = open_native(context, catalog);
    let mut renderer = renderer().await;
    let mut ui = UserInterface::build(
        view(&picker, context),
        Size::new(680.0, 720.0),
        Cache::new(),
        &mut renderer,
    );
    let mut probe = LayoutProbe::default();
    ui.operate(&renderer, &mut probe);
    assert!(!probe.controls.iter().any(|(control, _)| *control == id("reasoning")));
    assert!(probe.controls.iter().any(|(control, _)| *control == id("native:1:1")));
}

#[tokio::test]
async fn native_mode_footer_keeps_typed_values_and_disables_unavailable_ultracode() {
    let context = codex(Catalog::Ready(&[]));
    let mut catalog = native_catalog();
    let mut ultra = catalog.options[2].clone();
    ultra.address = AcpNativeAddress::Config("ultracode".into());
    ultra.category = Some("ultracode".into());
    ultra.current = Some(AcpNativeValue::Boolean(false));
    ultra.read_only = Some(AcpNativeReadOnly::UnsupportedType);
    catalog.options.push(ultra);
    let mut picker = open_native(context, catalog);
    let i18n = desktop_i18n::I18n::new(config_ui::DesktopLocale::English);
    assert_eq!(picker.native_summary(i18n).1.as_deref(), Some("低 · Fast"));
    apply(&mut picker, context, Action::Search("no-matching-model".into()));
    let mut renderer = renderer().await;
    let mut ui = UserInterface::build(
        view(&picker, context),
        Size::new(680.0, 720.0),
        Cache::new(),
        &mut renderer,
    );
    let mut probe = LayoutProbe::default();
    ui.operate(&renderer, &mut probe);
    for label in ["Standard", "Fast", "Ultrafast", "Ultracode"] {
        assert!(probe.text.iter().any(|s| s == label));
    }
    assert!(!probe.controls.iter().any(|(control, _)| *control == id("native:3:ultracode")));
    assert!(!probe.controls.iter().any(|(control, _)| *control == id("native:2:speed:2")));
    let target = id("native:2:speed:0");
    let point = probe.controls.iter().find(|(control, _)| *control == target).unwrap().1.center();
    focus_task(&mut ui, &renderer, iced::widget::operation::focus(target)).await;
    assert_eq!(
        deliver(&mut ui, &mut renderer, key(Named::Enter), point),
        [Form::Picker(Action::Native(NativeAction::Select(AcpNativeEntry {
            address: AcpNativeAddress::Config("fast".into()),
            value: AcpNativeValue::Boolean(false),
        })))]
    );
}

#[tokio::test]
async fn native_speed_segments_offer_direct_selection_and_keep_the_original_tier_id() {
    let context = codex(Catalog::Ready(&[]));
    let mut renderer = renderer().await;
    for (current, target, next, unavailable) in [
        ("standard", 2, "ultrafast", false),
        ("ultrafast", 1, "priority", false),
        ("priority", 0, "standard", true),
    ] {
        let mut catalog = native_catalog();
        let speed = &mut catalog.options[2];
        speed.address = AcpNativeAddress::Config("fast-mode".into());
        speed.current = Some(AcpNativeValue::Select(current.into()));
        speed.kind = AcpNativeKind::Select(
            ["ultrafast", "standard", "priority"]
                .into_iter()
                .map(|id| AcpNativeChoice {
                    id: id.into(),
                    name: id.into(),
                    description: None,
                    group: None,
                    unavailable: unavailable && id == "ultrafast",
                })
                .collect(),
        );
        let picker = open_native(context, catalog);
        let mut ui = UserInterface::build(
            view(&picker, context),
            Size::new(680.0, 720.0),
            Cache::new(),
            &mut renderer,
        );
        let mut probe = LayoutProbe::default();
        ui.operate(&renderer, &mut probe);
        for (tier, label) in ["Standard", "Fast", "Ultrafast"].iter().enumerate() {
            assert!(probe.text.iter().any(|s| s == *label));
            let control = id(&format!("native:2:speed:{tier}"));
            let active = ["standard", "priority", "ultrafast"][tier] == current;
            assert_eq!(
                probe.controls.iter().any(|(other, _)| *other == control),
                !active && !(unavailable && tier == 2)
            );
        }
        let control = id(&format!("native:2:speed:{target}"));
        let speed = probe.controls.iter().find(|(key, _)| *key == control).unwrap().1;
        focus_task(&mut ui, &renderer, iced::widget::operation::focus(control)).await;
        assert_eq!(
            deliver(&mut ui, &mut renderer, key(Named::Enter), speed.center()),
            [Form::Picker(Action::Native(NativeAction::Select(AcpNativeEntry {
                address: AcpNativeAddress::Config("fast-mode".into()),
                value: AcpNativeValue::Select(next.into()),
            })))]
        );
    }
}

#[tokio::test]
async fn native_speed_confirmation_keeps_model_rows_and_footer_in_place() {
    let context = codex(Catalog::Ready(&[]));
    let mut catalog = native_catalog();
    catalog.options[2].current = Some(AcpNativeValue::Boolean(false));
    let mut picker = open_native(context, catalog.clone());
    let mut renderer = renderer().await;
    let mut cache = Cache::new();
    let mut expected = None;
    let i18n = desktop_i18n::I18n::new(config_ui::DesktopLocale::English);
    let anchor = picker.native_button_summary(i18n, true);
    for phase in 0..3 {
        let mut ui = UserInterface::build(
            view(&picker, context),
            Size::new(680.0, 720.0),
            cache,
            &mut renderer,
        );
        let mut probe = LayoutProbe::default();
        ui.operate(&renderer, &mut probe);
        assert_eq!(picker.native_button_summary(i18n, true), anchor);
        let bounds = |name: &str| probe.labels.iter().find(|(s, _)| s.contains(name)).unwrap().1;
        let positions = [bounds("模型甲"), bounds("Standard"), bounds("Fast")];
        assert_eq!(*expected.get_or_insert(positions), positions);
        if phase == 0 {
            let point = positions[2].center();
            let mut click = |event| deliver(&mut ui, &mut renderer, Event::Mouse(event), point);
            assert!(click(mouse::Event::ButtonPressed(mouse::Button::Left)).is_empty());
            let messages = click(mouse::Event::ButtonReleased(mouse::Button::Left));
            let [Form::Picker(action)] = messages.as_slice() else { panic!("{messages:?}") };
            apply(&mut picker, context, action.clone());
            assert!(picker.native_pending());
        } else if phase == 1 {
            assert!(!probe.text.iter().any(|s| s == i18n.__("加载中…")));
            assert!(!probe.controls.iter().any(|(control, _)| *control == id("native:2:speed:1")));
            let request = picker.take_native_request().unwrap();
            catalog.options[2].current = Some(AcpNativeValue::Boolean(true));
            assert!(picker.apply_native_response(
                request.generation,
                AcpNativeResponse::Catalog(catalog.clone())
            ));
        } else {
            assert!(probe.controls.iter().any(|(control, _)| *control == id("native:2:speed:0")));
            assert_eq!(picker.native_summary(i18n).1.as_deref(), Some("低 · Fast"));
        }
        cache = ui.into_cache();
    }
}
